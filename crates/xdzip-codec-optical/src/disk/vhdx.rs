//! MS-VHDX 2.2–2.6. Replay to a private overlay before reading the BAT.
use super::*;
use std::collections::{BTreeMap, BTreeSet};
pub(super) fn valid(b: &[u8], magic: &[u8]) -> bool {
    if !b.starts_with(magic) {
        return false;
    }
    let mut crc = !0u32;
    for (i, &v) in b.iter().enumerate() {
        if !(4..8).contains(&i) {
            crc ^= v as u32;
        }
        for _ in 0..8 {
            crc = (crc >> 1) ^ ((crc & 1).wrapping_neg() & 0x82f63b78);
        }
    }
    b[4..8] == (!crc).to_le_bytes()
}
fn guid(b: &[u8]) -> u128 {
    let mut g: [u8; 16] = b[..16].try_into().unwrap();
    g[..4].reverse();
    g[4..6].reverse();
    g[6..8].reverse();
    u128::from_be_bytes(g)
}
pub(super) fn open(r: &mut ImageReader<'_>) -> Result<Disk> {
    if r.read_at(0, 8)? != b"vhdxfile" {
        return Err(Invalid);
    }
    let mut headers = Vec::new();
    for p in [65536, 131072] {
        let h = r.read_at(p, 4096)?;
        if valid(&h, b"head") {
            headers.push((u64le(&h, 8)?, h));
        }
    }
    if headers.len() == 2 && headers[0].0 == headers[1].0 {
        return Err(Invalid);
    }
    let (_, h) = headers.into_iter().max_by_key(|h| h.0).ok_or(Invalid)?;
    if u32le(&h, 64)? != 65536 {
        return Err(Unsupported);
    }
    let log = u32le(&h, 68)? as u64;
    let log_start = u64le(&h, 72)?;
    if h[48..64] != [0; 16] {
        if log_start < MIB || !log_start.is_multiple_of(MIB) || !log.is_multiple_of(MIB) {
            return Err(Invalid);
        }
        log::replay(r, log_start, log, &h[48..64])?;
    }
    let length = r.len();
    let mut reserved = vec![(0, MIB)];
    let mut reserve = |pos: u64, len: u64| -> Result<()> {
        let end = pos.checked_add(len).ok_or(Invalid)?;
        if len == 0
            || !pos.is_multiple_of(MIB)
            || !len.is_multiple_of(MIB)
            || end > length
            || reserved.iter().any(|&(a, b)| a < end && pos < b)
        {
            return Err(Invalid);
        }
        reserved.push((pos, end));
        Ok(())
    };
    if log != 0 {
        reserve(log_start, log)?;
    }
    let mut regions = None;
    for p in [196608, 262144] {
        let t = r.read_at(p, 65536)?;
        if valid(&t, b"regi") {
            if regions.as_ref().is_some_and(|prev| prev != &t) {
                return Err(Invalid);
            }
            regions = Some(t);
        }
    }
    let t = regions.ok_or(Invalid)?;
    let mut meta = None;
    let mut table = None;
    for i in 0..u32le(&t, 8)? as usize {
        let e = span(&t, 16 + i * 32, 32)?;
        let pair = (u64le(e, 16)?, u32le(e, 24)? as u64);
        reserve(pair.0, pair.1)?;
        match guid(e) {
            0x2dc27766_f623_4200_9d64_115e9bfd4a08 if table.is_none() => table = Some(pair),
            0x8b7ca206_4790_4b9a_b8fe_575f050f886e if meta.is_none() => meta = Some(pair),
            _ if u32le(e, 28)? & 1 != 0 => return Err(Unsupported),
            _ => {}
        }
    }
    let (pos, len) = meta.ok_or(Invalid)?;
    if len != MIB {
        return Err(Unsupported);
    }
    let m = r.read_at(pos, len as usize)?;
    if &m[..8] != b"metadata" {
        return Err(Invalid);
    }
    let mut fields = BTreeMap::new();
    let count = u16le(&m, 10)? as usize;
    if count > 2047 {
        return Err(Invalid);
    }
    for i in 0..count {
        let e = span(&m, 32 + i * 32, 32)?;
        let key = guid(e);
        let start = u32le(e, 16)? as usize;
        if start < 65536 {
            return Err(Invalid);
        }
        let bytes = span(&m, start, u32le(e, 20)? as usize)?;
        match key {
            0xcaa16737_fa36_4d43_b3b6_33f0aa44e76b
            | 0x2fa54224_cd1b_4876_b211_5dbed83bf4b8
            | 0xbeca12ab_b2e6_4523_93ef_c309e000c746
            | 0x8141bf1d_a96f_4709_ba47_f233a8faab5f
            | 0xcda348c7_445d_4471_9cc9_e9885251c556 => {}
            0xa8d35f2d_b30b_454d_abf7_d3d84834ab0c => {}
            _ if u32le(e, 24)? & 4 != 0 => return Err(Unsupported),
            _ => continue,
        }
        if fields.insert(key, bytes).is_some() {
            return Err(Invalid);
        }
    }
    let field = |id| fields.get(&id).copied().ok_or(Invalid);
    let params = field(0xcaa16737_fa36_4d43_b3b6_33f0aa44e76b)?;
    let expected = if u32le(params, 4)? == 2 {
        let locator = field(0xa8d35f2d_b30b_454d_abf7_d3d84834ab0c)?;
        if guid(span(locator, 0, 16)?) != 0xb04aefb7_d19e_4a81_b789_25b8e9445913 {
            return Err(Unsupported);
        }
        let mut link = None;
        let n = u16le(locator, 18)? as usize;
        if n > 128 {
            return Err(Limit);
        }
        for e in span(locator, 20, n * 12)?.as_chunks::<12>().0.iter() {
            let key = utf16(span(locator, u32le(e, 0)? as usize, u16le(e, 8)? as usize)?)?;
            if key == "parent_linkage" {
                let value = utf16(span(
                    locator,
                    u32le(e, 4)? as usize,
                    u16le(e, 10)? as usize,
                )?)?;
                let text = value.trim_matches(['{', '}']).replace('-', "");
                if text.len() != 32 || link.is_some() {
                    return Err(Invalid);
                }
                link = Some(u128::from_str_radix(&text, 16).map_err(|_| Invalid)?);
            }
        }
        Some(link.ok_or(Invalid)?)
    } else {
        None
    };
    if u32le(params, 4)? > 2 {
        return Err(Unsupported);
    }
    let block = u32le(params, 0)? as u64;
    let size = u64le(field(0x2fa54224_cd1b_4876_b211_5dbed83bf4b8)?, 0)?;
    let sector = u32le(field(0x8141bf1d_a96f_4709_ba47_f233a8faab5f)?, 0)? as u64;
    if !matches!(sector, 512 | 4096)
        || size == 0
        || size % sector != 0
        || size > 64 << 40
        || !block.is_power_of_two()
        || !(MIB..=256 * MIB).contains(&block)
    {
        return Err(Invalid);
    }
    let (bat, bytes) = table.ok_or(Invalid)?;
    let ratio = (1 << 23) * sector / block;
    let n = size.div_ceil(block);
    let needed = if expected.is_some() {
        n.div_ceil(ratio) * (ratio + 1) * 8
    } else {
        (n + (n - 1) / ratio) * 8
    };
    if needed > bytes {
        return Err(Invalid);
    }
    if needed > 16 * MIB {
        return Err(Limit);
    }
    let data = r.read_at(bat, needed as usize)?;
    let mut blocks = Vec::new();
    let mut used = BTreeSet::new();
    let mut zeros = BTreeSet::new();
    let mut maps = BTreeMap::new();
    let mut bitmap_pages = BTreeSet::new();
    for i in 0..n {
        let entry = u64le(&data, ((i + i / ratio) * 8) as usize)?;
        let p = entry & !(MIB - 1);
        if entry & 0xffff8 != 0 {
            return Err(Invalid);
        }
        match entry & 7 {
            0 | 2 if p == 0 => {
                if entry == 2 && expected.is_some() {
                    zeros.insert(i);
                }
                blocks.push(None);
            }
            state @ (6 | 7) => {
                if state == 7 {
                    if expected.is_none() {
                        return Err(Unsupported);
                    }
                    let loc = ((i / ratio + 1) * (ratio + 1) - 1) * 8;
                    let value = u64le(&data, loc as usize)?;
                    let map = value & !(MIB - 1);
                    let end = map.checked_add(MIB).ok_or(Invalid)?;
                    if value - map != 6
                        || end > length
                        || reserved.iter().any(|&(a, b)| a < end && map < b)
                    {
                        return Err(Invalid);
                    }
                    bitmap_pages.insert(map);
                    maps.insert(i, map);
                }
                let end = p.checked_add(block).ok_or(Invalid)?;
                if end > length
                    || reserved.iter().any(|&(a, b)| a < end && p < b)
                    || used
                        .range(p.saturating_sub(block - 1)..end)
                        .next()
                        .is_some()
                {
                    return Err(Invalid);
                }
                used.insert(p);
                blocks.push(Some(p));
            }
            _ => return Err(Unsupported),
        }
    }
    for map in bitmap_pages {
        if used
            .range(map.saturating_sub(block - 1)..map + MIB)
            .next()
            .is_some()
        {
            return Err(Invalid);
        }
    }
    Ok(Disk {
        fixed: u32le(params, 4)? == 1,
        identity: guid(&h[32..48]),
        expected,
        maps,
        zeros,
        ghost: vec![],
        size,
        sector,
        block,
        blocks,
        bitmap: 0,
    })
}
