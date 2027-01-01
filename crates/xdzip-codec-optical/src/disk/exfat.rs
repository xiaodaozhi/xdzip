//! exFAT entry sets, FAT chains and contiguous streams. Uninitialized tails read as zeroes.
use super::*;
use std::collections::BTreeSet;

struct Fs {
    heap: u64,
    fat: u64,
    count: u32,
    unit: u64,
    used: BTreeSet<u32>,
}
impl Fs {
    fn chain(
        &mut self,
        v: &mut Volume<'_, '_>,
        mut c: u32,
        len: Option<u64>,
        contiguous: bool,
    ) -> Result<Vec<(u64, u64)>> {
        let mut spans = Vec::<(u64, u64)>::new();
        let mut n = 0u64;
        if len == Some(0) {
            return if c == 0 { Ok(spans) } else { Err(Invalid) };
        }
        loop {
            v.reader.check()?;
            if c < 2 || c - 2 >= self.count || !self.used.insert(c) {
                return Err(Invalid);
            }
            if self.used.len() > 2_000_000 {
                return Err(Limit);
            }
            let start = self.heap + u64::from(c - 2) * self.unit;
            if let Some((a, b)) = spans.last_mut()
                && *a + *b == start
            {
                *b += self.unit;
            } else {
                spans.push((start, self.unit));
            }
            n += self.unit;
            if contiguous {
                if n >= len.ok_or(Invalid)? {
                    break;
                }
                c = c.checked_add(1).ok_or(Invalid)?;
            } else {
                c = u32le(&v.read(self.fat + u64::from(c) * 4, 4)?, 0)?;
                if c == u32::MAX {
                    break;
                }
                if len.is_some_and(|l| n >= l) {
                    return Err(Invalid);
                }
            }
        }
        if len.is_some_and(|l| l > n || n - l >= self.unit) {
            return Err(Invalid);
        }
        Ok(spans)
    }
}
fn checksum(bytes: &[u8]) -> u16 {
    bytes
        .iter()
        .enumerate()
        .filter(|(i, _)| !matches!(i, 2 | 3))
        .fold(0u16, |s, (_, b)| s.rotate_right(1).wrapping_add(*b as u16))
}
// Entries consist of a primary slot and a bounded number of secondary
// slots. A set can straddle both a page boundary and a fragmented cluster.
struct Slots {
    ranges: std::vec::IntoIter<(u64, u64)>,
    page: std::vec::IntoIter<u8>,
}
impl Slots {
    fn next(&mut self, v: &mut Volume<'_, '_>) -> Result<Option<[u8; 32]>> {
        if self.page.len() == 0 {
            let Some((start, length)) = self.ranges.as_mut_slice().first_mut() else {
                return Ok(None);
            };
            if *length == 0 || !length.is_multiple_of(32) {
                return Err(Invalid);
            }
            let n = (*length).min(MIB);
            self.page = v.read(*start, n as usize)?.into_iter();
            *start += n;
            *length -= n;
            if *length == 0 {
                self.ranges.next();
            }
        }
        let mut slot = [0u8; 32];
        for b in &mut slot {
            *b = self.page.next().ok_or(Invalid)?;
        }
        Ok(Some(slot))
    }
}
pub(super) fn scan(
    v: &mut Volume<'_, '_>,
    bs: &[u8],
    name: String,
    out: &mut IndexBuilder,
) -> Result<()> {
    if !(9..=12).contains(&bs[108])
        || bs[109] > 25 - bs[108]
        || bs[110] != 1
        || u16le(bs, 106)? & 7 != 0
    {
        return Err(Unsupported);
    }
    let sector = 1u64 << bs[108];
    let unit = sector << bs[109];
    let count = u32le(bs, 92)?;
    let heap = u32le(bs, 88)? as u64 * sector;
    let fat = u32le(bs, 80)? as u64 * sector;
    let size = u32le(bs, 84)? as u64 * sector;
    let sectors = u64le(bs, 72)?;
    if sector != v.disk.sector
        || count == 0
        || count > 0xfffffff5
        || sectors > v.size / sector
        || fat < 24 * sector
        || size < (count as u64 + 2) * 4
        || fat + size > heap
        || heap + unit * count as u64 > sectors * sector
    {
        return Err(Invalid);
    }
    let region = v.read(0, 12 * sector as usize)?;
    let (boot, check) = region.split_at(11 * sector as usize);
    let sum = boot
        .iter()
        .enumerate()
        .filter(|(i, _)| !matches!(i, 106 | 107 | 112))
        .fold(0u32, |s, (_, b)| s.rotate_right(1).wrapping_add(*b as u32));
    if check
        .as_chunks::<4>()
        .0
        .iter()
        .any(|b| *b != sum.to_le_bytes())
    {
        return Err(Invalid);
    }
    let mut fs = Fs {
        heap,
        fat,
        count,
        unit,
        used: BTreeSet::new(),
    };
    let mut todo =
        std::collections::VecDeque::from([(name, fs.chain(v, u32le(bs, 96)?, None, false)?, 0)]);
    while let Some((prefix, ranges, depth)) = todo.pop_front() {
        if !out.descend(depth) {
            continue;
        }
        if depth > 256 || prefix.len() > 4096 {
            return Err(Limit);
        }
        let mut slots = Slots {
            ranges: ranges.into_iter(),
            page: Vec::new().into_iter(),
        };
        let mut set = Vec::new();
        while let Some(primary) = slots.next(v)? {
            v.reader.check()?;
            let h = &primary;
            if h[0] == 0 {
                break;
            }
            if h[0] != 0x85 {
                if h[0] & 0xe0 == 0x80 && !matches!(h[0], 0x81..=0x83) {
                    return Err(Unsupported);
                }
                continue;
            }
            set.clear();
            set.extend_from_slice(h);
            for _ in 0..h[1] {
                set.extend_from_slice(&slots.next(v)?.ok_or(Invalid)?);
            }
            let bytes = &set[..];
            if checksum(bytes) != u16le(h, 2)? {
                return Err(Invalid);
            }
            let stream = span(bytes, 32, 32)?;
            if stream[0] != 0xc0 || stream[1] & !3 != 0 || stream[3] == 0 {
                return Err(Invalid);
            }
            let n = stream[3] as usize;
            let mut s = vec![];
            for e in bytes[64..].as_chunks::<32>().0.iter() {
                if e[0] != 0xc1 {
                    return Err(Unsupported);
                }
                s.extend_from_slice(&e[2..]);
            }
            if s.len() != n.div_ceil(15) * 30 {
                return Err(Invalid);
            }
            let mut path = format!("{prefix}{}", utf16(&s[..n * 2])?);
            let dir = u16le(h, 4)? & 16 != 0;
            let size = u64le(stream, 24)?;
            let mut valid = u64le(stream, 8)?;
            if valid > size || dir && (valid != size || size == 0 || !size.is_multiple_of(unit)) {
                return Err(Invalid);
            }
            let ranges = fs.chain(v, u32le(stream, 20)?, Some(size), stream[1] & 2 != 0)?;
            let mut extents = vec![];
            if dir {
                path.push('/');
                todo.push_back((path.clone(), ranges, depth + 1));
            } else {
                let zero = size - valid;
                for (start, len) in ranges {
                    let n = valid.min(len);
                    extents.extend(v.extents(start, n)?);
                    valid -= n;
                }
                if zero != 0 {
                    extents.push(Extent::Zero { length: zero });
                }
            }
            out.push(Node {
                name: path.into_bytes(),
                directory: dir,
                link: false,
                special: false,
                size: if dir { 0 } else { size },
                modified_dos: u32le(h, 12)?,
                extents,
            })?;
        }
    }
    Ok(())
}
