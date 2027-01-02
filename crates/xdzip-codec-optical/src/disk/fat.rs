//! FAT12/16/32 with checked VFAT long-name sequences.
use super::*;
use std::collections::BTreeSet;
struct Fat {
    table: Vec<u8>,
    bits: u32,
    count: u32,
    cluster: u64,
    start: u64,
    used: BTreeSet<u32>,
}
impl Fat {
    fn chain(&mut self, mut id: u32, limit: u64) -> Result<Vec<(u64, u64)>> {
        let mut runs: Vec<(u64, u64)> = vec![];
        let mut total = 0;
        let mask = (1u32 << self.bits) - 1;
        loop {
            if id < 2 || id - 2 >= self.count || !self.used.insert(id) {
                return Err(Invalid);
            }
            if self.used.len() > 2_000_000 || total >= limit {
                return Err(Limit);
            }
            let p = self.start + (id - 2) as u64 * self.cluster;
            if let Some((last, len)) = runs.last_mut()
                && *last + *len == p
            {
                *len += self.cluster;
            } else {
                runs.push((p, self.cluster));
            }
            total += self.cluster;
            let i = id as usize;
            id = match self.bits {
                12 => u16le(&self.table, i + i / 2)? as u32 >> (4 * (id & 1)),
                16 => u16le(&self.table, i * 2)? as u32,
                _ => u32le(&self.table, i * 4)?,
            } & mask;
            if id >= mask - 7 {
                return Ok(runs);
            }
            if id >= mask - 15 {
                return Err(Invalid);
            }
        }
    }
}
pub(super) fn filename(row: &[u8], lfn: &[[u8; 32]]) -> Result<String> {
    if !lfn.is_empty() {
        let sum = row[..11]
            .iter()
            .fold(0u8, |s, b| s.rotate_right(1).wrapping_add(*b));
        let mut units = vec![];
        for (i, e) in lfn.iter().rev().enumerate() {
            if e[0] != (i + 1) as u8 + if i + 1 == lfn.len() { 64 } else { 0 }
                || e[13] != sum
                || e[12] != 0
                || u16le(e, 26)? != 0
            {
                return Err(Invalid);
            }
            for p in [1, 3, 5, 7, 9, 14, 16, 18, 20, 22, 24, 28, 30] {
                units.push(u16le(e, p)?);
            }
        }
        if let Some(n) = units.iter().position(|v| *v == 0) {
            if units[n + 1..].iter().any(|&c| c != 65535) {
                return Err(Invalid);
            }
            units.truncate(n);
        }
        return component(String::from_utf16(&units).map_err(|_| Invalid)?);
    }
    let part = |b: &[u8], flag| -> Result<String> {
        // A lead byte of 05 represents E5 in a live DOS short name.
        // Decode before treating 5C as a separator: it can be a DBCS trail.
        let mut field = b.to_vec();
        if flag == 8 && field[0] == 5 {
            field[0] = 0xe5;
        }
        let decode = xdzip_codec_api::names::decode_legacy;
        let decoded = decode(&field, "GBK")
            .or_else(|| decode(&field, "CP437"))
            .ok_or(Unsupported)?;
        let s = decoded.trim_end_matches(' ');
        Ok(if row[12] & flag != 0 {
            s.to_ascii_lowercase()
        } else {
            s.to_owned()
        })
    };
    let mut name = part(&row[..8], 8u8)?;
    let ext = part(&row[8..11], 16u8)?;
    if !ext.is_empty() {
        name.push('.');
        name.push_str(&ext);
    }
    component(name)
}
pub(super) fn scan(
    v: &mut Volume<'_, '_>,
    b: &[u8],
    prefix: String,
    out: &mut IndexBuilder,
) -> Result<()> {
    let sector = u16le(b, 11)? as u64;
    let spc = b[13] as u64;
    let reserved = u16le(b, 14)? as u64;
    let copies = b[16] as u64;
    let roots = u16le(b, 17)? as u64;
    let total = match u16le(b, 19)? {
        0 => u32le(b, 32)? as u64,
        n => n as u64,
    };
    let table = match u16le(b, 22)? {
        0 => u32le(b, 36)? as u64,
        n => n as u64,
    };
    if sector != v.disk.sector
        || !spc.is_power_of_two()
        || reserved == 0
        || !(1..=2).contains(&copies)
        || total * sector > v.size
    {
        return Err(Invalid);
    }
    let root = reserved + copies * table;
    let start = root + (roots * 32).div_ceil(sector);
    if start >= total {
        return Err(Invalid);
    }
    let count = ((total - start) / spc) as u32;
    let bits = match count {
        0..4085 => 12,
        4085..65525 => 16,
        _ => 28,
    };
    if (bits == 28) != (roots == 0) || (bits == 28 && u16le(b, 40)? & 128 != 0) {
        return Err(Unsupported);
    }
    let mut fat = Fat {
        table: v.read(reserved * sector, (table * sector) as usize)?,
        bits,
        count,
        cluster: spc * sector,
        start: start * sector,
        used: BTreeSet::new(),
    };
    let first = if bits == 28 { u32le(b, 44)? } else { 0 };
    let mut todo = std::collections::VecDeque::from([(prefix, first, 0)]);
    while let Some((prefix, id, depth)) = todo.pop_front() {
        if !out.descend(depth) {
            continue;
        }
        if depth > 256 || prefix.len() > 4096 {
            return Err(Limit);
        }
        let ranges = if id == 0 && depth == 0 && bits != 28 {
            vec![(root * sector, roots * 32)]
        } else {
            fat.chain(id, (xdzip_codec_api::MAX_IMAGE_ENTRIES as u64) * 32)?
        };
        // Slots are sector aligned. Keep a partial long name across page and
        // cluster-run boundaries, but never hold an entire directory in RAM.
        let mut long = Vec::new();
        'ranges: for (pos, length) in ranges {
            for offset in (0..length).step_by(MIB as usize) {
                let data = v.read(pos + offset, (length - offset).min(MIB) as usize)?;
                for row in data.as_chunks::<32>().0 {
                    v.reader.check()?;
                    if row[0] == 0 {
                        break 'ranges;
                    }
                    if row[0] == 229 {
                        long.clear();
                        continue;
                    }
                    if row[11] == 15 {
                        if long.len() == 20 {
                            return Err(Invalid);
                        }
                        long.push(*row);
                        continue;
                    }
                    if row[11] & 8 != 0
                        || &row[..11] == b".          "
                        || &row[..11] == b"..         "
                    {
                        long.clear();
                        continue;
                    }
                    let dir = row[11] & 16 != 0;
                    let mut name = format!("{prefix}{}", filename(row, &long)?);
                    long.clear();
                    let cluster = u16le(row, 26)? as u32
                        | if bits == 28 {
                            (u16le(row, 20)? as u32) << 16
                        } else {
                            0
                        };
                    let size = u32le(row, 28)? as u64;
                    let mut extents = vec![];
                    // An impossible starting cluster cannot alias any valid data.
                    // Keep this entry visible, but do not follow it. Chain loops
                    // and cross-links still invalidate the allocation graph.
                    let mut damaged =
                        (dir || size != 0) && !(2..fat.count.saturating_add(2)).contains(&cluster);
                    if dir {
                        name.push('/');
                        if !damaged {
                            todo.push_back((name.clone(), cluster, depth + 1));
                        }
                    } else if size > 0 && !damaged {
                        let mut left = size;
                        for (p, n) in fat.chain(cluster, size)? {
                            extents.extend(v.extents(p, n.min(left))?);
                            left = left.saturating_sub(n);
                        }
                        if left != 0 {
                            extents.clear();
                            damaged = true;
                        }
                    }
                    out.push(Node {
                        name: name.into_bytes(),
                        directory: dir,
                        link: false,
                        special: damaged,
                        size: if dir { 0 } else { size },
                        extents,
                        modified_dos: u32le(row, 22)?,
                    })?;
                    if damaged {
                        out.describe("FAT / Damaged".into())?;
                    }
                }
            }
        }
    }
    Ok(())
}

#[test]
fn oem_names_preserve_dbcs_and_dos_escapes() {
    let mut row = [0u8; 32];
    row[..11].copy_from_slice(b"        TXT");
    row[..4].copy_from_slice(&[0xd6, 0xd0, 0xce, 0xc4]);
    assert_eq!(filename(&row, &[]).unwrap(), "中文.TXT");
    row[..4].copy_from_slice(&[0x82, 32, 32, 32]);
    assert_eq!(filename(&row, &[]).unwrap(), "é.TXT");
    row[0] = 5;
    assert_eq!(filename(&row, &[]).unwrap(), "σ.TXT");
}
