//! Independent parsers for Ghost FAT file records and explicit sector streams.
//! Never fall back from an unrecognized file layout to raw partition data.
use super::*;
use std::io::Read;
const BLOCK: usize = 32768;
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Block {
    offset: u64,
    packed: usize,
    method: u8,
    last: bool,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Piece {
    pub(super) block: Block,
    pub(super) offset: usize,
    pub len: usize,
}
impl Piece {
    pub(crate) fn read(&self, r: &mut ImageReader<'_>) -> Result<Vec<u8>> {
        let bytes = self.block.decode(r)?;
        Ok(span(&bytes, self.offset, self.len)?.to_vec())
    }
}
impl Block {
    fn decode(self, r: &mut ImageReader<'_>) -> Result<Vec<u8>> {
        let raw = r.read_at(self.offset, self.packed)?;
        let data = match self.method {
            0 => raw,
            _ if raw.len() <= 4 => return Err(Invalid),
            _ if raw[0] == 1 => raw[4..].to_vec(),
            2 => fast(&raw[4..])?,
            3..=9 => zlib(&raw[4..])?,
            _ => return Err(Unsupported),
        };
        if data.is_empty()
            || data.len() > BLOCK
            || data.len() % 512 != 0
            || (!self.last && data.len() != BLOCK)
        {
            return Err(Invalid);
        }
        Ok(data)
    }
}
fn zlib(data: &[u8]) -> Result<Vec<u8>> {
    if data.len() < 7
        || data[0] & 15 != 8
        || data[0] >> 4 > 7
        || data[1] & 32 != 0
        || !u16::from_be_bytes([data[0], data[1]]).is_multiple_of(31)
    {
        return Err(Invalid);
    }
    let stream = &data[2..data.len() - 4];
    let mut out = Vec::new();
    xdzip_compression::DeflateReader::new(stream, stream.len() as u64)
        .take(BLOCK as u64 + 1)
        .read_to_end(&mut out)
        .map_err(|_| Invalid)?;
    let mut a = 1u32;
    let mut b = 0u32;
    for &byte in &out {
        a = (a + byte as u32) % 65521;
        b = (b + a) % 65521;
    }
    if data[data.len() - 4..] != (b << 16 | a).to_be_bytes() {
        return Err(Invalid);
    }
    Ok(out)
}
fn hash(s: &[u8]) -> usize {
    let key = (s[0] as u32) << 8 ^ (s[1] as u32) << 4 ^ s[2] as u32;
    ((key.wrapping_mul(0u32.wrapping_sub(24993)) >> 4) & 4095) as usize
}
fn fast(b: &[u8]) -> Result<Vec<u8>> {
    let mut history = [None; 4096];
    let mut out = Vec::<u8>::with_capacity(BLOCK);
    let mut pos = 0;
    let mut pending = 0;
    while pos < b.len() {
        let mask = u16le(b, pos)?;
        pos += 2;
        for i in 0..16 {
            if pos == b.len() {
                break;
            }
            if mask & (1 << i) == 0 {
                out.push(b[pos]);
                pos += 1;
                pending += 1;
                if pending == 3 {
                    let start = out.len() - 3;
                    history[hash(&out[start..])] = Some(start);
                    pending -= 1;
                }
            } else {
                let pair = span(b, pos, 2)?;
                pos += 2;
                let key = ((pair[0] as usize & 240) << 4) | pair[1] as usize;
                let n = 3 + (pair[0] & 15) as usize;
                let start = out.len();
                for j in 0..n {
                    let val = if let Some(prev) = history[key] {
                        out[prev + j]
                    } else {
                        b"123456789012345678"[j]
                    };
                    out.push(val);
                }
                for p in start - pending..start {
                    history[hash(&out[p..])] = Some(p);
                }
                pending = 0;
                history[key] = Some(start);
            }
            if out.len() > BLOCK {
                return Err(Invalid);
            }
        }
    }
    Ok(out)
}
fn record(r: &mut ImageReader<'_>, pos: u64) -> Result<(u32, u64)> {
    let h = r.read_at(pos, 10)?;
    if u32le(&h, 4)? != 0x012f18d8 {
        return Err(Unsupported);
    }
    Ok((u32le(&h, 0)?, u16le(&h, 8)? as u64))
}
pub(super) fn open(r: &mut ImageReader<'_>, h: &[u8]) -> Result<Vec<Disk>> {
    if h[..3] != [254, 239, 1] || !matches!(h[3], 0 | 2..=9) || h[8..].iter().any(|&x| x != 0) {
        return Err(Unsupported);
    }
    let mut pos = 512;
    if let (6, n) = record(r, pos)? {
        pos += 10 + n;
    }
    let end = r.len().checked_sub(34).ok_or(Invalid)?;
    if record(r, end)? != (0x23, 24) {
        return Err(Unsupported);
    }
    let mut disks = Vec::new();
    let mut blocks = 0usize;
    while pos < end {
        if disks.len() >= 128 {
            return Err(Limit);
        }
        if record(r, pos)? != (0x603, 20) {
            return Err(Unsupported);
        }
        pos += 30;
        header(r, pos, h)?;
        pos += 512;
        let mut ghost = Vec::new();
        let mut continuation = false;
        while pos < end {
            let n = u16le(&r.read_at(pos, 2)?, 0)? as u64;
            if matches!(n, 0x603 | 0x703) {
                let bytes = r.read_at(pos, 10)?;
                if u32le(&bytes, 4)? == 0x012f18d8 {
                    if n == 0x603 {
                        break;
                    }
                    if ghost.is_empty() || continuation || record(r, pos)? != (0x703, 20) {
                        return Err(Invalid);
                    }
                    pos += 30;
                    if r.read_at(pos, 2)? == [254, 239] {
                        header(r, pos, h)?;
                        pos += 512;
                    }
                    continuation = true;
                    continue;
                }
            }
            if !(3..=33002).contains(&n) || n > end - pos {
                return Err(Invalid);
            }
            blocks += 1;
            if blocks > 1_000_000 {
                return Err(Limit);
            }
            ghost.push(Block {
                offset: pos + 2,
                packed: n as usize - 2,
                method: h[3],
                last: false,
            });
            pos += n;
            continuation = false;
        }
        if pos > end || continuation {
            return Err(Invalid);
        }
        let last = ghost.last_mut().ok_or(Invalid)?;
        last.last = true;
        let tail = last.decode(r)?;
        let size = (ghost.len() as u64 - 1) * BLOCK as u64 + tail.len() as u64;
        disks.push(Disk {
            size,
            sector: 512,
            block: BLOCK as u64,
            ghost,
            ..Disk::default()
        });
    }
    if disks.is_empty() || pos != end {
        return Err(Invalid);
    }
    Ok(disks)
}
fn header(r: &mut ImageReader<'_>, pos: u64, h: &[u8]) -> Result<()> {
    let part = r.read_at(pos, 512)?;
    if part[..3] != [254, 239, 2] || part[3..8] != h[3..8] || part[8..].iter().any(|&x| x != 0) {
        return Err(Unsupported);
    }
    Ok(())
}

// MSB-first CRC with a nonstandard table: the zero slot repeats slot one.
// Verified against the directory and data records of an original Dell GHO.
pub(crate) fn checksum(mut crc: u32, data: &[u8]) -> u32 {
    const TABLE: [u32; 256] = {
        let mut table = [0; 256];
        let mut i = 0;
        while i < 256 {
            let mut c = (if i == 0 { 1 } else { i as u32 }) << 24;
            let mut j = 0;
            while j < 8 {
                c = (c << 1) ^ if c >> 31 != 0 { 0x04c11db7 } else { 0 };
                j += 1;
            }
            table[i] = c;
            i += 1;
        }
        table
    };
    for &byte in data {
        crc = (crc << 8) ^ TABLE[((crc >> 24) as u8 ^ byte) as usize];
    }
    crc
}

// The low byte denotes the record type. The high bytes of the first
// records can contain writer-specific values. Data bit 8 marks the last chunk.
fn body(r: &mut ImageReader<'_>, pos: &mut u64, kind: u8, size: usize) -> Result<Vec<u8>> {
    let (tag, len) = record(r, *pos)?;
    if tag as u8 != kind || len != size as u64 {
        return Err(Invalid);
    }
    let bytes = r.read_at(*pos + 10, size)?;
    *pos += 10 + len;
    Ok(bytes)
}

pub(super) fn files(r: &mut ImageReader<'_>, h: &[u8], out: &mut IndexBuilder) -> Result<()> {
    // Only the stored, single FAT partition layout has a verified framing.
    if h[..4] != [254, 239, 1, 0]
        || h[52] != 3
        || h[64..66] != [1, 1]
        || h[67] == 0
        || !h[67].is_multiple_of(2)
        || r.parts().len() != 1
    {
        return Err(Unsupported);
    }
    let padding = u64::from(h[67]) * 256;
    let mut pos = 512 + padding;
    let part = r.read_at(pos, 512)?;
    if part[..3] != [254, 239, 3] || part[3..66] != h[3..66] {
        return Err(Invalid);
    }
    pos += 512;
    let boot = body(r, &mut pos, 0x17, 512)?;
    if boot[510..] != [85, 170]
        || u16le(&boot, 11)? != 512
        || (&boot[54..57] != b"FAT" && &boot[82..85] != b"FAT")
    {
        return Err(Unsupported);
    }
    let end = r.len().checked_sub(34).ok_or(Invalid)?;
    let mut trailer = end;
    let tail = body(r, &mut trailer, 0x23, 24)?;
    let catalog = u64le(&tail, 16)?.checked_sub(10).ok_or(Invalid)?;
    if catalog > u16::MAX as u64 || u64le(&tail, 8)? != padding + catalog + 10 {
        return Err(Invalid);
    }
    let stop = end.checked_sub(u64le(&tail, 8)?).ok_or(Invalid)?;
    if record(r, stop + padding)? != (5, catalog) {
        return Err(Invalid);
    }
    let mut prefix = String::new();
    let mut parents = Vec::new();
    let mut long = vec![];
    loop {
        if pos >= stop {
            return Err(Invalid);
        }
        let row = body(r, &mut pos, 4, 56)?;
        if checksum(0, &row[..32]) != u32le(&row, 32)? {
            return Err(Invalid);
        }
        if row[0] == 0 {
            if !long.is_empty() || row[..32] != [0; 32] {
                return Err(Invalid);
            }
            let Some(n) = parents.pop() else { break };
            prefix.truncate(n);
            continue;
        }
        if row[11] == 15 {
            if long.len() >= 20 {
                return Err(Limit);
            }
            long.push(row[..32].try_into().unwrap());
            continue;
        }
        if row[11] & 8 != 0 || &row[..11] == b".          " || &row[..11] == b"..         " {
            if !long.is_empty() {
                return Err(Invalid);
            }
            continue;
        }
        let directory = row[11] & 16 != 0;
        let mut name = format!("{prefix}{}", fat::filename(&row, &long)?);
        long.clear();
        let size = u64::from(u32le(&row, 28)?);
        let mut extents = vec![];
        let mut crc = None;
        if directory {
            if parents.len() >= 256 || name.len() >= 4096 {
                return Err(Limit);
            }
            parents.push(prefix.len());
            name.push('/');
            prefix.clone_from(&name);
        } else if size != 0 {
            let mut remaining = size;
            while remaining != 0 {
                let (tag, n) = record(r, pos)?;
                if tag as u8 != 2
                    || n != remaining.min(BLOCK as u64)
                    || (tag & 256 != 0) != (remaining == n)
                    || pos + 10 + n > stop
                {
                    return Err(Invalid);
                }
                extents.push(Extent::Data {
                    offset: pos + 10,
                    length: n,
                });
                remaining -= n;
                pos += 10 + n;
            }
            let sums = body(r, &mut pos, 3, 20)?;
            if sums[..4] != sums[4..8] {
                return Err(Invalid);
            }
            crc = Some(u32le(&sums, 0)?);
        }
        out.push_ghost(
            Node {
                name: name.into_bytes(),
                directory,
                link: false,
                special: false,
                size,
                modified_dos: u32le(&row, 22)?,
                extents,
            },
            crc,
        )?;
    }
    if body(r, &mut pos, 0x17, 512)? != boot || pos != stop {
        return Err(Invalid);
    }
    Ok(())
}
