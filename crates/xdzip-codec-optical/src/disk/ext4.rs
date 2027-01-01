//! Clean ext2/3/4 volumes with indirect blocks or extent-mapped inodes. Never resolve links or replay a journal.
use super::*;
use std::collections::{BTreeMap, BTreeSet};
pub(super) fn kind(v: &mut Volume<'_, '_>) -> Result<&'static str> {
    let flags = v.read(1024 + 92, 8)?;
    Ok(if u32le(&flags, 4)? & (0x40 | 0x80 | 0x200 | 0x2000) != 0 {
        "ext4"
    } else if u32le(&flags, 0)? & 4 != 0 {
        "ext3"
    } else {
        "ext2"
    })
}
pub(super) fn probe(v: &mut Volume<'_, '_>) -> Result<bool> {
    Ok(v.size >= 2048 && v.read(1080, 2)? == [0x53, 0xef])
}
struct Fs {
    unit: u64,
    blocks: u64,
    inodes: u32,
    per: u32,
    stride: u64,
    desc: u64,
    tables: BTreeMap<u32, u64>,
}
impl Fs {
    fn inode(&mut self, v: &mut Volume<'_, '_>, id: u32) -> Result<Vec<u8>> {
        if id == 0 || id > self.inodes {
            return Err(Invalid);
        }
        let group = (id - 1) / self.per;
        let table = if let Some(&base) = self.tables.get(&group) {
            base
        } else {
            let g = v.read(
                self.unit.max(2048) + group as u64 * self.desc,
                self.desc as usize,
            )?;
            let block = u32le(&g, 8)? as u64
                + if self.desc >= 64 {
                    (u32le(&g, 40)? as u64) << 32
                } else {
                    0
                };
            if block == 0 || block >= self.blocks {
                return Err(Invalid);
            }
            self.tables.insert(group, block * self.unit);
            block * self.unit
        };
        let b = v.read(
            table + u64::from((id - 1) % self.per) * self.stride,
            self.stride as usize,
        )?;
        if u32le(&b, 20)? != 0 || u16le(&b, 26)? == 0 {
            return Err(Invalid);
        }
        Ok(b)
    }
    // The twelve direct pointers are followed by single, double and
    // triple indirection. Skip an entire sparse subtree without iterating
    // over its logical holes. Validate metadata before following a pointer.
    fn classic(
        &self,
        v: &mut Volume<'_, '_>,
        root: &[u8],
        size: u64,
    ) -> Result<Vec<(u64, u64, u64)>> {
        let fan = self.unit / 4;
        let count = size.div_ceil(self.unit);
        if count > 12 + fan + fan.pow(2) + fan.pow(3) {
            return Err(Invalid);
        }
        let mut stack = Vec::new();
        let mut logical = 0;
        for i in 0..15usize {
            let depth = i.saturating_sub(11) as u32;
            if logical < count {
                stack.push((logical, depth, u64::from(u32le(root, 4 * i)?)));
            }
            logical += fan.pow(depth);
        }
        stack.reverse();
        let mut seen = BTreeSet::new();
        let mut spans: Vec<(u64, u64, u64)> = Vec::new();
        while let Some((at, depth, block)) = stack.pop() {
            if block == 0 {
                continue;
            }
            if block >= self.blocks {
                return Err(Invalid);
            }
            if depth == 0 {
                let begin = at * self.unit;
                let pos = block * self.unit;
                let len = self.unit.min(size - begin);
                if let Some((a, p, n)) = spans.last_mut()
                    && *a + *n == begin
                    && *p + *n == pos
                {
                    *n += len;
                } else {
                    if spans.len() >= 250_000 {
                        return Err(Limit);
                    }
                    spans.push((begin, pos, len));
                }
            } else {
                v.reader.check()?;
                if !seen.insert(block) {
                    return Err(Invalid);
                }
                if seen.len() > 16384 {
                    return Err(Limit);
                }
                let table = v.read(block * self.unit, self.unit as usize)?;
                let width = fan.pow(depth - 1);
                for j in (0..fan.min((count - at).div_ceil(width))).rev() {
                    let child = u32le(&table, j as usize * 4)?;
                    if child != 0 {
                        stack.push((at + j * width, depth - 1, u64::from(child)));
                    }
                }
            }
        }
        Ok(spans)
    }
    fn ranges(
        &self,
        v: &mut Volume<'_, '_>,
        root: &[u8],
        size: u64,
    ) -> Result<Vec<(u64, u64, u64)>> {
        let depth = u16le(root, 6)?;
        if depth > 5 {
            return Err(Limit);
        }
        let mut todo = vec![(root.to_vec(), depth, 0u64, 1u64 << 32)];
        let mut seen = BTreeSet::new();
        let mut spans = Vec::new();
        while let Some((b, level, lo, hi)) = todo.pop() {
            v.reader.check()?;
            let count = u16le(&b, 2)? as usize;
            let max = u16le(&b, 4)? as usize;
            if u16le(&b, 0)? != 0xf30a
                || u16le(&b, 6)? != level
                || count > max
                || max > (b.len() - 12) / 12
            {
                return Err(Invalid);
            }
            let mut end = hi;
            for e in b[12..12 + count * 12].as_chunks::<12>().0.iter().rev() {
                let logical = u32le(e, 0)? as u64;
                if logical < lo || logical >= end {
                    return Err(Invalid);
                }
                if level > 0 {
                    let block = u32le(e, 4)? as u64 + ((u16le(e, 8)? as u64) << 32);
                    if block == 0 || block >= self.blocks || !seen.insert(block) {
                        return Err(Invalid);
                    }
                    if seen.len() > 16384 || todo.len() as u64 * self.unit > 16 * MIB {
                        return Err(Limit);
                    }
                    todo.push((
                        v.read(block * self.unit, self.unit as usize)?,
                        level - 1,
                        logical,
                        end,
                    ));
                } else {
                    let raw = u16le(e, 4)? as u64;
                    let n = if raw > 32768 { raw - 32768 } else { raw };
                    let block = u32le(e, 8)? as u64 + ((u16le(e, 6)? as u64) << 32);
                    if n == 0 || logical + n > end || block == 0 || block + n > self.blocks {
                        return Err(Invalid);
                    }
                    let start = logical * self.unit;
                    if raw <= 32768 && start < size {
                        if spans.len() >= 250_000 {
                            return Err(Limit);
                        }
                        spans.push((start, block * self.unit, (size - start).min(n * self.unit)));
                    }
                }
                end = logical;
            }
        }
        spans.sort_unstable();
        Ok(spans)
    }
}
pub(super) fn scan(v: &mut Volume<'_, '_>, prefix: String, out: &mut IndexBuilder) -> Result<()> {
    let s = v.read(1024, 1024)?;
    let shift = u32le(&s, 24)?;
    let features = u32le(&s, 96)?;
    if shift > 6
        || u16le(&s, 58)? & 3 != 1
        || features & !0x22c2 != 0
        || u32le(&s, 100)? & 0x200 != 0
    {
        return Err(Unsupported);
    }
    let unit = 1024u64 << shift;
    let wide = features & 128 != 0;
    let blocks = u32le(&s, 4)? as u64
        + if wide {
            (u32le(&s, 336)? as u64) << 32
        } else {
            0
        };
    let desc = if wide { u16le(&s, 254)? as u64 } else { 32 };
    let stride = if u32le(&s, 76)? == 0 {
        128
    } else {
        u16le(&s, 88)? as u64
    };
    let per = u32le(&s, 40)?;
    if blocks == 0
        || blocks > v.size / unit
        || per == 0
        || !stride.is_power_of_two()
        || !(128..=unit).contains(&stride)
        || wide && desc != 64
    {
        return Err(Invalid);
    }
    let mut fs = Fs {
        unit,
        blocks,
        per,
        stride,
        desc,
        inodes: u32le(&s, 0)?,
        tables: BTreeMap::new(),
    };
    let mut todo = std::collections::VecDeque::from([(2, prefix, 0)]);
    let mut seen = BTreeSet::new();
    let mut pending = 0usize;
    while let Some((id, mut path, depth)) = todo.pop_front() {
        if depth > 256 || path.len() > 4096 {
            return Err(Limit);
        }
        let b = fs.inode(v, id)?;
        let mode = u16le(&b, 0)? & 0xf000;
        let dir = mode == 0x4000;
        let link = mode == 0xa000;
        let size = u32le(&b, 4)? as u64 + ((u32le(&b, 108)? as u64) << 32);
        let flags = u32le(&b, 32)?;
        let special = !dir && mode != 0x8000
            || flags & 0x10000804 != 0
            || (flags & 0x80000 != 0 && features & 0x40 == 0);
        if dir && (special || !seen.insert(id) || size == 0 || !size.is_multiple_of(unit)) {
            return Err(Unsupported);
        }
        if dir && depth > 0 {
            path.push('/');
        }
        let mut extents = vec![];
        let mut cursor = 0;
        if !special && size > 0 && (!dir || out.descend(depth)) {
            let ranges = if flags & 0x80000 != 0 {
                fs.ranges(v, &b[40..100], size)?
            } else {
                fs.classic(v, &b[40..100], size)?
            };
            for (at, pos, len) in ranges {
                if dir {
                    if at != cursor {
                        return Err(Invalid);
                    }
                    for i in 0..len / unit {
                        let data = v.read(pos + i * unit, unit as usize)?;
                        let mut p = 0;
                        while p < data.len() {
                            let ino = u32le(&data, p)?;
                            let n = u16le(&data, p + 4)? as usize;
                            if n < 8 || !n.is_multiple_of(4) {
                                return Err(Invalid);
                            }
                            let row = span(&data, p, n)?;
                            p += n;
                            if ino == 0 {
                                continue;
                            }
                            let length = if features & 2 != 0 {
                                row[6] as usize
                            } else {
                                u16le(row, 6)? as usize
                            };
                            if length == 0 || length > 255 {
                                return Err(Invalid);
                            }
                            let raw = span(row, 8, length)?;
                            if raw == b"." || raw == b".." {
                                continue;
                            }
                            let name = component(
                                std::str::from_utf8(raw)
                                    .map_err(|_| Unsupported)?
                                    .to_owned(),
                            )?;
                            pending += path.len() + name.len();
                            if pending > 48 << 20
                                || todo.len() >= xdzip_codec_api::MAX_INDEX_ENTRIES
                            {
                                return Err(Limit);
                            }
                            todo.push_back((ino, format!("{path}{name}"), depth + 1));
                        }
                    }
                } else {
                    if at > cursor {
                        extents.push(Extent::Zero {
                            length: at - cursor,
                        });
                    }
                    extents.extend(v.extents(pos, len)?);
                }
                cursor = at + len;
            }
            if cursor < size {
                if dir {
                    return Err(Invalid);
                }
                extents.push(Extent::Zero {
                    length: size - cursor,
                });
            }
        }
        if depth == 0 {
            if !dir {
                return Err(Invalid);
            }
            continue;
        }

        out.push(Node {
            name: path.into_bytes(),
            directory: dir,
            link,
            special,
            size: if dir || special { 0 } else { size },
            modified_dos: 0,
            extents,
        })?;
    }
    Ok(())
}
