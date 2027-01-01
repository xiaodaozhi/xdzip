//! VHD 1.0 fixed and dynamic base disks (big-endian).
use super::*;
fn be(b: &[u8], p: usize) -> u64 {
    u32::from_be_bytes(b[p..p + 4].try_into().unwrap()) as u64
}
fn wide(b: &[u8], p: usize) -> u64 {
    u64::from_be_bytes(b[p..p + 8].try_into().unwrap())
}
fn valid(b: &[u8], p: usize) -> bool {
    let sum: u32 = b[..p].iter().chain(&b[p + 4..]).map(|&v| v as u32).sum();
    (!sum) as u64 == be(b, p)
}
pub(super) fn open(r: &mut ImageReader<'_>) -> Result<Disk> {
    let tail = r.len().checked_sub(512).ok_or(Invalid)?;
    let h = r.read_at(tail, 512)?;
    if &h[..8] != b"conectix" || !valid(&h, 64) || be(&h, 12) != 65536 || h[84] != 0 {
        return Err(Invalid);
    }
    let size = wide(&h, 48);
    if size == 0 || !size.is_multiple_of(512) || size > 2 << 40 {
        return Err(Invalid);
    }
    let identity = u128::from_be_bytes(h[68..84].try_into().unwrap());
    match be(&h, 60) {
        2 if size == tail && wide(&h, 16) == u64::MAX => {
            return Ok(Disk {
                fixed: true,
                ghost: vec![],
                size,
                sector: 512,
                block: size,
                blocks: vec![Some(0)],
                bitmap: 0,
                identity,
                ..Disk::default()
            });
        }
        3 | 4 => {}
        _ => return Err(Invalid),
    }
    let pos = wide(&h, 16);
    if pos < 512 || !pos.is_multiple_of(512) || r.read_at(0, 512)? != h {
        return Err(Invalid);
    }
    let d = r.read_at(pos, 1024)?;
    if &d[..8] != b"cxsparse" || !valid(&d, 36) || be(&d, 24) != 65536 {
        return Err(Invalid);
    }
    let table = wide(&d, 16);
    let n = be(&d, 28);
    let block = be(&d, 32);
    if !block.is_power_of_two()
        || !(512..=256 * MIB).contains(&block)
        || n != size.div_ceil(block)
        || n > 2_000_000
        || table < pos + 1024
        || !table.is_multiple_of(512)
    {
        return Err(Invalid);
    }
    let bat = r.read_at(table, n as usize * 4)?;
    let bitmap = (block / 512).div_ceil(4096) * 512;
    let mut blocks = Vec::with_capacity(n as usize);
    let mut used = Vec::new();
    for i in 0..n as usize {
        let sector = be(&bat, i * 4);
        if sector == 0xffff_ffff {
            blocks.push(None);
            continue;
        }
        let p = sector * 512;
        if p < table + n * 4 || p + bitmap + block > tail {
            return Err(Invalid);
        }
        used.push(p);
        blocks.push(Some(p));
    }
    used.sort_unstable();
    if used.windows(2).any(|w| w[0] + bitmap + block > w[1]) {
        return Err(Invalid);
    }
    Ok(Disk {
        fixed: false,
        ghost: vec![],
        size,
        sector: 512,
        block,
        blocks,
        bitmap,
        identity,
        expected: (be(&h, 60) == 4).then(|| u128::from_be_bytes(d[40..56].try_into().unwrap())),
        ..Disk::default()
    })
}
