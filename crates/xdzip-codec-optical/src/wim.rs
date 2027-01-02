//! WIM/SWM part-local resources and solid ESD streams.
//! SHA-1 here identifies the format's content blobs, not a trusted publisher.
use crate::image::{Extent, ImageReader, Index, IndexBuilder, Node};
use crate::wire::*;
use sha1::{Digest, Sha1};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use xdzip_codec_api::{
    Format,
    ScanError::{self, *},
    ScanLimits,
    payload::DecodeError,
    time::filetime_dos_utc,
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Resource {
    offset: u64,
    packed: u64,
    pub size: u64,
    chunk: u32,
    method: u32,
    hash: [u8; 20],
    solid: Option<(u64, Arc<Solid>)>,
}
#[derive(Debug, Eq, PartialEq)]
struct Solid {
    size: u64,
    offsets: Vec<u64>,
}
impl Resource {
    fn parse(row: &[u8], length: u64, chunk: u32, method: u32) -> Result<Self> {
        let packed = u64le(row, 0)? & 0xff_ffff_ffff_ffff;
        let offset = u64le(row, 8)?;
        let size = u64le(row, 16)?;
        if row[7] & !6 != 0 {
            return Err(Unsupported);
        }
        if offset < 208
            || offset.checked_add(packed).is_none_or(|end| end > length)
            || packed == 0
            || size == 0
        {
            return Err(Invalid);
        }
        let method = if row[7] & 4 != 0 {
            if !matches!((method, chunk), (2 | 4, 32768) | (8, 4096..=67108864))
                || !chunk.is_power_of_two()
            {
                return Err(Unsupported);
            }
            method
        } else {
            if packed != size {
                return Err(Invalid);
            }
            0
        };
        Ok(Self {
            offset,
            packed,
            size,
            method,
            chunk,
            hash: span(row, 30, 20)?.try_into().unwrap(),
            solid: None,
        })
    }
    pub(crate) fn decode(
        &self,
        reader: &mut ImageReader<'_>,
        mut emit: impl FnMut(&[u8]) -> std::result::Result<(), DecodeError>,
    ) -> std::result::Result<(), DecodeError> {
        use DecodeError::Integrity;
        if let Some((offset, ref solid)) = self.solid {
            let end = offset.checked_add(self.size).ok_or(Integrity)?;
            let chunk = self.chunk as u64;
            let mut sha = Sha1::new();
            // The validated table is shared across all blobs. Only decompress
            // chunks covering this stream, reusing the previous chunk when possible.
            for i in offset / chunk..end.div_ceil(chunk) {
                reader.check().map_err(crate::decode_error)?;
                let start = i * chunk;
                let n = chunk.min(solid.size - start);
                let pos = solid.offsets[i as usize];
                let packed = solid.offsets[i as usize + 1] - pos;
                if reader.solid.as_ref().is_none_or(|(key, _)| *key != pos) {
                    reader.solid = None;
                    reader.charge_solid(n).map_err(crate::decode_error)?;
                    let data = reader
                        .read_at(pos, packed as usize)
                        .map_err(crate::decode_error)?;
                    let bytes = if n == packed {
                        data
                    } else {
                        crate::lzms::decode(&data, n as usize, || reader.check())
                            .map_err(crate::decode_error)?
                    };
                    reader.solid = Some((pos, bytes));
                }
                let bytes = &reader.solid.as_ref().ok_or(Integrity)?.1;
                let part = bytes
                    .get(offset.saturating_sub(start) as usize..(end - start).min(n) as usize)
                    .ok_or(Integrity)?;
                sha.update(part);
                emit(part)?;
            }
            if <[u8; 20]>::from(sha.finalize()) != self.hash {
                return Err(Integrity);
            }
            return Ok(());
        }
        let chunk = if self.method == 0 {
            65536
        } else {
            self.chunk as u64
        };
        let count = self.size.div_ceil(chunk);
        let stride = if self.size > u32::MAX as u64 { 8 } else { 4 };
        let bytes = if self.method == 0 {
            0
        } else {
            (count - 1) * stride
        };
        if bytes >= self.packed || bytes > 4 * 1024 * 1024 {
            return Err(Integrity);
        }
        let table = reader
            .read_at(self.offset, bytes as usize)
            .map_err(crate::decode_error)?;
        let mut start = 0;
        let mut sha = Sha1::new();
        for i in 0..count {
            let expected = (self.size - i * chunk).min(chunk);
            let end = if self.method == 0 {
                start + expected
            } else if i + 1 == count {
                self.packed - bytes
            } else if stride == 4 {
                u32le(&table, (i * stride) as usize).map_err(crate::decode_error)? as u64
            } else {
                u64le(&table, (i * stride) as usize).map_err(crate::decode_error)?
            };
            if end <= start || end - start > expected || end > self.packed - bytes {
                return Err(Integrity);
            }
            let data = reader
                .read_at(self.offset + bytes + start, (end - start) as usize)
                .map_err(crate::decode_error)?;
            let decoded = if end - start == expected {
                data
            } else if self.method == 8 {
                crate::lzms::decode(&data, expected as usize, || reader.check())
                    .map_err(crate::decode_error)?
            } else if self.method == 2 {
                xdzip_compression::wim_xpress(&data, expected as usize).map_err(|_| Integrity)?
            } else {
                xdzip_compression::wim_lzx(&data, expected as usize).map_err(|_| Integrity)?
            };
            sha.update(&decoded);
            emit(&decoded)?;
            start = end;
        }
        if <[u8; 20]>::from(sha.finalize()) != self.hash {
            return Err(Integrity);
        }
        Ok(())
    }
}

pub(super) fn scan(reader: &mut ImageReader<'_>, limits: ScanLimits) -> Result<Index> {
    enumerate(reader, limits, None)
}
pub(super) fn enumerate(
    reader: &mut ImageReader<'_>,
    limits: ScanLimits,
    mut stream: Option<&mut dyn FnMut(Index) -> Result<()>>,
) -> Result<Index> {
    let first = reader.read_at(0, 208)?;
    let count = u32le(&first, 44)? as usize;
    let parts = reader.parts();
    if count == 0 || count > 1024 || parts.is_empty() || parts.len() > 1024 {
        return Err(Limit);
    }
    if u16le(&first, 42)? as usize != parts.len() {
        return Err(ScanError::MissingVolume);
    }
    let method = match u32le(&first, 16)? >> 16 {
        0 => "Store",
        2 => "XPRESS",
        4 => "LZX",
        8 => "LZMS",
        _ => "WIM",
    };
    let part_count = parts.len();
    let description = |i: usize| {
        format!(
            "{}/{} / {} / {} B / WIM {}.{}.{} / {} vol.",
            i + 1,
            count,
            method,
            u32::from_le_bytes(first[20..24].try_into().unwrap()),
            first[14],
            first[13],
            first[12],
            part_count
        )
    };
    let mut order = reader.wim_images();
    let page = match order {
        Some([0, id, skip, root])
            if *root <= 257 && *skip as usize <= xdzip_codec_api::MAX_WIM_ENTRIES =>
        {
            order = Some(std::slice::from_ref(id));
            Some((*skip as usize, *root))
        }
        _ => None,
    };
    let interactive = order.is_some() && page.is_none();
    let mut ordinal = 0usize;
    let order: Vec<usize> = match order {
        Some(ids) => {
            let mut seen = BTreeSet::new();
            ids.iter()
                .map(|&i| {
                    if i == 0 || i as usize > count || !seen.insert(i) {
                        return Err(Invalid);
                    }
                    Ok(i as usize - 1)
                })
                .collect::<Result<_>>()?
        }
        None => (0..count).collect(),
    };
    let mut base = 0u64;
    let mut blobs = BTreeMap::new();
    let mut images = Vec::new();
    let mut budget = 256 << 20;
    let mut tables = 64u64 << 20;
    let labels = labels(reader, &first, parts[0], count)?;
    for (index, length) in parts.into_iter().enumerate() {
        if length < 208 || length > reader.len() - base {
            return Err(Invalid);
        }
        let head = reader.read_at(base, 208)?;
        if &head[..8] != b"MSWIM\0\0\0"
            || u32le(&head, 8)? != 208
            || head[..40] != first[..40]
            || head[42..48] != first[42..48]
            || usize::from(u16le(&head, 40)?) != index + 1
        {
            return Err(Invalid);
        }
        let flags = u32le(&head, 16)?;
        if !matches!(u32le(&head, 12)?, 0x10d00 | 0xe00) || flags & 0x70 != 0 || head[55] != 2 {
            return Err(Unsupported);
        }
        let len = u64le(&head, 48)? & 0xff_ffff_ffff_ffff;
        let pos = u64le(&head, 56)?;
        if pos < 208
            || !len.is_multiple_of(50)
            || len != u64le(&head, 64)?
            || pos.checked_add(len).is_none_or(|e| e > length)
        {
            return Err(Invalid);
        }
        if order.is_empty() {
            base += length;
            continue;
        }
        tables = tables.checked_sub(len).ok_or(Limit)?;
        let table = reader.read_at(base + pos, len as usize)?;
        // Blob offsets are relative to the concatenated uncompressed resources
        // of this contiguous solid run. Descriptors can follow their blobs.
        for run in table
            .as_chunks::<50>()
            .0
            .chunk_by(|a, b| (a[7] == 16) == (b[7] == 16))
        {
            let descriptor =
                |row: &&[u8; 50]| row[7] == 16 && row[16..24] == (1u64 << 32).to_le_bytes();
            let mut packs = BTreeMap::new();
            let mut logical = 0u64;
            for row in run
                .iter()
                .filter(descriptor)
                .chain(run.iter().filter(|row| !descriptor(row)))
            {
                reader.check()?;
                if u16le(row, 24)? as usize != index + 1 {
                    return Err(Invalid);
                }
                let mut r = if row[7] == 16 {
                    let n = u64le(row, 0)? & 0xff_ffff_ffff_ffff;
                    let p = u64le(row, 8)?;
                    match u64le(row, 16)? {
                        0x1_0000_0000 => {
                            if p < 208
                                || n < 20
                                || p.checked_add(n).is_none_or(|e| e > length)
                                || p < pos + len && p + n > pos
                            {
                                return Err(Invalid);
                            }
                            let h = reader.read_at(base + p, 16)?;
                            let chunk = u32le(&h, 8)?;
                            if u32le(&h, 12)? != 3
                                || !chunk.is_power_of_two()
                                || !(4096..=67108864).contains(&chunk)
                            {
                                return Err(Unsupported);
                            }
                            let size = u64le(&h, 0)?;
                            let count = size.div_ceil(chunk as u64);
                            if count == 0 || count > 262144 || 16 + 4 * count > n {
                                return Err(Limit);
                            }
                            tables = tables.checked_sub(8 * (count + 1) + 128).ok_or(Limit)?;
                            let table = reader.read_at(base + p + 16, 4 * count as usize)?;
                            let mut at = base + p + 16 + count * 4;
                            let mut offsets = vec![at];
                            for i in 0..count {
                                let bytes = u32le(&table, 4 * i as usize)? as u64;
                                if bytes == 0 || bytes > (chunk as u64).min(size - i * chunk as u64)
                                {
                                    return Err(Invalid);
                                }
                                at = at.checked_add(bytes).ok_or(Invalid)?;
                                offsets.push(at);
                            }
                            if at != base + p + n {
                                return Err(Invalid);
                            }
                            packs.insert(logical, (p, n, chunk, Arc::new(Solid { size, offsets })));
                            logical = logical.checked_add(size).ok_or(Invalid)?;
                            continue;
                        }
                        0 => {
                            let (&start, pack) = packs.range(..=p).next_back().ok_or(Invalid)?;
                            let (offset, packed, chunk, solid) = pack.clone();
                            let p = p - start;
                            if n == 0 || p.checked_add(n).is_none_or(|e| e > solid.size) {
                                return Err(Invalid);
                            }
                            Resource {
                                offset,
                                packed,
                                size: n,
                                method: 8,
                                chunk,
                                hash: span(row, 30, 20)?.try_into().unwrap(),
                                solid: Some((p, solid)),
                            }
                        }
                        _ => return Err(Unsupported),
                    }
                } else {
                    Resource::parse(row, length, u32le(&head, 20)?, flags >> 16)?
                };
                if r.offset < pos + len && r.offset + r.packed > pos {
                    return Err(Invalid);
                }
                r.offset += base;
                if row[7] & 2 != 0 {
                    if index != 0 || images.len() >= count {
                        return Err(Invalid);
                    }
                    images.push(r);
                } else if blobs.insert(r.hash, r).is_some() {
                    return Err(Invalid);
                }
            }
        }
        base += length;
    }
    if base != reader.len() {
        return Err(Invalid);
    }
    if !order.is_empty() && images.len() != count {
        return Err(Invalid);
    }
    let mut out = IndexBuilder::new(Format::Wim, limits);
    // Roots must keep their IDs and metadata as images are opened. No blob
    // lookup or metadata decompression is needed for the initial page.
    if interactive {
        for (i, label) in labels.iter().enumerate() {
            out.push(Node {
                name: format!("{label}/").into_bytes(),
                directory: true,
                link: false,
                special: false,
                size: 0,
                modified_dos: 0,
                extents: vec![],
            })?;
            out.describe(description(i))?;
        }
    }
    for id in order {
        let r = &images[id];
        budget = u64::checked_sub(budget, r.size).ok_or(Limit)?;
        if r.size > 128 << 20 {
            return Err(Limit);
        }
        let mut data = Vec::with_capacity(r.size as usize);
        r.decode(reader, |bytes| {
            data.extend_from_slice(bytes);
            Ok(())
        })
        .map_err(|e| match e {
            DecodeError::Limit => Limit,
            DecodeError::Cancelled => Cancelled,
            DecodeError::SourceIo => ScanError::Io,
            _ => Invalid,
        })?;
        let root = (u32le(&data, 0)? as usize).max(8).next_multiple_of(8);
        // Interactive pages use breadth-first order so expanding one more
        // level only appends rows. Full non-interactive catalogs keep DFS order.
        let breadth = page.is_some_and(|(_, mode)| mode != 1);
        let max_depth = page
            .and_then(|(_, mode)| mode.checked_sub(1))
            .filter(|&v| v != 0)
            .unwrap_or(256);
        let mut todo = std::collections::VecDeque::from([(root, String::new(), 0u32)]);
        let mut queued = 0usize;
        let mut seen = BTreeSet::new();
        while let Some((mut p, parent, depth)) = todo.pop_front() {
            queued = queued.saturating_sub(parent.len() + 64);
            if depth > 256 || parent.len() > 4096 {
                return Err(Limit);
            }
            loop {
                reader.check()?;
                if !seen.insert(p) || p < root || !p.is_multiple_of(8) {
                    return Err(Invalid);
                }
                let len = usize::try_from(u64le(&data, p)?).map_err(|_| Invalid)?;
                if len == 0 && depth != 0 {
                    break;
                }
                let record = span(&data, p, len)?;
                let attr = u32le(record, 8)?;
                let dir = attr & 16 != 0;
                let link = attr & 1024 != 0;
                let child = usize::try_from(u64le(record, 16)?).map_err(|_| Invalid)?;
                let stamp = filetime_dos_utc(u64le(record, 56)?);
                let mut hash: [u8; 20] = span(record, 64, 20)?.try_into().unwrap();
                let streams = u16le(record, 96)?;
                let n = u16le(record, 100)? as usize;
                let mut path = if depth == 0 {
                    if !dir || link || n != 0 {
                        return Err(Invalid);
                    }
                    labels[id].clone()
                } else {
                    let name = utf16(span(record, 102, n)?)?;
                    if u16le(record, 102 + n)? != 0 {
                        return Err(Invalid);
                    }
                    format!("{parent}{name}")
                };
                p += len.next_multiple_of(8);
                for _ in 0..streams {
                    let l = usize::try_from(u64le(&data, p)?).map_err(|_| Invalid)?;
                    let stream = span(&data, p, l)?;
                    let name_len = u16le(stream, 36)? as usize;
                    span(stream, 38, name_len)?;
                    if name_len == 0 {
                        hash.copy_from_slice(span(stream, 16, 20)?);
                    }
                    p += l.next_multiple_of(8);
                }
                if dir {
                    path.push('/');
                }
                if !dir && child != 0 {
                    return Err(Invalid);
                }
                let (size, extents) = if !dir && !link && hash != [0; 20] {
                    let blob = blobs.get(&hash).ok_or(Invalid)?;
                    (blob.size, vec![Extent::Resource(blob.clone())])
                } else {
                    (0, vec![])
                };
                if dir && !link && child != 0 {
                    if depth >= 256 {
                        return Err(Limit);
                    }
                    if depth < max_depth {
                        queued += path.len() + 64;
                        if queued > 64 << 20 {
                            return Err(Limit);
                        }
                        let next = (child, path.clone(), depth + 1);
                        if breadth {
                            todo.push_back(next);
                        } else {
                            todo.push_front(next);
                        }
                    }
                }
                if depth == 0 && (interactive || page.is_some_and(|(_, mode)| mode != 1)) {
                    break;
                }
                if let Some((skip, _)) = page {
                    ordinal += 1;
                    if ordinal <= skip {
                        if depth == 0 {
                            break;
                        }
                        continue;
                    }
                }
                out.push(Node {
                    name: path.into_bytes(),
                    directory: dir,
                    link,
                    special: attr & 0x4000 != 0,
                    size,
                    modified_dos: stamp,
                    extents,
                })?;
                if stream.is_none()
                    && page.is_some_and(|(skip, _)| ordinal - skip == xdzip_codec_api::MAX_ENTRIES)
                {
                    return Ok(out.finish());
                }
                if let Some(emit) = stream.as_mut() {
                    if ordinal > xdzip_codec_api::MAX_WIM_ENTRIES {
                        return Err(Limit);
                    }
                    if ordinal.is_multiple_of(xdzip_codec_api::MAX_ENTRIES) {
                        emit(out.finish())?;
                        out = IndexBuilder::new(Format::Wim, limits);
                    }
                }
                if depth == 0 {
                    out.describe(description(id))?;
                    break;
                }
            }
        }
    }
    Ok(out.finish())
}

// XML is descriptive only. Keep the index as the stable prefix, do not
// interpret entity declarations or let a label create extra path components.
fn labels(r: &mut ImageReader<'_>, head: &[u8], length: u64, count: usize) -> Result<Vec<String>> {
    let mut roots: Vec<_> = (1..=count).map(|i| i.to_string()).collect();
    let n = u64le(head, 72)? & 0xff_ffff_ffff_ffff;
    let p = u64le(head, 80)?;
    if n == 0
        || n > 2 << 20
        || !n.is_multiple_of(2)
        || p < 208
        || p.checked_add(n).is_none_or(|end| end > length)
        || head[79] != 2
        || n != u64le(head, 88)?
    {
        return Ok(roots);
    }
    let bytes = r.read_at(p, n as usize)?;
    let words: Vec<_> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&v| u16::from_le_bytes(v))
        .collect();
    let Ok(xml) = String::from_utf16(&words) else {
        return Ok(roots);
    };
    let Ok(doc) = roxmltree::Document::parse_with_options(
        xml.trim_matches(['\u{feff}', '\0']),
        roxmltree::ParsingOptions {
            nodes_limit: 50_000,
            ..Default::default()
        },
    ) else {
        return Ok(roots);
    };
    for item in doc
        .root_element()
        .children()
        .filter(|v| v.has_tag_name("IMAGE"))
    {
        let Some(index) = item
            .attribute("INDEX")
            .and_then(|s| s.parse::<usize>().ok())
            .filter(|i| *i >= 1 && *i <= count)
        else {
            continue;
        };
        let field = |path: &[&str]| {
            path.iter()
                .try_fold(item, |node, key| {
                    node.children().find(|n| n.has_tag_name(*key))
                })
                .and_then(|n| n.text())
                .unwrap_or("")
                .trim()
        };
        let title = match field(&["DISPLAYNAME"]) {
            "" => field(&["NAME"]),
            v => v,
        };
        let arch = match field(&["WINDOWS", "ARCH"]) {
            "0" => "x86",
            "9" => "x64",
            "12" => "ARM64",
            "5" => "ARM",
            _ => "",
        };
        let ver = ["MAJOR", "MINOR", "BUILD"].map(|key| field(&["WINDOWS", "VERSION", key]));
        let mut parts = vec![];
        if !title.is_empty() {
            parts.push(
                title
                    .chars()
                    .take(80)
                    .map(|c| {
                        if c.is_control() || "\\/:*?\"<>|".contains(c) {
                            '_'
                        } else {
                            c
                        }
                    })
                    .collect::<String>(),
            );
        }
        if !arch.is_empty() {
            parts.push(arch.into())
        }
        if ver.iter().all(|s| s.parse::<u32>().is_ok()) {
            parts.push(ver.join("."))
        }
        if !parts.is_empty() {
            roots[index - 1] =
                format!("{index} - {}", parts.join(" ").trim_end_matches([' ', '.']));
        }
    }
    Ok(roots)
}
