//! Read-only virtual disk translation. All metadata and payload reads go back
//! through the same host-owned input. No parent locator grants file authority.
mod exfat;
mod ext4;
mod fat;
pub(crate) mod ghost;
mod log;
pub(crate) mod lznt;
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
#[derive(Default)]
struct Disk {
    fixed: bool,
    identity: u128,
    expected: Option<u128>,
    zeros: std::collections::BTreeSet<u64>,
    maps: std::collections::BTreeMap<u64, u64>,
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
    parents: &'a [Disk],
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
            let mut disk = self.disk;
            let mut parents = self.parents.iter();
            let origin = loop {
                let id = p / disk.block;
                let off = p % disk.block;
                n = n.min(disk.block - off);
                let address = *disk.blocks.get(id as usize).ok_or(Invalid)?;
                if let Some(start) = address {
                    let vhd = disk.bitmap != 0;
                    let bitmap = if vhd {
                        Some(start)
                    } else {
                        disk.maps.get(&id).copied()
                    };
                    if let Some(map_pos) = bitmap {
                        if self
                            .bitmap
                            .as_ref()
                            .is_none_or(|(last, _)| *last != map_pos)
                        {
                            let len = if vhd { disk.bitmap } else { MIB };
                            self.bitmap =
                                Some((map_pos, self.reader.read_at(map_pos, len as usize)?));
                        }
                        let map = &self.bitmap.as_ref().ok_or(Invalid)?.1;
                        let sector = disk.sector;
                        let present = |byte: u64| {
                            let index = if vhd {
                                byte / 512
                            } else {
                                ((id * disk.block + byte) / sector) % (8 * MIB)
                            };
                            let mask = if vhd {
                                128 >> (index % 8)
                            } else {
                                1 << (index % 8)
                            };
                            map[(index / 8) as usize] & mask != 0
                        };
                        let bit = present(off);
                        let mut next = (off / sector + 1) * sector;
                        while next < off + n && present(next) == bit {
                            next += sector;
                        }
                        n = n.min(next - off);
                        if bit {
                            break Some(start + disk.bitmap + off);
                        }
                    } else {
                        break Some(start + off);
                    }
                }
                if disk.zeros.contains(&id) {
                    break None;
                }
                let Some(parent) = parents.next() else {
                    break None;
                };
                disk = parent;
            };
            self.remaining = self.remaining.checked_sub(1).ok_or(Limit)?;
            out.push(match origin {
                Some(start) => Extent::Data {
                    offset: start,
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
    if &b[3..11] == b"EXFAT   " {
        Some("exFAT")
    } else if &b[3..11] == b"NTFS    " {
        Some("NTFS")
    } else if &b[54..57] == b"FAT" || &b[82..85] == b"FAT" {
        Some("FAT")
    } else {
        None
    }
}
pub(super) fn identity(
    reader: &mut ImageReader<'_>,
    format: Format,
    limits: ScanLimits,
) -> Result<Index> {
    let disk = match format {
        Format::Vhd => vhd::open(reader)?,
        Format::Vhdx => vhdx::open(reader)?,
        _ => return Err(Unsupported),
    };
    if disk.expected == Some(0) {
        return Err(Invalid);
    }
    let mut out = IndexBuilder::new(format, limits);
    // Two fixed-width hexadecimal IDs. Never return an embedded path to the host.
    out.push(Node {
        name: format!(
            "{:032x}{:032x}",
            disk.identity,
            disk.expected.unwrap_or_default()
        )
        .into_bytes(),
        directory: false,
        link: false,
        special: false,
        size: 0,
        modified_dos: 0,
        extents: vec![],
    })?;
    Ok(out.finish())
}

pub(super) fn scan(
    reader: &mut ImageReader<'_>,
    format: Format,
    limits: ScanLimits,
    sink: Option<crate::image::PageSink<'_>>,
) -> Result<Index> {
    let mut out = IndexBuilder::new(format, limits);
    out.sink = sink;
    out.disk_window(reader.wim_images())?;
    if format == Format::Gho {
        let header = reader.read_at(0, 512)?;
        if header[8..10] == [1, 1] {
            ghost::files(reader, &header, &mut out)?;
            return Ok(out.finish());
        }
        let disks = ghost::open(reader, &header)?;
        let multiple = disks.len() > 1;
        for (i, disk) in disks.into_iter().enumerate() {
            scan_disk(
                reader,
                std::slice::from_ref(&disk),
                multiple.then_some(i + 1),
                &mut out,
            )?;
        }
        return Ok(out.finish());
    }
    let parts = reader.parts();
    let full = reader.len();
    if parts.is_empty()
        || parts.len() > xdzip_codec_api::MAX_DISK_LAYERS
        || parts.iter().try_fold(0u64, |a, b| a.checked_add(*b)) != Some(full)
    {
        return Err(Invalid);
    }
    let mut layers = vec![];
    let mut seen = std::collections::BTreeSet::new();
    let mut start = 0;
    let mut total_blocks = 0;
    for size in parts {
        reader.window(start, size);
        let mut layer = match format {
            Format::Vhd => vhd::open(reader)?,
            _ => vhdx::open(reader)?,
        };
        if !seen.insert(layer.identity) {
            return Err(Invalid);
        }
        total_blocks += layer.blocks.len();
        if total_blocks > 2_000_000 {
            return Err(Limit);
        }
        for offset in layer
            .blocks
            .iter_mut()
            .flatten()
            .chain(layer.maps.values_mut())
        {
            *offset += start;
        }
        start = start.checked_add(reader.len()).ok_or(Limit)?;
        let done = layer.expected.is_none();
        layers.push(layer);
        if done {
            break;
        }
    }
    reader.window(0, start);
    if layers.last().ok_or(Invalid)?.expected.is_some() {
        return Err(xdzip_codec_api::ScanError::MissingVolume);
    }
    // Child first, base last. A flat chain also avoids recursive destruction.
    for pair in layers.windows(2) {
        let (child, disk) = (&pair[0], &pair[1]);
        if child.expected != Some(disk.identity)
            || disk.identity == 0
            || disk.identity == child.identity
            || child.sector != disk.sector
            || child.size != disk.size
        {
            return Err(Invalid);
        }
    }
    scan_disk(reader, &layers, None, &mut out)?;
    Ok(out.finish())
}
fn scan_disk(
    reader: &mut ImageReader<'_>,
    layers: &[Disk],
    number: Option<usize>,
    out: &mut IndexBuilder,
) -> Result<()> {
    let depth = layers.len();
    let (disk, parents) = layers.split_first().ok_or(Invalid)?;
    let mut vol = Volume {
        reader,
        disk,
        parents,
        start: 0,
        size: disk.size,
        bitmap: None,
        remaining: 1_000_000,
    };
    let boot = vol.read(0, 512)?;
    let parts = if boot[510..512] != [85, 170] && ext4::probe(&mut vol)? {
        vec![(1, 0, disk.size / disk.sector)]
    } else {
        partitions(&mut vol, &boot)?
    };
    if parts.is_empty() {
        return Err(Unsupported);
    }
    if number.is_some() && parts.len() != 1 {
        return Err(Unsupported);
    }
    let multiple = parts.len() > 1;
    // A failing partition may require rolling back its complete tree. Keep
    // the replayable page path for a whole disk with independent partitions.
    if multiple && out.window.selected == 0 && out.sink.is_some() {
        return Err(Unsupported);
    }
    for (id, a, b) in parts {
        out.window.ordinal += 1;
        if out.window.selected != 0 && out.window.ordinal != out.window.selected {
            continue;
        }
        let id = number.unwrap_or(id);
        vol.start = a * disk.sector;
        vol.size = (b - a) * disk.sector;
        let bs = vol.read(0, 512)?;
        let mut kind = is_fs(&bs);
        if kind.is_none() && ext4::probe(&mut vol)? {
            kind = Some(ext4::kind(&mut vol)?);
        }
        let name = format!("{id} - {}/", kind.unwrap_or("Unsupported"));
        if out.window.selected == 0 {
            out.push(Node {
                name: name.as_bytes().to_vec(),
                directory: true,
                link: false,
                special: kind.is_none(),
                size: 0,
                modified_dos: 0,
                extents: vec![],
            })?;
            let mut details = format!(
                "#{id} / {} / {} B / LBA {} / {} B / {} × {depth}{}",
                kind.unwrap_or("?"),
                vol.size,
                a,
                disk.sector,
                if disk.ghost.is_empty() {
                    if !parents.is_empty() {
                        "Diff"
                    } else if disk.fixed {
                        "Fixed"
                    } else {
                        "Dynamic"
                    }
                } else {
                    "Ghost"
                },
                if vol.reader.patches.is_empty() {
                    ""
                } else {
                    " / Log replay"
                }
            );
            let mut append = |value: &str| {
                if !value.is_empty()
                    && !value.chars().any(char::is_control)
                    && details.len() + value.len() + 3 <= 128
                {
                    details.push_str(" / ");
                    details.push_str(value);
                }
            };
            if !parents.is_empty() {
                append(&format!("{} parent(s)", parents.len()));
            }
            if kind == Some("NTFS") {
                match ntfs::label(&mut vol, &bs) {
                    Ok(label) => append(label.trim()),
                    Err(Invalid | Unsupported) => {}
                    Err(error) => return Err(error),
                }
            }
            if kind == Some("FAT") {
                let at = if bs[17..19] == [0, 0] { 66 } else { 38 };
                if bs[at] == 0x29
                    && let Ok(label) = std::str::from_utf8(&bs[at + 5..at + 16])
                    && label.trim() != "NO NAME"
                {
                    append(label.trim());
                }
            }
            if matches!(kind, Some("ext2" | "ext3" | "ext4")) {
                let label = vol.read(1024 + 120, 16)?;
                if let Ok(label) =
                    std::str::from_utf8(label.split(|b| *b == 0).next().unwrap_or_default())
                {
                    append(label.trim());
                }
            }
            out.describe(details)?;
        }
        if out.window.roots {
            continue;
        }
        let checkpoint = out.checkpoint();
        let result = match kind {
            Some("ext2" | "ext3" | "ext4") => ext4::scan(&mut vol, name, out),
            Some("exFAT") => exfat::scan(&mut vol, &bs, name, out),
            Some("FAT") => fat::scan(&mut vol, &bs, name, out),
            Some("NTFS") => ntfs::scan(&mut vol, &bs, name, out),
            _ => Ok(()),
        };
        match result {
            // Only a validated partition table provides an independent boundary.
            // Never downgrade cancellation, I/O or exhausted budgets.
            Err(Invalid | Unsupported) if multiple && out.window.selected == 0 => {
                out.damaged(checkpoint)?
            }
            other => other?,
        }
    }
    Ok(())
}
