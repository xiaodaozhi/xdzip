//! Independent parsers for Ghost FAT and NTFS file records and explicit sector streams.
//! Never fall back from an unrecognized file layout to raw partition data.
use super::*;
use std::io::Read;
const BLOCK: usize = 32768;

/// Only a password accepted by the upstream verifier can create a session.
/// The secret stays in the request-scoped worker, outside the public index.
pub(crate) struct Session(zeroize::Zeroizing<u16>);

pub(crate) fn authenticate(r: &mut ImageReader<'_>, password: Option<&str>) -> Result<()> {
    use dsk_ghost::{gho::GhoContainerHeader, gho_crypto};
    use xdzip_codec_api::ScanError::{PasswordRequired, WrongPassword};
    let h = r.read_at(0, 512)?;
    if h[11] == 0 {
        return Ok(());
    }
    if h[11] != 1 || h[..3] != [254, 239, 1] || h[8..10] != [1, 1] {
        return Err(Unsupported);
    }
    let header = GhoContainerHeader::parse(&mut std::io::Cursor::new(h)).map_err(|_| Invalid)?;
    let verifier = header.password_verifier.ok_or(Invalid)?;
    let password = password.filter(|s| !s.is_empty()).ok_or(PasswordRequired)?;
    let key = zeroize::Zeroizing::new(gho_crypto::gho_seed_from_password(password.as_bytes()));
    if !gho_crypto::gho_verify_seed(&verifier, *key) {
        return Err(WrongPassword);
    }
    r.ghost = Some(Session(key));
    Ok(())
}

fn read_body(r: &mut ImageReader<'_>, pos: u64, length: usize) -> Result<Vec<u8>> {
    let mut bytes = r.read_at(pos, length)?;
    if let Some(session) = &r.ghost {
        dsk_ghost::gho_crypto::gho_decrypt_body(&mut bytes, *session.0);
    }
    Ok(bytes)
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Block {
    offset: u64,
    packed: usize,
    method: u8,
    last: bool,
    file: bool,
    ntfs_len: usize,
    framed_sector: bool,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Piece {
    pub(super) block: Block,
    pub(super) offset: usize,
    pub len: usize,
}
impl Piece {
    pub(crate) fn read(&self, r: &mut ImageReader<'_>) -> Result<Vec<u8>> {
        self.read_checked(r, &mut 0)
    }
    pub(crate) fn read_checked(&self, r: &mut ImageReader<'_>, crc: &mut u32) -> Result<Vec<u8>> {
        let bytes = self.block.decode(r)?;
        if self.block.ntfs_len != 0 {
            if bytes.len() != self.block.ntfs_len {
                return Err(Invalid);
            }
            *crc = !checksum(!*crc, &bytes);
        } else if self.block.file {
            *crc = checksum(*crc, &bytes);
        }
        if self.block.file && self.block.ntfs_len == 0 && bytes.len() != self.len {
            return Err(Invalid);
        }
        Ok(span(&bytes, self.offset, self.len)?.to_vec())
    }
}
impl Block {
    fn decode(self, r: &mut ImageReader<'_>) -> Result<Vec<u8>> {
        let raw = read_body(r, self.offset, self.packed)?;
        if self.file || self.framed_sector {
            return match self.method {
                0 => Ok(raw),
                2 if raw.len() > 4 && raw[0] == 1 => Ok(raw[4..].to_vec()),
                2 if raw.len() > 4 && raw[0] == 0 => fast(&raw[4..]),
                3..=10 => zlib(&raw),
                _ => Err(Unsupported),
            };
        }
        let data = match self.method {
            0 => raw,
            _ if raw.len() <= 4 => return Err(Invalid),
            _ if raw[0] == 1 => raw[4..].to_vec(),
            2 => fast(&raw[4..])?,
            3..=10 => zlib(&raw[4..])?,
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
    if h[..3] != [254, 239, 1] || !matches!(h[3], 0 | 2..=10) || h[8..].iter().any(|&x| x != 0) {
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
                file: false,
                ntfs_len: 0,
                framed_sector: false,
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
    // The terminal catalog and split-volume index are container metadata.
    let bytes = if matches!(kind, 0x23 | 0x24) {
        r.read_at(*pos + 10, size)?
    } else {
        read_body(r, *pos + 10, size)?
    };
    *pos += 10 + len;
    Ok(bytes)
}

pub(super) fn files(r: &mut ImageReader<'_>, h: &[u8], out: &mut IndexBuilder) -> Result<()> {
    if h[11] != u8::from(r.ghost.is_some())
        || (r.ghost.is_none() && h[12..37].iter().any(|&b| b != 0))
    {
        return Err(Unsupported);
    }
    if h[..3] != [254, 239, 1] || !matches!(h[3], 0 | 2..=10) {
        return Err(Unsupported);
    }
    // Norton Ghost 2003 uses fixed four-sector padding on both sides
    // of file records. The trailer must independently agree below.
    let padding = match (h[52], h[64], h[65], h[67]) {
        (10, 1, 0, 0) if r.ghost.is_none() => 2048,
        (3, 1, 1, n) if n != 0 && n.is_multiple_of(2) => u64::from(n) * 256,
        _ => return Err(Unsupported),
    };
    let mut pos = 512 + padding;
    let end = r.len().checked_sub(34).ok_or(Invalid)?;
    let mut trailer = end;
    let tail = body(r, &mut trailer, 0x23, 24)?;
    let spans = u64le(&tail, 0)?;
    let total = u64le(&tail, 16)?;
    let catalog = total.checked_sub(spans).ok_or(Invalid)?;
    if catalog > 64 << 20 || spans > 65545 || u64le(&tail, 8)? != padding + total {
        return Err(Invalid);
    }
    let stop = end.checked_sub(padding + total).ok_or(Invalid)?;
    let mut tables = Vec::new();
    let mut cursor = stop + padding;
    while cursor < end - spans {
        let table = r.read_at(cursor, 10)?;
        let size = u16le(&table, 8)? as u64;
        if table[0] != 5 || size == 0 || tables.len() >= 4096 {
            return Err(Invalid);
        }
        tables.push(u32le(&table, 4)? == 0x012f18d8);
        cursor += 10 + size;
    }
    if cursor != end - spans {
        return Err(Invalid);
    }
    let parts = r.parts();
    if spans == 10 && parts.len() == 1 {
        // A single volume may explicitly encode an empty continuation list.
        // Never treat a missing or truncated list as empty for a split source.
        if record(r, end - spans)? != (0x24, 0) {
            return Err(Invalid);
        }
    } else if spans != 0 {
        let mut cursor = end - spans;
        let data = body(
            r,
            &mut cursor,
            0x24,
            spans.checked_sub(10).ok_or(Invalid)? as usize,
        )?;
        let mut offset = 0;
        // Offsets count logical bytes. Continuation headers are never payload.
        let mut logical = r.len();
        for &size in parts.iter().rev() {
            logical = logical.checked_sub(size).ok_or(Invalid)?;
            if u64le(&data, offset)? != logical {
                return Err(Invalid);
            }
            offset += 8;
            // Embedded paths are descriptive only. The host already vetted every part.
            offset += data[offset..].iter().position(|&x| x == 0).ok_or(Invalid)? + 1;
        }
        if offset != data.len() || cursor != end {
            return Err(Invalid);
        }
    } else if parts.len() != 1 {
        return Err(Invalid);
    }
    // Some whole-disk writers precede the partitions with a separate
    // boot track. Consume exactly its stated length and verify both CRCs.
    let mut boot_partitions = None;
    if r.read_at(pos, 1)? == [6] {
        let (tag, length) = record(r, pos)?;
        if tag as u8 != 6 || length == 0 || !length.is_multiple_of(512) {
            return Err(Invalid);
        }
        pos += 10;
        let boot = sector_stream(r, &mut pos, stop, h[3], 0x603, Some(length))?;
        let mbr = boot.ghost[0].decode(r)?;
        if mbr[510..512] != [85, 170] {
            return Err(Invalid);
        }
        boot_partitions = Some((0..4).filter(|i| mbr[450 + 16 * i] != 0).count());
    }
    let mut number = 0;
    let mut files = 0;
    while pos < stop {
        number += 1;
        if number > 128 {
            return Err(Limit);
        }
        let part = r.read_at(pos, 512)?;
        if part[..2] != [254, 239] || part[3..66] != h[3..66] {
            return Err(Invalid);
        }
        pos += 512;
        let kind = match part[2] {
            2 => {
                let disk = sector_stream(r, &mut pos, stop, h[3], 0x703, None)?;
                // -id includes unallocated trailing space after the MBR partitions.
                if !(h[44] == 1
                    && boot_partitions.is_some_and(|count| count != 0 && number > count))
                {
                    scan_disk(
                        r,
                        std::slice::from_ref(&disk),
                        (h[61] != 1).then_some(number),
                        out,
                    )?;
                }
                continue;
            }
            3 => "FAT",
            4 => "NTFS",
            _ => return Err(Unsupported),
        };
        if tables.get(files).is_none_or(|&fat| part[2] == 3 && !fat) {
            return Err(Invalid);
        }
        files += 1;
        out.window.ordinal += 1;
        let prefix = if tables.len() > 1 || out.window.roots || out.window.selected != 0 {
            let path = format!("{number} - {kind}/");
            if out.window.selected == 0 {
                out.push(Node {
                    name: path.as_bytes().to_vec(),
                    directory: true,
                    link: false,
                    special: false,
                    size: 0,
                    modified_dos: 0,
                    extents: vec![],
                })?;
                out.describe(format!(
                    "#{number} / {kind} / Ghost Z{} / {} vol.",
                    h[3].saturating_sub(1),
                    parts.len()
                ))?;
            }
            path
        } else {
            String::new()
        };
        // Sequential records must still be consumed to validate the next boundary.
        out.window.hide_files = out.window.roots
            || (out.window.selected != 0 && out.window.selected != out.window.ordinal);
        pos = if part[2] == 4 {
            ntfs_files(r, pos, stop, h[3], out, prefix, h[52] == 10)?
        } else {
            fat_files(r, pos, stop, h, out, prefix)?
        };
        out.window.hide_files = false;
    }
    if pos != stop || number == 0 || files != tables.len() {
        return Err(Invalid);
    }
    Ok(())
}

fn sector_stream(
    r: &mut ImageReader<'_>,
    pos: &mut u64,
    stop: u64,
    method: u8,
    tag: u32,
    expected: Option<u64>,
) -> Result<Disk> {
    let mut size = 0u64;
    let mut crc = 0;
    let mut ghost = Vec::new();
    loop {
        r.check()?;
        if *pos >= stop {
            return Err(Invalid);
        }
        let head = r.read_at(*pos, 10)?;
        if u32le(&head, 0)? == tag && u32le(&head, 4)? == 0x012f18d8 {
            let sums = body(r, pos, 3, 20)?;
            if size == 0
                || expected.is_some_and(|value| size != value)
                || u32le(&sums, 0)? != crc
                || sums[..4] != sums[4..8]
            {
                return Err(Invalid);
            }
            break;
        }
        // Store has no per-block length. Only partition boundaries and the
        // explicit boot-track length delimit its final short sector run.
        let (prefix, n) = if method == 0 {
            let remaining = match expected {
                Some(bytes) => bytes.checked_sub(size).ok_or(Invalid)?,
                None => stop.checked_sub(*pos + 30).ok_or(Invalid)?,
            };
            (0, remaining.min(BLOCK as u64))
        } else {
            (2, u16le(&head, 0)? as u64)
        };
        if n <= prefix || n > 33002 || *pos + n > stop || !size.is_multiple_of(BLOCK as u64) {
            return Err(Invalid);
        }
        if ghost.len() >= 1_000_000 {
            return Err(Limit);
        }
        let mut block = Block {
            offset: *pos + prefix,
            packed: (n - prefix) as usize,
            method,
            last: true,
            file: false,
            ntfs_len: 0,
            framed_sector: true,
        };
        let mut data = block.decode(r)?;
        if method == 0 && expected.is_none() {
            // A stored partition need not end on a 32 KiB boundary. The
            // next partition header follows its 30-byte checksum record.
            // Inspect sector boundaries only, then validate both checksums
            // in the usual trailer path on the next iteration.
            for i in (512..data.len().saturating_sub(31)).step_by(512) {
                if data[i..i + 4] == tag.to_le_bytes()
                    && data[i + 4..i + 10] == [0xd8, 0x18, 0x2f, 1, 20, 0]
                    && data[i + 30..i + 32] == [254, 239]
                {
                    block.packed = i;
                    data.truncate(i);
                    break;
                }
            }
        }
        if data.is_empty() || data.len() > BLOCK || !data.len().is_multiple_of(512) {
            return Err(Invalid);
        }
        crc = checksum(crc, &data);
        size += data.len() as u64;
        ghost.push(block);
        *pos += prefix + block.packed as u64;
    }
    Ok(Disk {
        size,
        sector: 512,
        block: BLOCK as u64,
        ghost,
        ..Default::default()
    })
}

fn fat_files(
    r: &mut ImageReader<'_>,
    mut pos: u64,
    stop: u64,
    h: &[u8],
    out: &mut IndexBuilder,
    mut prefix: String,
) -> Result<u64> {
    let boot = body(r, &mut pos, 0x17, 512)?;
    if boot[510..] != [85, 170]
        || u16le(&boot, 11)? != 512
        || (&boot[54..57] != b"FAT" && &boot[82..85] != b"FAT")
    {
        return Err(Unsupported);
    }
    let sectors = match u16le(&boot, 19)? {
        0 => u32le(&boot, 32)?,
        n => u32::from(n),
    };
    let capacity = u64::from(sectors) * 512;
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
                let decoded = remaining.min(BLOCK as u64);
                if tag as u8 != 2
                    || !(1..=33000).contains(&n)
                    || (h[3] == 0 && n != decoded)
                    || (tag & 256 != 0) != (remaining == decoded)
                    || pos + 10 + n > stop
                {
                    return Err(Invalid);
                }
                extents.push(Extent::Ghost(Piece {
                    block: Block {
                        offset: pos + 10,
                        packed: n as usize,
                        method: h[3],
                        last: remaining == decoded,
                        file: true,
                        ntfs_len: 0,
                        framed_sector: false,
                    },
                    offset: 0,
                    len: decoded as usize,
                }));
                remaining -= decoded;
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
        out.describe(format!(
            "FAT / {capacity} B / Ghost Z{}",
            h[3].saturating_sub(1)
        ))?;
    }
    if body(r, &mut pos, 0x17, 512)? != boot || pos > stop {
        return Err(Invalid);
    }
    Ok(pos)
}

// NTFS partition dumps store MFT records with sector fixups already applied.
// The stream is a sequence of typed commands. Never hunt for a magic string
// inside file data. Only stream blocks may be skipped during enumeration.
struct Stream {
    pos: u64,
    stop: u64,
    method: u8,
    blocks: usize,
}
impl Stream {
    fn block(&mut self, r: &mut ImageReader<'_>, len: usize) -> Result<Block> {
        self.blocks += 1;
        if self.blocks > 4_000_000 {
            return Err(Limit);
        }
        let packed = if self.method == 0 {
            len
        } else {
            let n = u16le(&r.read_at(self.pos, 2)?, 0)? as usize;
            self.pos += 2;
            n.checked_sub(2).ok_or(Invalid)?
        };
        if !(1..=33000).contains(&packed) || self.pos + packed as u64 > self.stop {
            return Err(Invalid);
        }
        let offset = self.pos;
        self.pos += packed as u64;
        Ok(Block {
            offset,
            packed,
            method: self.method,
            last: true,
            file: true,
            ntfs_len: len,
            framed_sector: false,
        })
    }
    fn data(&mut self, r: &mut ImageReader<'_>, n: usize) -> Result<Vec<u8>> {
        let b = self.block(r, n)?.decode(r)?;
        if b.len() != n {
            return Err(Invalid);
        }
        Ok(b)
    }
    fn command(&mut self, r: &mut ImageReader<'_>) -> Result<Vec<u8>> {
        // Inspect the decoded record type. Its on-disk representation may
        // be protected even when the file uses no compression.
        let n = if self.method == 0 && read_body(r, self.pos, 1)?[0] != 14 {
            10
        } else {
            16
        };
        let b = self.block(r, n)?.decode(r)?;
        if !matches!(
            (b.len(), b.first(), b.last()),
            (16, Some(14), Some(15)) | (10, Some(15), Some(14)) | (10, Some(10), Some(11))
        ) {
            return Err(Invalid);
        }
        Ok(b)
    }
    fn length(&mut self, r: &mut ImageReader<'_>) -> Result<u64> {
        let b = self.command(r)?;
        if b[0] != 15 {
            return Err(Invalid);
        }
        u64le(&b, 1)
    }
}
// Keep only source spans in the catalog. The original volume backs the
// block index, including encrypted runs. Replay their bounded framing on
// demand and verify the CRC over allocated bytes, including cluster slack.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Run {
    pos: u64,
    end: u64,
    method: u8,
    allocated: u64,
    pub len: u64,
}
impl Run {
    pub(crate) fn decode(
        &self,
        r: &mut ImageReader<'_>,
        crc: &mut u32,
        work: &mut u64,
        sink: &mut dyn xdzip_codec_api::payload::DecodedSink,
    ) -> std::result::Result<(), xdzip_codec_api::payload::DecodeError> {
        use xdzip_codec_api::payload::DecodeError;
        let mut stream = Stream {
            pos: self.pos,
            stop: self.end,
            method: self.method,
            blocks: 0,
        };
        let mut left = self.allocated;
        let mut emit = self.len;
        while left != 0 {
            let n = left.min(BLOCK as u64);
            *work = work.checked_sub(n).ok_or(DecodeError::Limit)?;
            let bytes = stream.data(r, n as usize).map_err(crate::decode_error)?;
            *crc = !checksum(!*crc, &bytes);
            let count = emit.min(n);
            if count != 0 {
                sink.write_chunk(&bytes[..count as usize])?;
            }
            emit -= count;
            left -= n;
        }
        if stream.pos != self.end || emit != 0 {
            return Err(DecodeError::Integrity);
        }
        Ok(())
    }
}
// A hard link stores only another (parent, name, key) relation. Keep
// variable runs in exactly sized slices until their page is published.
struct FileRecord {
    directory: bool,
    link: bool,
    special: bool,
    size: u64,
    modified_dos: u32,
    extents: Box<[Extent]>,
    crc: Option<u32>,
    named: bool,
}
fn ntfs_files(
    r: &mut ImageReader<'_>,
    pos: u64,
    stop: u64,
    method: u8,
    out: &mut IndexBuilder,
    prefix: String,
    legacy: bool,
) -> Result<u64> {
    use std::collections::{BTreeMap, BTreeSet};
    let mut s = Stream {
        pos,
        stop,
        method: 0,
        blocks: 0,
    };
    let start = s.command(r)?;
    let length = if legacy { 864 } else { 2048 };
    if start[..2] != [14, 1] || s.length(r)? != length {
        return Err(Unsupported);
    }
    let header = s.data(r, length as usize)?;
    let sum = s.command(r)?;
    if sum[0] != 10 || u64le(&sum, 1)? != u64::from(!checksum(!0, &header)) {
        return Err(Invalid);
    }
    let boot = if legacy {
        if header[..4] != [3, 0, 1, 0] || header[612..614] != [85, 170] {
            return Err(Invalid);
        }
        &header[102..614]
    } else {
        if &header[2..6] != b"GHPR" || u32le(&header, 528)? != 512 {
            return Err(Invalid);
        }
        &header[532..1044]
    };
    let cluster = u64::from(u16le(boot, 11)?) * u64::from(boot[13]);
    if &boot[3..11] != b"NTFS    "
        || !(512..=65536).contains(&cluster)
        || !cluster.is_power_of_two()
    {
        return Err(Unsupported);
    }
    let capacity = u64le(boot, 40)?
        .checked_mul(u64::from(u16le(boot, 11)?))
        .ok_or(Invalid)?;
    s.method = method;
    let mut nodes = BTreeMap::new();
    let mut children = BTreeMap::<u64, Vec<(String, u64)>>::new();
    // The worker keeps only the namespace and bounded source locators.
    // The receiving host pages the final catalog into its private index.
    let mut budget = 352usize << 20;
    let mut root = None;
    while s.pos < stop {
        // A partition may end only between complete records.
        if r.read_at(s.pos, 2)? == [254, 239] && r.read_at(s.pos, 3)?[2] <= 4 {
            break;
        }
        r.check()?;
        let tag = s.command(r)?;
        if tag[0] != 14 || !matches!(tag[1], 4 | 8) {
            return Err(Unsupported);
        }
        let id = u64le(&tag, 7)?;
        let length = s.length(r)?;
        if !matches!(length, 512 | 1024 | 2048 | 4096) {
            return Err(Unsupported);
        }
        let mft_block = s.block(r, length as usize)?;
        let rec = mft_block.decode(r)?;
        if rec.len() != length as usize {
            return Err(Invalid);
        }
        if tag[1] == 8 {
            continue;
        }
        let mut nonresident = 0u64;
        let mut primary_bytes = 0;
        let mut primary_runs = 0;
        let mut only_data = true;
        let mut next_run = None;
        let mut pieces = vec![];
        let mut allocated = 0u64;
        let crc = loop {
            let cmd = s.command(r)?;
            if cmd[0] == 10 {
                break u32::try_from(u64le(&cmd, 1)?).map_err(|_| Invalid)?;
            }
            if cmd[0] != 14 {
                return Err(Invalid);
            }
            // Each nonresident stream has zero or more numbered runs.
            // A run ordinal is local to its stream, not a cluster address.
            match cmd[1] {
                32 | 64 => {
                    if cmd[1] == 32 {
                        nonresident += 1;
                        only_data &= u32le(&cmd, 2)? == 0x80;
                    }
                    next_run = (cmd[1] == 32).then_some(0);
                    continue;
                }
                2 => {
                    let ordinal = u64le(&cmd, 7)?;
                    if Some(ordinal) != next_run {
                        return Err(Invalid);
                    }
                    next_run = Some(ordinal.checked_add(1).ok_or(Limit)?);
                }
                _ => return Err(Unsupported),
            }
            let mut bytes = s.length(r)?.checked_mul(cluster).ok_or(Limit)?;
            allocated = allocated.checked_add(bytes).ok_or(Limit)?;
            if allocated > capacity {
                return Err(Limit);
            }
            let start = s.pos;
            let run_len = bytes;
            if bytes == 0 {
                return Err(Invalid);
            }
            if method == 0 {
                // Stored runs have no record headers between 32 KiB blocks.
                s.pos = s
                    .pos
                    .checked_add(bytes)
                    .filter(|p| *p <= stop)
                    .ok_or(Invalid)?;
            } else {
                while bytes != 0 {
                    r.check()?;
                    let len = bytes.min(BLOCK as u64) as usize;
                    s.block(r, len)?;
                    bytes -= len as u64;
                }
            }
            if id >= 16 && !out.window.hide_files {
                budget = budget
                    .checked_sub(std::mem::size_of::<Extent>())
                    .ok_or(Limit)?;
                // The unnamed stream precedes named DATA attributes.
                // Keep the latter for record-wide CRC validation only.
                if nonresident == 1 {
                    primary_bytes = allocated;
                    primary_runs += 1;
                }
                pieces.push(Extent::GhostRun(Run {
                    pos: start,
                    end: s.pos,
                    method,
                    allocated: run_len,
                    len: if nonresident == 1 { run_len } else { 0 },
                }));
            }
        };
        if id < 16 && id != 5 {
            continue;
        }
        if &rec[..4] != b"FILE" || id >> 48 != 0 {
            return Err(Invalid);
        }
        let flags = u16le(&rec, 22)?;
        if flags & 1 == 0 || u64le(&rec, 32)? != 0 {
            continue;
        }
        let key = id | (u64::from(u16le(&rec, 16)?) << 48);
        let directory = flags & 2 != 0;
        if id == 5 && directory {
            root = Some(key);
        }
        if out.window.hide_files {
            continue;
        }
        let mut node = Node {
            name: vec![],
            directory,
            link: false,
            special: false,
            size: 0,
            modified_dos: 0,
            extents: vec![],
        };
        let mut expected = None;
        let mut data = None;
        let mut named = false;
        let mut extra_bytes = 0u64;
        let mut extra_streams = 0;
        // Account for a partially occupied B-tree node as well as the key.
        let charge = 2 * (std::mem::size_of::<FileRecord>() + std::mem::size_of::<u64>()) + 16;
        budget = budget.checked_sub(charge).ok_or(Limit)?;
        for a in ntfs::attrs(&rec)? {
            match u32le(a, 0)? {
                0x10 => {
                    let info = ntfs::resident(a)?;
                    node.modified_dos = xdzip_codec_api::time::filetime_dos_utc(u64le(info, 8)?);
                    let attr = u32le(info, 32)?;
                    node.link = attr & 1024 != 0;
                    node.special |= attr & 0x4000 != 0;
                }
                0x30 if id != 5 => {
                    let value = ntfs::resident(a)?;
                    if value.get(65) == Some(&2) {
                        continue;
                    }
                    let name = utf16(span(
                        value,
                        66,
                        2 * usize::from(*value.get(64).ok_or(Invalid)?),
                    )?)?;
                    budget = budget.checked_sub(name.len() + 64).ok_or(Limit)?;
                    children
                        .entry(u64le(value, 0)?)
                        .or_default()
                        .push((name, key));
                }
                0x80 if a[9] == 0 => {
                    node.special |= data.replace(a).is_some() || u16le(a, 12)? != 0;
                }
                // Do not combine named streams with the default file or
                // expose NTFS stream syntax in an output pathname.
                0x80 => {
                    named = true;
                    if a[8] != 0 {
                        // Bind named allocations to validated MFT attributes.
                        node.special |= data.is_none() || a[8] != 1 || u16le(a, 12)? != 0;
                        extra_bytes = extra_bytes.checked_add(u64le(a, 40)?).ok_or(Limit)?;
                        extra_streams += 1;
                    }
                }
                0xc0 => node.link = true,
                0x20 => node.special = true,
                _ => {}
            }
        }
        if !directory && !node.special && !node.link {
            match data {
                Some(a) if a[8] == 0 && allocated == 0 => {
                    let bytes = ntfs::resident(a)?;
                    node.size = bytes.len() as u64;
                    if !bytes.is_empty() {
                        // resident() returns a checked subslice of this record.
                        // Keep the locator instead of decrypted file contents.
                        let offset = bytes
                            .as_ptr()
                            .addr()
                            .checked_sub(rec.as_ptr().addr())
                            .ok_or(Invalid)?;
                        budget = budget
                            .checked_sub(std::mem::size_of::<Extent>())
                            .ok_or(Limit)?;
                        node.extents.push(Extent::Ghost(Piece {
                            block: mft_block,
                            offset,
                            len: bytes.len(),
                        }));
                    }
                }
                Some(a)
                    if a[8] == 1
                        && nonresident == 1 + extra_streams
                        && primary_runs > 0
                        && (extra_streams == 0
                            || (only_data && allocated - primary_bytes == extra_bytes)) =>
                {
                    node.size = u64le(a, 48)?;
                    if node.size > primary_bytes
                        || u64le(a, 56)? != node.size
                        || primary_bytes - node.size >= cluster
                    {
                        node.special = true;
                    } else {
                        let Some(Extent::GhostRun(last)) = pieces.get_mut(primary_runs - 1) else {
                            return Err(Invalid);
                        };
                        last.len = last
                            .len
                            .checked_sub(primary_bytes - node.size)
                            .ok_or(Invalid)?;
                        node.extents = pieces;
                        expected = Some(crc);
                    }
                }
                _ => node.special = true,
            }
        }
        let file = FileRecord {
            directory: node.directory,
            link: node.link,
            special: node.special,
            size: node.size,
            modified_dos: node.modified_dos,
            extents: node.extents.into_boxed_slice(),
            crc: expected,
            named,
        };
        if nodes.insert(key, file).is_some() {
            return Err(Invalid);
        }
    }
    if out.window.hide_files {
        root.ok_or(Invalid)?;
        return Ok(s.pos);
    }
    let mut todo = vec![(root.ok_or(Invalid)?, prefix, 0)];
    let mut seen = BTreeSet::new();
    while let Some((parent, prefix, depth)) = todo.pop() {
        if !seen.insert(parent) {
            return Err(Invalid);
        }
        if depth > 256 || prefix.len() > 4096 {
            return Err(Limit);
        }
        for (leaf, key) in children.remove(&parent).unwrap_or_default() {
            let item = nodes.get(&key).ok_or(Invalid)?;
            let mut name = format!("{prefix}{leaf}");
            if item.directory {
                name.push('/');
                if !item.link {
                    todo.push((key, name.clone(), depth + 1));
                }
            }
            out.push_ghost(
                Node {
                    name: name.into_bytes(),
                    directory: item.directory,
                    link: item.link,
                    special: item.special,
                    size: item.size,
                    modified_dos: item.modified_dos,
                    extents: item.extents.to_vec(),
                },
                item.crc,
            )?;
            out.describe(format!(
                "NTFS / {capacity} B / Ghost{} Z{}{}",
                if legacy { " 2003" } else { "" },
                method.saturating_sub(1),
                if item.named { " / ADS" } else { "" }
            ))?;
        }
    }
    Ok(s.pos)
}
