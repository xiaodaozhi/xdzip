//! UDF 1.02, ECMA-167 parts 2–4. One read-only physical partition.
//! All addressing below is in 2048-byte sectors. Volume tags use absolute
//! sectors, file-set tags and short allocation descriptors use partition LBAs.
use super::*;
use crate::udf::crc16;

const PART: usize = 257;
const BLOCK: u32 = SECTOR as u32;
const REV: u16 = 0x102;

fn put(d: &mut [u8], at: usize, bytes: &[u8]) {
    d[at..at + bytes.len()].copy_from_slice(bytes);
}
fn word(d: &mut [u8], at: usize, n: u16) {
    put(d, at, &n.to_le_bytes());
}
fn long(d: &mut [u8], at: usize, n: u32) {
    put(d, at, &n.to_le_bytes());
}
fn quad(d: &mut [u8], at: usize, n: u64) {
    put(d, at, &n.to_le_bytes());
}
fn extent(d: &mut [u8], at: usize, size: u32, block: usize) {
    long(d, at, size);
    long(d, at + 4, block as u32);
}
fn tag(d: &mut [u8], id: u16, lba: usize, len: usize) {
    word(d, 0, id);
    word(d, 2, 2);
    word(d, 6, 1);
    let crc = crc16(&d[16..len]);
    word(d, 8, crc);
    word(d, 10, (len - 16) as u16);
    long(d, 12, lba as u32);
    d[4] = d[..16].iter().fold(0u8, |sum, b| sum.wrapping_add(*b));
}
fn charset(d: &mut [u8], at: usize) {
    put(d, at + 1, b"OSTA Compressed Unicode");
}
fn label(d: &mut [u8], at: usize, len: usize, name: &[u8]) {
    d[at] = 8;
    put(d, at + 1, name);
    d[at + len - 1] = (name.len() + 1) as u8;
}
fn domain(d: &mut [u8], at: usize) {
    put(d, at + 1, b"*OSTA UDF Compliant");
    word(d, at + 24, REV);
    d[at + 26] = 3;
}
fn implementation(d: &mut [u8], at: usize) {
    put(d, at + 1, b"*XDZip");
}
fn date(d: &mut [u8], at: usize, time: [u8; 7]) {
    word(d, at, 0x1000);
    word(d, at + 2, 1900 + u16::from(time[0]));
    put(d, at + 4, &time[1..6]);
}
fn sector(data: &mut [u8], n: usize) -> &mut [u8] {
    &mut data[n * SECTOR..(n + 1) * SECTOR]
}
fn anchor(d: &mut [u8], lba: usize) {
    extent(d, 16, 16 * BLOCK, 32);
    extent(d, 24, 16 * BLOCK, 48);
    tag(d, 2, lba, 512);
}
fn volume(data: &mut [u8], partition_blocks: u32, nodes: &[Node]) {
    for (n, id) in [b"BEA01", b"NSR02", b"TEA01"].into_iter().enumerate() {
        let d = sector(data, n + 16);
        put(d, 1, id);
        d[6] = 1;
    }
    let time = nodes.iter().map(|n| n.time).max().unwrap_or(timestamp(0));
    for start in [32, 48] {
        let d = sector(data, start);
        long(d, 16, 1);
        label(d, 24, 32, b"XDZIP");
        for off in [56, 58, 60, 62] {
            word(d, off, 1);
        }
        long(d, 64, 1);
        long(d, 68, 1);
        label(d, 72, 128, b"0000000000000001XDZIP");
        charset(d, 200);
        charset(d, 264);
        date(d, 376, time);
        implementation(d, 388);
        tag(d, 1, start, 512);

        let d = sector(data, start + 1);
        long(d, 16, 2);
        put(d, 21, b"*UDF LV Info");
        word(d, 44, REV);
        charset(d, 52);
        label(d, 116, 128, b"XDZIP");
        implementation(d, 352);
        tag(d, 4, start + 1, 512);

        let d = sector(data, start + 2);
        long(d, 16, 3);
        word(d, 20, 1);
        put(d, 25, b"+NSR02");
        long(d, 184, 1);
        long(d, 188, PART as u32);
        long(d, 192, partition_blocks);
        implementation(d, 196);
        tag(d, 5, start + 2, 512);

        let d = sector(data, start + 3);
        long(d, 16, 4);
        charset(d, 20);
        label(d, 84, 128, b"XDZIP");
        long(d, 212, BLOCK);
        domain(d, 216);
        extent(d, 248, 2 * BLOCK, 0);
        long(d, 264, 6);
        long(d, 268, 1);
        implementation(d, 272);
        extent(d, 432, 2 * BLOCK, 64);
        put(d, 440, &[1, 6, 1, 0, 0, 0]);
        tag(d, 6, start + 3, 446);
        let d = sector(data, start + 4);
        long(d, 16, 5);
        tag(d, 7, start + 4, 24);
        tag(sector(data, start + 5), 8, start + 5, 512);
    }
    // Closed logical volume, no allocated space remains free.
    let d = sector(data, 64);
    date(d, 16, time);
    long(d, 28, 1);
    quad(d, 40, nodes.len() as u64 + 16);
    long(d, 72, 1);
    long(d, 76, 46);
    long(d, 84, partition_blocks);
    implementation(d, 88);
    let dirs = nodes.iter().filter(|n| n.directory).count();
    long(d, 120, (nodes.len() - dirs) as u32);
    long(d, 124, dirs as u32);
    for at in [128, 130, 132] {
        word(d, at, REV);
    }
    tag(d, 9, 64, 134);
    tag(sector(data, 65), 8, 65, 512);
    anchor(sector(data, 256), 256);

    let d = sector(data, PART);
    date(d, 16, time);
    word(d, 28, 3);
    word(d, 30, 3);
    long(d, 32, 1);
    long(d, 36, 1);
    charset(d, 48);
    label(d, 112, 128, b"XDZIP");
    charset(d, 240);
    label(d, 304, 32, b"XDZIP");
    extent(d, 400, BLOCK, 2);
    domain(d, 416);
    tag(d, 256, 0, 512);
    tag(sector(data, PART + 1), 8, 1, 512);
}

fn fid(nodes: &[Node], child: usize, parent: bool, bytes: &mut Vec<u8>) {
    let node = &nodes[child];
    let name = node.name.rsplit('/').next().unwrap_or("");
    let short = name.is_ascii();
    let len = if parent {
        0
    } else if short {
        1 + name.len()
    } else {
        1 + 2 * name.chars().count()
    };
    let size = (38 + len).next_multiple_of(4);
    let start = bytes.len();
    bytes.resize(start + size, 0);
    let d = &mut bytes[start..];
    word(d, 16, 1);
    d[18] = if parent {
        10
    } else if node.directory {
        2
    } else {
        0
    };
    d[19] = len as u8;
    extent(d, 20, BLOCK, 2 + child);
    if !parent {
        if short {
            d[38] = 8;
            put(d, 39, name.as_bytes());
        } else {
            d[38] = 16;
            for (at, c) in name.encode_utf16().enumerate() {
                put(d, 39 + at * 2, &c.to_be_bytes());
            }
        }
    }
    tag(d, 257, start / SECTOR - PART, size);
}

pub(super) fn entry(
    d: &mut [u8],
    nodes: &[Node],
    index: usize,
    block: usize,
    size: u32,
) -> Result<(), EncodeError> {
    let node = &nodes[index];
    word(d, 20, 4);
    word(d, 24, 1);
    d[27] = if node.directory { 4 } else { 5 };
    word(d, 34, 0x210); // contiguous, non-relocatable, short allocation descriptors
    long(d, 36, u32::MAX);
    long(d, 40, u32::MAX);
    long(d, 44, if node.directory { 0x14a5 } else { 0x1084 });
    let subdirs = node
        .children
        .iter()
        .filter(|&&i| nodes[i].directory)
        .count();
    word(
        d,
        48,
        (1 + subdirs).try_into().map_err(|_| EncodeError::Limit)?,
    );
    quad(d, 56, size.into());
    quad(d, 64, size.div_ceil(BLOCK).into());
    for at in [72, 84, 96] {
        date(d, at, node.time);
    }
    long(d, 108, 1);
    implementation(d, 128);
    if index != 0 {
        quad(d, 160, index as u64 + 15);
    }
    // The high two bits of the extent length encode the allocation type.
    // Split large files on a block boundary without inserting inter-extent padding.
    let mut remaining = size;
    let mut pos = block;
    let mut end = 176;
    while remaining > 0 {
        let take = remaining.min((1 << 30) - BLOCK);
        extent(d, end, take, pos);
        end += 8;
        remaining -= take;
        pos += blocks(take as usize);
    }
    long(d, 172, (end - 176) as u32);
    tag(d, 261, index + 2, end);
    Ok(())
}

pub(crate) fn encode(
    input: &dyn EncodeInput,
    output: &mut dyn EncodeOutput,
    settings: EncodeSettings<'_>,
    cancel: &Cancellation,
    progress: &mut dyn FnMut(EncodeProgress<'_>),
) -> Result<(), EncodeError> {
    if settings.method != "physical"
        || settings.level != 0
        || settings.password.is_some()
        || settings.solid
        || settings.encrypt_headers
    {
        return Err(EncodeError::Unsupported);
    }
    let nodes = Plan::tree(input.entries(), cancel, true)?;
    let head = (PART + 2 + nodes.len()) * SECTOR;
    // Even an empty directory has a parent FID occupying a full sector.
    let directories = nodes.iter().filter(|node| node.directory).count();
    if head + directories * SECTOR > METADATA {
        return Err(EncodeError::Limit);
    }
    let mut meta = vec![0; head];
    for (i, node) in nodes.iter().enumerate().filter(|(_, n)| n.directory) {
        checked(cancel)?;
        let start = meta.len();
        if start >= METADATA {
            return Err(EncodeError::Limit);
        }
        let block = start / SECTOR - PART;
        fid(&nodes, node.parent, true, &mut meta);
        for &child in &node.children {
            checked(cancel)?;
            fid(&nodes, child, false, &mut meta);
            if meta.len() > METADATA {
                return Err(EncodeError::Limit);
            }
        }
        let len = meta.len() - start;
        meta.resize(start + blocks(len) * SECTOR, 0);
        entry(
            sector(&mut meta, PART + 2 + i),
            &nodes,
            i,
            block,
            len as u32,
        )?;
    }
    let mut next = meta.len() / SECTOR - PART;
    for (i, node) in nodes.iter().enumerate().filter(|(_, n)| !n.directory) {
        checked(cancel)?;
        entry(sector(&mut meta, PART + 2 + i), &nodes, i, next, node.size)?;
        next += blocks(node.size as usize);
    }
    let last = PART + next + 256;
    if (last + 1) as u64 * SECTOR as u64 > IMAGE {
        return Err(EncodeError::Limit);
    }
    volume(&mut meta, next as u32, &nodes);
    for chunk in meta.chunks(128 << 10) {
        checked(cancel)?;
        output.write_all(chunk).map_err(|_| EncodeError::Output)?;
    }
    write_files(&nodes, input, output, cancel, progress)?;
    let mut tail = vec![0; 257 * SECTOR];
    anchor(sector(&mut tail, 0), last - 256);
    anchor(sector(&mut tail, 256), last);
    for chunk in tail.chunks(128 << 10) {
        checked(cancel)?;
        output.write_all(chunk).map_err(|_| EncodeError::Output)?;
    }
    output.flush().map_err(|_| EncodeError::Output)
}
