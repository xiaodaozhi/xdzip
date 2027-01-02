//! NTFS base records. Do not follow reparse points or expose deleted names,
//! alternate streams, uninitialized allocation tails or filesystem metadata.
use super::*;
use std::collections::{BTreeMap, BTreeSet};
use xdzip_codec_api::time::filetime_dos_utc;
fn fixup(b: &mut [u8]) -> Result<()> {
    if &b[..4] != b"FILE" {
        return Err(Invalid);
    }
    let p = u16le(b, 4)? as usize;
    let n = u16le(b, 6)? as usize;
    if n != 1 + b.len() / 512 || p < 42 || p + n * 2 > 510 {
        return Err(Invalid);
    }
    for i in 1..n {
        if b[i * 512 - 2..i * 512] != b[p..p + 2] {
            return Err(Invalid);
        }
        b.copy_within(p + 2 * i..p + 2 * i + 2, i * 512 - 2);
    }
    Ok(())
}
pub(super) fn attrs(b: &[u8]) -> Result<Vec<&[u8]>> {
    let mut p = u16le(b, 20)? as usize;
    let used = span(b, 0, u32le(b, 24)? as usize)?;
    if p < 42 {
        return Err(Invalid);
    }
    let mut items = vec![];
    while u32le(used, p)? != u32::MAX {
        let len = u32le(used, p + 4)? as usize;
        if len < 24 || !len.is_multiple_of(8) {
            return Err(Invalid);
        }
        items.push(span(used, p, len)?);
        p += len;
    }
    Ok(items)
}
pub(super) fn resident(a: &[u8]) -> Result<&[u8]> {
    if a[8] != 0 {
        return Err(Unsupported);
    }
    span(a, u16le(a, 20)? as usize, u32le(a, 16)? as usize)
}
fn int(b: &[u8], signed: bool) -> Result<i64> {
    if b.is_empty() || b.len() > 8 {
        return Err(Invalid);
    }
    let mut bytes = [if signed && b[b.len() - 1] & 128 != 0 {
        255
    } else {
        0
    }; 8];
    bytes[..b.len()].copy_from_slice(b);
    Ok(i64::from_le_bytes(bytes))
}
// Each run encodes an unsigned count and a signed delta from the previous
// allocated LCN. Sparse runs have no delta and consume only logical space.
fn runs(a: &[u8], cluster: u64, volume: u64) -> Result<Vec<(Option<u64>, u64)>> {
    if a[8] != 1 || u16le(a, 12)? & 0x7ffe != 0 {
        return Err(Unsupported);
    }
    let mut p = u16le(a, 32)? as usize;
    if p < 64 {
        return Err(Invalid);
    }
    let mut lcn = 0i64;
    let mut total = 0u64;
    let mut result = vec![];
    loop {
        let h = *a.get(p).ok_or(Invalid)?;
        p += 1;
        if h == 0 {
            break;
        }
        let n = (h & 15) as usize;
        let m = (h >> 4) as usize;
        let count = int(span(a, p, n)?, false)?;
        p += n;
        if count <= 0 {
            return Err(Invalid);
        }
        let bytes = (count as u64).checked_mul(cluster).ok_or(Invalid)?;
        let start = if m == 0 {
            None
        } else {
            lcn = lcn.checked_add(int(span(a, p, m)?, true)?).ok_or(Invalid)?;
            p += m;
            let base = u64::try_from(lcn)
                .map_err(|_| Invalid)?
                .checked_mul(cluster)
                .ok_or(Invalid)?;
            if base.checked_add(bytes).is_none_or(|end| end > volume) {
                return Err(Invalid);
            }
            Some(base)
        };
        total = total.checked_add(bytes).ok_or(Invalid)?;
        result.push((start, bytes));
    }
    if (total / cluster).checked_add(u64le(a, 16)?)
        != Some(u64le(a, 24)?.checked_add(1).ok_or(Invalid)?)
        || u64le(a, 56)? > u64le(a, 48)?
    {
        return Err(Invalid);
    }
    Ok(result)
}
type Runs = Vec<(Option<u64>, u64)>;
fn content(
    v: &mut Volume<'_, '_>,
    attributes: &[Vec<u8>],
    cluster: u64,
) -> Result<(u64, Vec<Extent>)> {
    let a = &attributes[0];
    if a[8] == 0 && attributes.len() != 1 {
        return Err(Invalid);
    }
    if a[8] == 0 {
        let bytes = resident(a)?;
        return Ok((bytes.len() as u64, vec![Extent::Inline(bytes.to_vec())]));
    }
    let size = u64le(a, 48)?;
    let init = u64le(a, 56)?;
    let mut left = init;
    let mut output = Vec::new();
    let mut mapped = Runs::new();
    let mut bytes = 0u64;
    for part in attributes {
        if part[8] != 1 || u64le(part, 16)? != bytes / cluster || u16le(part, 12)? != u16le(a, 12)?
        {
            return Err(Invalid);
        }
        for (p, n) in runs(part, cluster, v.size)? {
            bytes = bytes.checked_add(n).ok_or(Invalid)?;
            mapped.push((p, n));
        }
    }
    if bytes < size {
        return Err(Invalid);
    }
    if u16le(a, 12)? & 1 != 0 {
        if u16le(a, 34)? != 4 || cluster > 4096 {
            return Err(Unsupported);
        }
        let unit = cluster * 16;
        let mut at = 0;
        let mut filled = 0;
        let mut pieces: Vec<(u64, u64)> = vec![];
        for (mut start, mut n) in mapped {
            while n > 0 && left > 0 {
                v.reader.check()?;
                let take = n.min(unit - at);
                if let Some(p) = start {
                    if filled != at {
                        return Err(Invalid);
                    }
                    pieces.push((p, take));
                    filled += take;
                    start = Some(p + take);
                }
                at += take;
                n -= take;
                if at == unit {
                    let length = unit.min(left);
                    if filled == 0 {
                        output.push(Extent::Zero { length });
                    } else {
                        let mut physical = vec![];
                        let mut remain = if filled == unit { length } else { filled };
                        for (p, take) in pieces.drain(..) {
                            let read = take.min(remain);
                            physical.extend(v.extents(p, read)?);
                            remain -= read;
                        }
                        if filled == unit {
                            output.extend(physical);
                        } else {
                            output.push(Extent::Ntfs(lznt::Unit {
                                len: length as usize,
                                pieces: physical,
                            }));
                        }
                    }
                    if output.len() > 250_000 {
                        return Err(Limit);
                    }
                    left -= length;
                    at = 0;
                    filled = 0;
                }
            }
        }
        if left != 0 {
            return Err(Invalid);
        }
    } else {
        for (start, n) in mapped {
            if left == 0 {
                break;
            }
            let length = left.min(n);
            if let Some(p) = start {
                output.extend(v.extents(p, length)?);
            } else {
                output.push(Extent::Zero { length });
            }
            left -= length;
        }
    }
    if size > init {
        output.push(Extent::Zero {
            length: size - init,
        });
    }
    Ok((size, output))
}
struct Item {
    directory: bool,
    link: bool,
    special: bool,
    data: Vec<Vec<u8>>,
    list: Option<Vec<u8>>,
    modified_dos: u32,
}
fn mft_start(v: &mut Volume<'_, '_>, boot: &[u8]) -> Result<(Vec<u8>, u64, usize)> {
    let sector = u16le(boot, 11)? as u64;
    let cluster = sector * boot[13] as u64;
    if sector != v.disk.sector
        || !cluster.is_power_of_two()
        || cluster > 65536
        || u64le(boot, 40)? > v.size / sector
    {
        return Err(Invalid);
    }
    let record = match boot[64] as i8 {
        k @ -16..=-9 => 1usize << (-k),
        k if k > 0 => cluster as usize * k as usize,
        _ => return Err(Unsupported),
    };
    if !record.is_power_of_two() || record > 65536 {
        return Err(Unsupported);
    }
    let mft_pos = u64le(boot, 48)?.checked_mul(cluster).ok_or(Invalid)?;
    let mut first = v.read(mft_pos, record)?;
    fixup(&mut first)?;
    Ok((first, cluster, record))
}
// Read only $Volume from the first allocated MFT run. Never guess its
// address if the initial run is too short or the record has bad fixups.
pub(super) fn label(v: &mut Volume<'_, '_>, boot: &[u8]) -> Result<String> {
    let (first, cluster, record) = mft_start(v, boot)?;
    let fields = attrs(&first)?;
    let data = fields
        .into_iter()
        .find(|a| a[..4] == [128, 0, 0, 0] && a[9] == 0)
        .ok_or(Invalid)?;
    let extents = runs(data, cluster, v.size)?;
    let Some(&(Some(start), len)) = extents.first() else {
        return Err(Invalid);
    };
    if len < 4 * record as u64 || start != u64le(boot, 48)?.checked_mul(cluster).ok_or(Invalid)? {
        return Err(Invalid);
    }
    let mut volume = v.read(start + 3 * record as u64, record)?;
    fixup(&mut volume)?;
    if u16le(&volume, 22)? & 1 == 0 {
        return Err(Invalid);
    }
    for a in attrs(&volume)? {
        if u32le(a, 0)? == 0x60 && a[9] == 0 {
            return utf16(resident(a)?);
        }
    }
    Ok(String::new())
}
pub(super) fn scan(
    v: &mut Volume<'_, '_>,
    boot: &[u8],
    prefix: String,
    out: &mut IndexBuilder,
) -> Result<()> {
    let (first, cluster, record) = mft_start(v, boot)?;
    let fields = attrs(&first)?;
    let a = fields
        .into_iter()
        .find(|a| a[..4] == [128, 0, 0, 0] && a[9] == 0)
        .ok_or(Invalid)?;
    let length = u64le(a, 56)?;
    if length > v.size || length % record as u64 != 0 || length < record as u64 * 6 {
        return Err(Limit);
    }
    if u64le(a, 16)? != 0 || u16le(a, 12)? != 0 {
        return Err(Unsupported);
    }
    let mut nodes = BTreeMap::new();
    let mut children = BTreeMap::<u64, Vec<(String, u64)>>::new();
    let mut extra = BTreeMap::new();
    let mut consumed = 0;
    let mut page = Vec::new();
    let mut id = 0u64;
    let mut retained = 0usize;
    for (start, n) in runs(a, cluster, v.size)? {
        let mut pos = start.ok_or(Invalid)?;
        let mut left = n.min(length - consumed);
        while left != 0 {
            let take = left.min(MIB);
            page.extend(v.read(pos, take as usize)?);
            consumed += take;
            pos += take;
            left -= take;
            let whole = page.len() / record * record;
            for b in page[..whole].chunks_exact_mut(record) {
                v.reader.check()?;
                let key_id = id;
                id += 1;
                if key_id < 16 && key_id != 5 || b.iter().all(|&x| x == 0) {
                    continue;
                }
                fixup(b)?;
                let flags = u16le(b, 22)?;
                if flags & 1 == 0 {
                    continue;
                }
                let key = key_id | (u64::from(u16le(b, 16)?) << 48);
                let base = u64le(b, 32)?;
                // Charge the live maps and saved attributes, not vacant MFT slots.
                // Leave room for directory queues, the active page and decode buffers.
                if (nodes.len() + extra.len())
                    .saturating_mul(192)
                    .saturating_add(retained)
                    > 448 << 20
                {
                    return Err(Limit);
                }
                if base != 0 {
                    for a in attrs(b)? {
                        if u32le(a, 0)? == 0x80 && a[9] == 0 {
                            retained += a.len();
                            if extra
                                .insert((base, key, u16le(a, 14)?), a.to_vec())
                                .is_some()
                            {
                                return Err(Invalid);
                            }
                        }
                    }
                    continue;
                }
                let mut item = Item {
                    directory: flags & 2 != 0,
                    link: false,
                    special: false,
                    data: vec![],
                    list: None,
                    modified_dos: 0,
                };
                for a in attrs(b)? {
                    match u32le(a, 0)? {
                        0x10 => {
                            let s = resident(a)?;
                            item.modified_dos = filetime_dos_utc(u64le(s, 8)?);
                            let attr = u32le(s, 32)?;
                            item.link = attr & 1024 != 0;
                            item.special |= attr & 0x4000 != 0;
                        }
                        0x20 if a[8] == 0 => {
                            let list = resident(a)?;
                            retained += list.len();
                            item.list = Some(list.to_vec());
                        }
                        0x20 => item.special = true,
                        0x30 if key_id != 5 => {
                            let s = resident(a)?;
                            let parent = u64le(s, 0)?;
                            if s.get(65) == Some(&2) {
                                continue;
                            }
                            let len = *s.get(64).ok_or(Invalid)? as usize;
                            let name = utf16(span(s, 66, 2 * len)?)?;
                            retained += name.len() + 64;
                            children.entry(parent).or_default().push((name, key));
                        }
                        0x80 if a[9] == 0 => {
                            item.special |= u16le(a, 12)? & 0x7ffe != 0 || !item.data.is_empty();
                            retained += a.len();
                            item.data.push(a.to_vec());
                        }
                        0xc0 => item.link = true,
                        _ => {}
                    }
                }
                nodes.insert(key, item);
            }
            page.drain(..whole);
        }
    }
    if consumed != length || !page.is_empty() {
        return Err(Unsupported);
    }
    for (&key, node) in &mut nodes {
        let Some(list) = node.list.take() else {
            continue;
        };
        let mut p = 0;
        while p < list.len() {
            let n = u16le(&list, p + 4)? as usize;
            if n < 26 {
                return Err(Invalid);
            }
            let field = span(&list, p, n)?;
            p += n;
            let other = u64le(field, 16)?;
            if u32le(field, 0)? == 128 && field[6] == 0 && other != key {
                if let Some(a) = extra.remove(&(key, other, u16le(field, 24)?)) {
                    if a[8] != 1 || u64le(&a, 16)? != u64le(field, 8)? {
                        return Err(Invalid);
                    }
                    node.data.push(a);
                } else {
                    node.special = true
                }
            }
        }
        node.data.sort_by_key(|a| u64le(a, 16).unwrap_or_default());
    }
    let root = *nodes
        .keys()
        .find(|&&key| key & 0xffff_ffff_ffff == 5)
        .ok_or(Invalid)?;
    if !nodes[&root].directory {
        return Err(Invalid);
    }
    let mut todo = std::collections::VecDeque::from([(root, prefix, 0)]);
    let mut seen = BTreeSet::new();
    while let Some((parent, prefix, depth)) = todo.pop_front() {
        if !out.descend(depth) {
            continue;
        }
        if !seen.insert(parent) {
            return Err(Invalid);
        }
        if depth > 256 || prefix.len() > 4096 {
            return Err(Limit);
        }
        for (leaf, key) in children.remove(&parent).unwrap_or_default() {
            let node = nodes.get(&key).ok_or(Invalid)?;
            let mut name = format!("{prefix}{leaf}");
            let mut special = node.special;
            let (size, extents) = if node.directory {
                name.push('/');
                if !node.link {
                    todo.push_back((key, name.clone(), depth + 1));
                }
                (0, vec![])
            } else if !special && !node.link && !node.data.is_empty() {
                match content(v, &node.data, cluster) {
                    Ok(content) => content,
                    Err(Invalid | Unsupported) => {
                        // The record and name were independently verified. A bad
                        // run list must not expose a prefix or hide other files.
                        special = true;
                        (0, vec![])
                    }
                    Err(e) => return Err(e),
                }
            } else {
                special = true;
                (0, vec![])
            };
            out.push(Node {
                name: name.into_bytes(),
                directory: node.directory,
                link: node.link,
                special,
                size,
                modified_dos: node.modified_dos,
                extents,
            })?;
        }
    }
    Ok(())
}
