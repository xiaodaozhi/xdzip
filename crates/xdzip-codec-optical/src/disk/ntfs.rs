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
fn attrs(b: &[u8]) -> Result<Vec<&[u8]>> {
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
fn resident(a: &[u8]) -> Result<&[u8]> {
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
    if a[8] != 1 || u64le(a, 16)? != 0 || u16le(a, 12)? & 0x7fff != 0 {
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
    if total / cluster != u64le(a, 24)?.checked_add(1).ok_or(Invalid)?
        || total < u64le(a, 48)?
        || u64le(a, 56)? > u64le(a, 48)?
    {
        return Err(Invalid);
    }
    Ok(result)
}
fn content(v: &mut Volume<'_, '_>, a: &[u8], cluster: u64) -> Result<(u64, Vec<Extent>)> {
    if a[8] == 0 {
        let bytes = resident(a)?;
        return Ok((bytes.len() as u64, vec![Extent::Inline(bytes.to_vec())]));
    }
    let size = u64le(a, 48)?;
    let init = u64le(a, 56)?;
    let mut left = init;
    let mut output = Vec::new();
    for (start, n) in runs(a, cluster, v.size)? {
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
    if size > init {
        output.push(Extent::Zero {
            length: size - init,
        });
    }
    Ok((size, output))
}
struct Item<'a> {
    directory: bool,
    link: bool,
    special: bool,
    data: Option<&'a [u8]>,
    modified_dos: u32,
}
pub(super) fn scan(
    v: &mut Volume<'_, '_>,
    boot: &[u8],
    prefix: String,
    out: &mut IndexBuilder,
) -> Result<()> {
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
    let fields = attrs(&first)?;
    let a = fields
        .into_iter()
        .find(|a| a[..4] == [128, 0, 0, 0] && a[9] == 0)
        .ok_or(Invalid)?;
    let length = u64le(a, 56)?;
    if length > 48 * MIB || length % record as u64 != 0 {
        return Err(Limit);
    }
    let mut mft = Vec::with_capacity(length as usize);
    for (start, n) in runs(a, cluster, v.size)? {
        let mut p = start.ok_or(Invalid)?;
        let mut left = n.min(length - mft.len() as u64);
        while left > 0 {
            let take = left.min(MIB);
            mft.extend_from_slice(&v.read(p, take as usize)?);
            p += take;
            left -= take;
        }
    }
    if mft.len() < record * 6 {
        return Err(Invalid);
    }
    let mut nodes = BTreeMap::new();
    let mut children = BTreeMap::<u64, Vec<(String, u64)>>::new();
    for (id, b) in mft.chunks_exact_mut(record).enumerate() {
        v.reader.check()?;
        if id < 16 && id != 5 || b.iter().all(|&x| x == 0) {
            continue;
        }
        fixup(b)?;
        let flags = u16le(b, 22)?;
        if flags & 1 == 0 || u64le(b, 32)? != 0 {
            continue;
        }
        let key = id as u64 | ((u16le(b, 16)? as u64) << 48);
        let mut item = Item {
            directory: flags & 2 != 0,
            link: false,
            special: false,
            data: None,
            modified_dos: 0,
        };
        for a in attrs(b)? {
            match u32le(a, 0)? {
                0x10 => {
                    let s = resident(a)?;
                    item.modified_dos = filetime_dos_utc(u64le(s, 8)?);
                    let attr = u32le(s, 32)?;
                    item.link = attr & 1024 != 0;
                    item.special |= attr & 0x4800 != 0;
                }
                0x20 => item.special = true,
                0x30 if id != 5 => {
                    let s = resident(a)?;
                    let parent = u64le(s, 0)?;
                    if s.get(65) == Some(&2) {
                        continue;
                    }
                    let len = *s.get(64).ok_or(Invalid)? as usize;
                    let name = utf16(span(s, 66, 2 * len)?)?;
                    children.entry(parent).or_default().push((name, key));
                }
                0x80 if a[9] == 0 => {
                    item.special |= u16le(a, 12)? & 0x7fff != 0 || item.data.is_some();
                    item.data = Some(a);
                }
                0xc0 => item.link = true,
                _ => {}
            }
        }
        nodes.insert(key, item);
    }
    let root = *nodes
        .keys()
        .find(|&&key| key & 0xffff_ffff_ffff == 5)
        .ok_or(Invalid)?;
    if !nodes[&root].directory {
        return Err(Invalid);
    }
    let mut todo = vec![(root, prefix, 0)];
    let mut seen = BTreeSet::new();
    while let Some((parent, prefix, depth)) = todo.pop() {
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
                    todo.push((key, name.clone(), depth + 1));
                }
                (0, vec![])
            } else if !special
                && !node.link
                && let Some(data) = node.data
            {
                content(v, data, cluster)?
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
