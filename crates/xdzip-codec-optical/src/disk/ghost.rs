//! Restricted single-partition sector stream. Only the explicitly framed
//! layout is accepted. File-aware records, spans and opaque headers cannot be
//! reinterpreted as a raw partition or authorize another input.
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
pub(super) fn open(r: &mut ImageReader<'_>) -> Result<Disk> {
    let h = r.read_at(0, 512)?;
    if h[..3] != [254, 239, 1] || !matches!(h[3], 0 | 2..=9) || h[8..].iter().any(|&x| x != 0) {
        return Err(Unsupported);
    }
    let mut pos = 512;
    if let (6, n) = record(r, pos)? {
        pos += 10 + n;
    }
    if record(r, pos)? != (0x603, 20) {
        return Err(Unsupported);
    }
    pos += 30;
    let part = r.read_at(pos, 512)?;
    if part[..3] != [254, 239, 2] || part[3..8] != h[3..8] || part[8..].iter().any(|&x| x != 0) {
        return Err(Unsupported);
    }
    pos += 512;
    let end = r.len().checked_sub(34).ok_or(Invalid)?;
    if record(r, end)? != (0x23, 24) {
        return Err(Unsupported);
    }
    let mut ghost = Vec::new();
    while pos < end {
        if ghost.len() >= 262144 {
            return Err(Limit);
        }
        let n = u16le(&r.read_at(pos, 2)?, 0)? as u64;
        if !(3..=33002).contains(&n) || n > end - pos {
            return Err(Invalid);
        }
        ghost.push(Block {
            offset: pos + 2,
            packed: n as usize - 2,
            method: h[3],
            last: pos + n == end,
        });
        pos += n;
    }
    let tail = ghost.last().ok_or(Invalid)?.decode(r)?;
    let size = ((ghost.len() - 1) * BLOCK + tail.len()) as u64;
    Ok(Disk {
        size,
        sector: 512,
        block: BLOCK as u64,
        blocks: vec![],
        bitmap: 0,
        ghost,
    })
}
