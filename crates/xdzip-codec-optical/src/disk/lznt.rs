//! NTFS LZNT1 compression units. Tokens cannot refer to another 4 KiB chunk.
use super::*;
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Unit {
    pub len: usize,
    pub pieces: Vec<Extent>,
}
impl Unit {
    pub(crate) fn read(&self, r: &mut ImageReader<'_>) -> Result<Vec<u8>> {
        let mut packed = Vec::new();
        for piece in &self.pieces {
            match piece {
                Extent::Data { offset, length } => {
                    packed.extend(r.read_at(*offset, *length as usize)?)
                }
                Extent::Zero { length } => packed.resize(packed.len() + *length as usize, 0),
                Extent::Ghost(g) => packed.extend(g.read(r)?),
                _ => return Err(Invalid),
            }
            if packed.len() > 65536 {
                return Err(Limit);
            }
        }
        unpack(&packed, self.len)
    }
}
fn unpack(raw: &[u8], len: usize) -> Result<Vec<u8>> {
    let mut p = 0;
    let mut out = Vec::with_capacity(len);
    while out.len() < len {
        let header = u16le(raw, p)?;
        p += 2;
        if header & 0x7000 != 0x3000 {
            return Err(Invalid);
        }
        let data = span(raw, p, usize::from(header & 0xfff) + 1)?;
        p += data.len();
        let base = out.len();
        if header & 0x8000 == 0 {
            if data.len() != 4096 {
                return Err(Invalid);
            }
            out.extend_from_slice(data);
        } else {
            let mut i = 0;
            while i < data.len() {
                let flags = data[i];
                i += 1;
                for bit in 0..8 {
                    if i == data.len() {
                        break;
                    }
                    let here = out.len() - base;
                    if here >= 4096 {
                        return Err(Invalid);
                    }
                    if flags & (1 << bit) == 0 {
                        out.push(data[i]);
                        i += 1;
                    } else {
                        let token = u16le(data, i)? as usize;
                        i += 2;
                        let shift =
                            16 - (usize::BITS - here.saturating_sub(1).leading_zeros()).max(4);
                        let dist = (token >> shift) + 1;
                        let n = (token & ((1 << shift) - 1)) + 3;
                        if dist > here || here + n > 4096 {
                            return Err(Invalid);
                        }
                        for _ in 0..n {
                            out.push(out[out.len() - dist]);
                        }
                    }
                }
            }
            if out.len() - base < 4096 && out.len() < len {
                return Err(Invalid);
            }
        }
    }
    out.truncate(len);
    Ok(out)
}
#[test]
fn token_history_is_local() {
    assert_eq!(
        unpack(&[3, 0xb0, 2, b'A', 0xfc, 0x0f], 4096).unwrap(),
        vec![b'A'; 4096]
    );
    assert!(unpack(&[2, 0xb0, 1, 0, 0], 8).is_err());
    assert!(unpack(&[3, 0xb0, 2, b'A', 0xff, 0x0f], 4096).is_err());
}
