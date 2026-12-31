//! Read-only virtual disk translation. All metadata and payload reads go back
//! through the same host-owned input. No parent locator grants file authority.
mod fat;
pub(crate) mod ghost;
mod ntfs;
mod vhd;
mod vhdx;
use crate::image::{Extent, ImageReader, Index, IndexBuilder, Node};
use crate::wire::*;
use xdzip_codec_api::{
    Format,
    ScanError::{Invalid, Limit, Unsupported},
    ScanLimits,
};
use xdzip_compression::Crc32;

const MIB: u64 = 1 << 20;
struct Disk {
    size: u64,
    sector: u64,
    block: u64,
    blocks: Vec<Option<u64>>,
    bitmap: u64,
    ghost: Vec<ghost::Block>,
}
struct Volume<'a, 'b> {
    reader: &'a mut ImageReader<'b>,
    disk: &'a Disk,
    start: u64,
    size: u64,
    bitmap: Option<(u64, Vec<u8>)>,
    remaining: usize,
}
impl Volume<'_, '_> {
    // Split at allocation boundaries, including VHD per-sector presence bits.
    fn extents(&mut self, pos: u64, len: u64) -> Result<Vec<Extent>> {
        if pos.checked_add(len).is_none_or(|end| end > self.size) {
            return Err(Invalid);
        }
        let mut out = Vec::new();
        let mut p = self.start + pos;
        let end = p + len;
        while p < end {
            self.reader.check()?;
            let b = p / self.disk.block;
            let off = p % self.disk.block;
            let mut n = (self.disk.block - off).min(end - p);
            if !self.disk.ghost.is_empty() {
                self.remaining = self.remaining.checked_sub(1).ok_or(Limit)?;
                out.push(Extent::Ghost(ghost::Piece {
                    block: *self.disk.ghost.get(b as usize).ok_or(Invalid)?,
                    offset: off as usize,
                    len: n as usize,
                }));
                p += n;
                continue;
            }
            let mut base = *self.disk.blocks.get(b as usize).ok_or(Invalid)?;
            if let Some(start) = base
                && self.disk.bitmap > 0
            {
                if self.bitmap.as_ref().is_none_or(|(last, _)| *last != start) {
                    self.bitmap = Some((
                        start,
                        self.reader.read_at(start, self.disk.bitmap as usize)?,
                    ));
                }
                let map = &self.bitmap.as_ref().unwrap().1;
                let present =
                    |byte: u64| map[(byte / 4096) as usize] & (128 >> (byte / 512 % 8)) != 0;
                let bit = present(off);
                let mut next = (off / 512 + 1) * 512;
                while next < off + n && present(next) == bit {
                    next += 512;
                }
                n = n.min(next - off);
                base = bit.then_some(start + self.disk.bitmap);
            }
            self.remaining = self.remaining.checked_sub(1).ok_or(Limit)?;
            out.push(match base {
                Some(start) => Extent::Data {
                    offset: start + off,
                    length: n,
                },
                None => Extent::Zero { length: n },
            });
            p += n;
        }
        Ok(out)
    }
    fn read(&mut self, pos: u64, len: usize) -> Result<Vec<u8>> {
        if len > 16 * 1024 * 1024 {
            return Err(Limit);
        }
        let mut out = vec![0; len];
        let mut i = 0;
        for e in self.extents(pos, len as u64)? {
            match e {
                Extent::Data { offset, length } => {
                    self.reader
                        .read_exact_at(offset, &mut out[i..i + length as usize])?;
                    i += length as usize;
                }
                Extent::Zero { length } => i += length as usize,
                Extent::Ghost(piece) => {
                    out[i..i + piece.len].copy_from_slice(&piece.read(self.reader)?);
                    i += piece.len;
                }
                _ => return Err(Invalid),
            }
        }
        Ok(out)
    }
}

fn crc(data: &[u8]) -> u32 {
    let mut c = Crc32::new();
    c.update(data);
    c.checksum()
}
fn partitions(vol: &mut Volume<'_, '_>, boot: &[u8]) -> Result<Vec<(usize, u64, u64)>> {
    let sector = vol.disk.sector;
    let sectors = vol.size / sector;
    let mut items = Vec::new();
    if boot[510..512] != [85, 170] {
        return Err(Unsupported);
    }
    if boot[450] == 0xee {
        let mut h = vol.read(sector, sector as usize)?;
        let n = u32le(&h, 12)? as usize;
        let expected = u32le(&h, 16)?;
        h[16..20].fill(0);
        if &h[..8] != b"EFI PART"
            || n < 92
            || crc(span(&h, 0, n)?) != expected
            || u64le(&h, 24)? != 1
        {
            return Err(Invalid);
        }
        let first = u64le(&h, 40)?;
        let last = u64le(&h, 48)?;
        let lba = u64le(&h, 72)?;
        let count = u32le(&h, 80)? as usize;
        let width = u32le(&h, 84)? as usize;
        if count > 4096 || !(128..=1024).contains(&width) || !width.is_multiple_of(8) {
            return Err(Limit);
        }
        if lba < 2
            || lba >= first
            || first > last
            || last >= sectors
            || (count * width) as u64 > (first - lba) * sector
        {
            return Err(Invalid);
        }
        let table = vol.read(lba * sector, count * width)?;
        if crc(&table) != u32le(&h, 88)? {
            return Err(Invalid);
        }
        for (i, row) in table.chunks_exact(width).enumerate() {
            if row[..16] == [0; 16] {
                continue;
            }
            let a = u64le(row, 32)?;
            let b = u64le(row, 40)?;
            if a < first || a > b || b > last {
                return Err(Invalid);
            }
            items.push((i + 1, a, b + 1));
        }
    } else if is_fs(boot).is_some() {
        items.push((1, 0, sectors));
    } else {
        for (i, row) in boot[446..510].as_chunks::<16>().0.iter().enumerate() {
            if row[4] == 0 {
                continue;
            }
            let a = u32le(row, 8)? as u64;
            let b = a + u32le(row, 12)? as u64;
            if a == 0 || a >= b || b > sectors || !matches!(row[0], 0 | 128) {
                return Err(Invalid);
            }
            items.push((i + 1, a, b));
        }
    }
    if items.len() > 128 {
        return Err(Limit);
    }
    items.sort_unstable_by_key(|v| v.1);
    if items.windows(2).any(|w| w[0].2 > w[1].1) {
        return Err(Invalid);
    }
    Ok(items)
}
fn is_fs(b: &[u8]) -> Option<&'static str> {
    if b[510..512] != [85, 170] {
        return None;
    }
    if &b[3..11] == b"NTFS    " {
        Some("NTFS")
    } else if &b[54..57] == b"FAT" || &b[82..85] == b"FAT" {
        Some("FAT")
    } else {
        None
    }
}
pub(super) fn scan(
    reader: &mut ImageReader<'_>,
    format: Format,
    limits: ScanLimits,
) -> Result<Index> {
    let disk = if format == Format::Gho {
        ghost::open(reader)?
    } else if format == Format::Vhd {
        vhd::open(reader)?
    } else {
        vhdx::open(reader)?
    };
    let mut vol = Volume {
        reader,
        disk: &disk,
        start: 0,
        size: disk.size,
        bitmap: None,
        remaining: 1_000_000,
    };
    let boot = vol.read(0, 512)?;
    let parts = partitions(&mut vol, &boot)?;
    let mut out = IndexBuilder::new(format, limits);
    if parts.is_empty() {
        return Err(Unsupported);
    }
    for (id, a, b) in parts {
        vol.start = a * disk.sector;
        vol.size = (b - a) * disk.sector;
        let bs = vol.read(0, 512)?;
        let kind = is_fs(&bs);
        let name = format!("{id} - {}/", kind.unwrap_or("Unsupported"));
        out.push(Node {
            name: name.as_bytes().to_vec(),
            directory: true,
            link: false,
            special: kind.is_none(),
            size: 0,
            modified_dos: 0,
            extents: vec![],
        })?;
        match kind {
            Some("FAT") => fat::scan(&mut vol, &bs, name, &mut out)?,
            Some("NTFS") => ntfs::scan(&mut vol, &bs, name, &mut out)?,
            _ => {}
        }
    }
    Ok(out.finish())
}
