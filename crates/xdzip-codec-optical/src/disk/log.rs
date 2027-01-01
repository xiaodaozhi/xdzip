//! VHDX replay into a private sector overlay with sparse logical growth.
//! Neither the headers nor the physical files are modified.
use super::*;
use std::collections::BTreeMap;
const PAGE: usize = 4096;
struct Entry {
    tail: usize,
    next: usize,
    seq: u64,
    data: Vec<u8>,
}
fn entry(raw: &[u8], p: usize, guid: &[u8]) -> Result<Entry> {
    let h = &raw[p..p + 64];
    let size = u32le(h, 8)? as usize;
    let tail = u32le(h, 12)? as usize;
    let seq = u64le(h, 16)?;
    if size == 0
        || size > raw.len()
        || !size.is_multiple_of(PAGE)
        || tail >= raw.len()
        || !tail.is_multiple_of(PAGE)
        || seq == 0
        || &h[32..48] != guid
        || u32le(h, 28)? != 0
    {
        return Err(Invalid);
    }
    let n = size.min(raw.len() - p);
    let mut data = raw[p..p + n].to_vec();
    data.extend_from_slice(&raw[..size - n]);
    if !super::vhdx::valid(&data, b"loge") {
        return Err(Invalid);
    }
    Ok(Entry {
        tail,
        next: (p + size) % raw.len(),
        seq,
        data,
    })
}
pub(super) fn replay(r: &mut ImageReader<'_>, offset: u64, size: u64, guid: &[u8]) -> Result<()> {
    if size == 0 || size > 16 * MIB {
        return Err(Unsupported);
    }
    let raw = r.read_at(offset, size as usize)?;
    let mut candidates = BTreeMap::new();
    let mut head = None;
    let mut bytes = 0;
    for p in (0..raw.len()).step_by(PAGE) {
        if &raw[p..p + 4] != b"loge" || &raw[p + 32..p + 48] != guid {
            continue;
        }
        r.check()?;
        bytes += u32le(&raw, p + 8)? as u64;
        if bytes > size * 2 {
            return Err(Limit);
        }
        let e = entry(&raw, p, guid)?;
        if head.is_none_or(|(seq, _)| e.seq > seq) {
            head = Some((e.seq, p));
        }
        candidates.insert(p, e);
    }
    let (seq, last) = head.ok_or(Unsupported)?;
    let head = &candidates[&last];
    if u64le(&head.data, 48)? > r.len() {
        return Err(Invalid);
    }
    let mut length = r.len().max(u64le(&head.data, 56)?);
    let mut p = head.tail;
    let mut prior = None;
    let mut used = 0usize;
    loop {
        let e = candidates.remove(&p).ok_or(Invalid)?;
        if prior.is_some_and(|n| n != e.seq) || e.seq > seq {
            return Err(Invalid);
        }
        prior = Some(e.seq.checked_add(1).ok_or(Invalid)?);
        let b = &e.data;
        let count = u32le(b, 24)? as usize;
        if count > (b.len() - 64) / 32 {
            return Err(Invalid);
        }
        let mut data = (64 + 32 * count).next_multiple_of(PAGE);
        for d in b[64..64 + 32 * count].as_chunks::<32>().0.iter() {
            r.check()?;
            let pos = u64le(d, 16)?;
            if u64le(d, 24)? != e.seq || pos < MIB || pos % 4096 != 0 {
                return Err(Invalid);
            }
            let n = match &d[..4] {
                b"zero" if u32le(d, 4)? == 0 => u64le(d, 8)?,
                b"desc" => 4096,
                _ => return Err(Invalid),
            };
            let end = pos.checked_add(n).ok_or(Invalid)?;
            if n == 0 || n % 4096 != 0 || (pos < offset + size && end > offset) {
                return Err(Invalid);
            }
            length = length.max(end);
            if length > 1 << 48 || n / PAGE as u64 > 8192 {
                return Err(Limit);
            }
            for at in (pos..end).step_by(PAGE) {
                used += 1;
                if used > 8192 || r.patches.len() >= 8192 {
                    return Err(Limit);
                }
                let mut sector = vec![0; PAGE];
                if &d[..4] == b"desc" {
                    let s = span(b, data, PAGE)?;
                    if &s[..4] != b"data"
                        || u32le(s, 4)? as u64 != e.seq >> 32
                        || u32le(s, 4092)? != e.seq as u32
                    {
                        return Err(Invalid);
                    }
                    sector[..8].copy_from_slice(&d[8..16]);
                    sector[8..4092].copy_from_slice(&s[8..4092]);
                    sector[4092..].copy_from_slice(&d[4..8]);
                    data += PAGE;
                }
                r.patches
                    .insert(r.base.checked_add(at).ok_or(Limit)?, sector);
            }
        }
        if data != b.len() {
            return Err(Invalid);
        }
        if p == last {
            break;
        }
        p = e.next;
    }
    if length > 1 << 48 || !length.is_multiple_of(PAGE as u64) {
        return Err(Limit);
    }
    r.expand_window(length)
}

#[test]
fn wrapping_log_replays_to_overlay_only() {
    let guid = [9; 16];
    let mut entry = vec![0u8; 8192];
    entry[..4].copy_from_slice(b"loge");
    entry[9] = 32;
    entry[12..16].copy_from_slice(&((MIB - 4096) as u32).to_le_bytes());
    entry[16] = 7;
    entry[24] = 1;
    entry[32..48].copy_from_slice(&guid);
    entry[48..56].copy_from_slice(&(2 * MIB).to_le_bytes());
    entry[56..64].copy_from_slice(&(3 * MIB).to_le_bytes());
    entry[64..68].copy_from_slice(b"desc");
    entry[68..72].copy_from_slice(b"tail");
    entry[72..80].copy_from_slice(b"new data");
    entry[80..88].copy_from_slice(&(2 * MIB).to_le_bytes());
    entry[88] = 7;
    entry[4096..4100].copy_from_slice(b"data");
    entry[8188] = 7;
    let mut crc = u32::MAX;
    for &b in &entry {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0x82f63b78
            } else {
                crc >> 1
            };
        }
    }
    entry[4..8].copy_from_slice(&(!crc).to_le_bytes());
    let mut bytes = vec![0u8; 3 * MIB as usize];
    let end = 2 * MIB as usize;
    bytes[end - 4096..end].copy_from_slice(&entry[..4096]);
    bytes[MIB as usize..MIB as usize + 4096].copy_from_slice(&entry[4096..]);
    let control = xdzip_codec_api::Cancellation::default();
    let mut source = std::io::Cursor::new(bytes);
    let mut r = ImageReader::new(&mut source, &control, 4 * MIB).unwrap();
    replay(&mut r, MIB, MIB, &guid).unwrap();
    assert_eq!(r.read_at(2 * MIB - 1, 9).unwrap(), b"\x00new data");
    assert_eq!(r.read_at(2 * MIB + 4092, 4).unwrap(), b"tail");
    assert!(source.get_ref()[end..].iter().all(|&v| v == 0));
    // The child now ends before the logged sector. The following physical
    // bytes belong to a parent. Logical growth must not expose or alter them.
    source.get_mut()[end..end + 4].copy_from_slice(b"next");
    let mut r = ImageReader::new(&mut source, &control, 4 * MIB).unwrap();
    r.window(0, 2 * MIB);
    replay(&mut r, MIB, MIB, &guid).unwrap();
    assert_eq!(r.len(), 3 * MIB);
    assert_eq!(r.read_at(2 * MIB, 8).unwrap(), b"new data");
    assert_eq!(r.read_at(3 * MIB - 8, 8).unwrap(), [0; 8]);
    r.window(3 * MIB, 4096);
    assert_eq!(r.read_at(0, 4).unwrap(), b"next");
    let mut r = ImageReader::new(&mut source, &control, 4 * MIB).unwrap();
    r.window(0, 2 * MIB - 4096);
    assert!(replay(&mut r, MIB, MIB, &guid).is_err());
    source.get_mut()[end - 4000] ^= 1;
    let mut r = ImageReader::new(&mut source, &control, 4 * MIB).unwrap();
    assert!(replay(&mut r, MIB, MIB, &guid).is_err());
}
