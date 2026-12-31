//! Single-part, non-solid Microsoft WIM resources and directory records.
//! SHA-1 here identifies the format's content blobs, not a trusted publisher.
use crate::image::{Extent, ImageReader, Index, IndexBuilder, Node};
use crate::wire::*;
use sha1::{Digest, Sha1};
use std::collections::{BTreeMap, BTreeSet};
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
            if !matches!(method, 2 | 4) || chunk != 32768 {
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
        })
    }
    pub(crate) fn decode(
        &self,
        reader: &mut ImageReader<'_>,
        mut emit: impl FnMut(&[u8]) -> std::result::Result<(), DecodeError>,
    ) -> std::result::Result<(), DecodeError> {
        use DecodeError::Integrity;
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
    let head = reader.read_at(0, 208)?;
    if &head[..8] != b"MSWIM\0\0\0" || u32le(&head, 8)? != 208 {
        return Err(Invalid);
    }
    let flags = u32le(&head, 16)?;
    if u32le(&head, 12)? != 0x10d00
        || flags & 0x78 != 0
        || u32le(&head, 40)? != 0x10001
        || head[55] != 2
    {
        return Err(Unsupported);
    }
    let count = u32le(&head, 44)? as usize;
    if count == 0 || count > 1024 {
        return Err(Limit);
    }
    let len = u64le(&head, 48)? & 0xff_ffff_ffff_ffff;
    let pos = u64le(&head, 56)?;
    if pos < 208 || !len.is_multiple_of(50) || len != u64le(&head, 64)? {
        return Err(Invalid);
    }
    if len > 32 * 1024 * 1024 {
        return Err(Limit);
    }
    let table = reader.read_at(pos, len as usize)?;
    let mut blobs = BTreeMap::new();
    let mut images = Vec::new();
    let mut budget = 64 * 1024 * 1024u64;
    for row in table.as_chunks::<50>().0 {
        reader.check()?;
        if u16le(row, 24)? != 1 {
            return Err(Unsupported);
        }
        let r = Resource::parse(row, reader.len(), u32le(&head, 20)?, flags >> 16)?;
        if r.offset < pos + len && r.offset + r.packed > pos {
            return Err(Invalid);
        }
        if row[7] & 2 != 0 {
            budget = budget.checked_sub(r.size).ok_or(Limit)?;
            images.push(r);
        } else if blobs.insert(r.hash, r).is_some() {
            return Err(Invalid);
        }
    }
    if images.len() != count {
        return Err(Invalid);
    }
    let mut out = IndexBuilder::new(Format::Wim, limits);
    for (id, r) in images.iter().enumerate() {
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
        let mut todo = vec![(root, String::new(), 0)];
        let mut seen = BTreeSet::new();
        while let Some((mut p, parent, depth)) = todo.pop() {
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
                    format!("{}", id + 1)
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
                    todo.push((child, path.clone(), depth + 1));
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
                if depth == 0 {
                    break;
                }
            }
        }
    }
    Ok(out.finish())
}
