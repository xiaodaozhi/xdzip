//! Explicit salvage only. Never relax the central-directory reader or grant
//! edit authority. Local headers identify byte ranges, not filesystem objects.
use crate::{
    names::unicode_path,
    payload::{n16, n32},
    record::ExtraFields,
};
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write};
use xdzip_codec_api::{Cancellation, ReadSource};
use xdzip_compression::{Crc32, DeflateReader};
use xdzip_domain::path::PortablePath;

type Result<T> = std::result::Result<T, &'static str>;
/// A single source is bounded to the classic ZIP offset space.
pub const MAX_SOURCE: u64 = 1 << 32;
const LOCAL: u32 = 0x04034b50;
const DESCRIPTOR: u32 = 0x08074b50;
const CENTRAL: u32 = 0x02014b50;
const END: u32 = 0x06054b50;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
/// Independent verification outcome, unrelated to publication.
pub enum Status {
    /// Complete stream, size and checksum matched.
    Verified,
    /// No supported proof or no safe destination name.
    Unverified(&'static str),
    /// Definite truncation or integrity failure.
    Failed(&'static str),
}

/// One local header, distinguished by physical position even for duplicate names.
pub struct Candidate {
    /// Local header byte offset.
    pub offset: u64,
    /// Display name. Only verified candidates may be exported.
    pub name: String,
    /// Result of the read-only pass.
    pub status: Status,
    data: u64,
    packed: u32,
    size: u32,
    checksum: u32,
    method: u16,
}

fn check(cancel: &Cancellation) -> Result<()> {
    cancel.check().map_err(|_| "cancelled")
}

impl Candidate {
    /// Uncompressed length, authoritative only after verification.
    pub fn size(&self) -> u32 {
        self.size
    }

    /// The export pass replays verification into a private stage. A short
    /// stream, excess byte, missing StreamEnd or bad CRC invalidates the stage.
    pub fn replay(
        &self,
        source: &mut dyn ReadSource,
        output: &mut dyn Write,
        cancel: &Cancellation,
    ) -> Result<()> {
        if self.status != Status::Verified {
            return Err("unsupported_feature");
        }
        self.decode(source, output, cancel)
    }

    fn decode(
        &self,
        source: &mut dyn ReadSource,
        output: &mut dyn Write,
        cancel: &Cancellation,
    ) -> Result<()> {
        check(cancel)?;
        source
            .seek(SeekFrom::Start(self.data))
            .map_err(|_| "source_io")?;
        let length = u64::from(self.packed);
        let mut reader: Box<dyn Read + '_> = match self.method {
            0 if self.packed == self.size => Box::new(source.take(length)),
            8 => Box::new(DeflateReader::new(source, length)),
            _ => return Err("integrity_error"),
        };
        let mut crc = Crc32::new();
        let mut left = self.size as usize;
        let mut buffer = [0; 32768];
        loop {
            check(cancel)?;
            let n = reader.read(&mut buffer).map_err(|_| "integrity_error")?;
            if n == 0 {
                break;
            }
            left = left.checked_sub(n).ok_or("integrity_error")?;
            crc.update(&buffer[..n]);
            output.write_all(&buffer[..n]).map_err(|_| "output_io")?;
        }
        if left != 0 || crc.checksum() != self.checksum {
            return Err("integrity_error");
        }
        Ok(())
    }
}

// Carry the rolling signature across buffer boundaries. Stop on the first
// central record. No central offsets or names are interpreted as local data.
fn marker(
    input: &mut impl BufRead,
    mut pos: u64,
    descriptor: bool,
    cancel: &Cancellation,
) -> Result<Option<(u64, u32)>> {
    let mut sig = 0u32;
    loop {
        check(cancel)?;
        let buf = input.fill_buf().map_err(|_| "source_io")?;
        if buf.is_empty() {
            return Ok(None);
        }
        for (index, &byte) in buf.iter().enumerate() {
            sig = (sig >> 8) | (u32::from(byte) << 24);
            if (!descriptor && matches!(sig, LOCAL | CENTRAL | END))
                || (descriptor && sig == DESCRIPTOR)
            {
                input.consume(index + 1);
                return Ok(Some((pos + index as u64 - 3, sig)));
            }
        }
        let count = buf.len();
        input.consume(count);
        pos += count as u64;
    }
}

// A stored payload can itself be a ZIP. Index signed descriptors by
// their implied payload start instead of splitting on an embedded header.
// Scan at most once, even if many descriptors are missing or malformed.
type Descriptors = std::collections::BTreeMap<u64, Option<[u8; 12]>>;
fn descriptors(
    input: &mut BufReader<&mut dyn ReadSource>,
    mut at: u64,
    end: u64,
    cancel: &Cancellation,
) -> Result<Descriptors> {
    let mut index = Descriptors::new();
    let mut hits = 0;
    while let Some((pos, _)) = marker(input, at, true, cancel)? {
        if end - pos < 16 {
            break;
        }
        hits += 1;
        if hits > 65536 {
            return Err("resource_limit");
        }
        let mut fields = [0; 12];
        input.read_exact(&mut fields).map_err(|_| "source_io")?;
        if let Some(start) = pos.checked_sub(u64::from(n32(&fields, 4))) {
            index
                .entry(start)
                .and_modify(|e| *e = None)
                .or_insert(Some(fields));
        }
        // Overlapping signature candidates must not hide a later descriptor.
        at = pos + 4;
        input.seek_relative(-12).map_err(|_| "source_io")?;
    }
    Ok(index)
}

fn classify(entry: &Candidate, flags: u16, extra: &[u8], valid_name: bool) -> Option<Status> {
    use Status::{Failed, Unverified};
    for field in ExtraFields::new(extra) {
        match field {
            Err(_) => return Some(Failed("invalid_header")),
            Ok((1, _)) => return Some(Unverified("zip64")),
            Ok((0x9901, _)) => return Some(Unverified("encrypted")),
            _ => {}
        }
    }
    if flags & 0x41 != 0 {
        return Some(Unverified("encrypted"));
    }
    if flags & !0x080e != 0 || !matches!(entry.method, 0 | 8) {
        return Some(Unverified("unsupported_feature"));
    }
    if !valid_name {
        return Some(Unverified("invalid_encoding"));
    }
    if entry.name.ends_with('/') {
        return Some(Unverified("directory"));
    }
    if PortablePath::parse(&entry.name).is_none() {
        return Some(Unverified("unsafe_name"));
    }
    None
}

/// Scan local records in physical order, without creating any files.
pub fn scan(source: &mut dyn ReadSource, cancel: &Cancellation) -> Result<Vec<Candidate>> {
    use Status::{Failed, Unverified, Verified};
    check(cancel)?;
    let end = source.seek(SeekFrom::End(0)).map_err(|_| "source_io")?;
    if end > MAX_SOURCE {
        return Err("resource_limit");
    }
    let mut input = BufReader::with_capacity(65536, source);
    let mut entries = Vec::new();
    let mut signed = None;
    let mut next = 0;
    let mut names = 0usize;
    let mut budget = 8u64 << 30;
    while next < end {
        check(cancel)?;
        input.seek(SeekFrom::Start(next)).map_err(|_| "source_io")?;
        let Some((offset, LOCAL)) = marker(&mut input, next, false, cancel)? else {
            break;
        };
        if entries.len() >= 4096 {
            return Err("resource_limit");
        }
        entries.push(Candidate {
            offset,
            name: String::new(),
            status: Failed("truncated"),
            data: 0,
            packed: 0,
            size: 0,
            checksum: 0,
            method: 0,
        });
        let item = entries.last_mut().expect("just pushed");
        next = offset + 4;
        if end - offset < 30 {
            break;
        }
        let mut head = [0; 26];
        input.read_exact(&mut head).map_err(|_| "source_io")?;
        let flags = n16(&head, 2);
        item.method = n16(&head, 4);
        item.checksum = n32(&head, 10);
        item.packed = n32(&head, 14);
        item.size = n32(&head, 18);
        let name_len = usize::from(n16(&head, 22));
        let extra_len = usize::from(n16(&head, 24));
        item.data = offset + 30 + (name_len + extra_len) as u64;
        if item.data > end {
            continue;
        }
        if name_len == 0 || name_len > 4096 {
            item.status = Failed("invalid_header");
            continue;
        }
        let mut fields = vec![0; name_len + extra_len];
        input.read_exact(&mut fields).map_err(|_| "source_io")?;
        let (raw, extra) = fields.split_at(name_len);
        let name = unicode_path(raw, flags & 0x800 != 0, extra)
            .ok()
            .and_then(|value| value.or_else(|| std::str::from_utf8(raw).ok().map(str::to_owned)));
        let valid = name.is_some();
        item.name = name.unwrap_or_else(|| String::from_utf8_lossy(raw).into_owned());
        names += item.name.len();
        if names > 1 << 20 {
            return Err("resource_limit");
        }
        next = item.data;
        if item.packed == u32::MAX || item.size == u32::MAX {
            item.status = Unverified("zip64");
            continue;
        }
        let rejection = classify(item, flags, extra, valid);
        if flags & 8 != 0 {
            if signed.is_none() {
                signed = Some(descriptors(&mut input, item.data, end, cancel)?);
            }
            let Some(Some(descriptor)) = signed.as_ref().and_then(|index| index.get(&item.data))
            else {
                item.status = rejection.unwrap_or(Unverified("missing_descriptor"));
                continue;
            };
            let packed = n32(descriptor, 4);
            let size = n32(descriptor, 8);
            let crc = n32(descriptor, 0);
            next = item.data + u64::from(packed) + 16;
            if (item.packed != 0 && item.packed != packed)
                || (item.size != 0 && item.size != size)
                || (item.checksum != 0 && item.checksum != crc)
            {
                item.status = Failed("integrity_error");
                continue;
            }
            item.packed = packed;
            item.size = size;
            item.checksum = crc;
        } else {
            let after = item.data + u64::from(item.packed);
            if after > end {
                continue;
            }
            next = after;
        }
        if let Some(reason) = rejection {
            item.status = reason;
            continue;
        }
        let work = u64::from(item.size) + u64::from(item.packed);
        if work > budget || item.size > 1 << 31 {
            item.status = Unverified("resource_limit");
            continue;
        }
        budget -= work;
        item.status = match item.decode(*input.get_mut(), &mut io::sink(), cancel) {
            Ok(()) => Verified,
            Err("integrity_error") => Failed("integrity_error"),
            Err(error) => return Err(error),
        };
    }
    if entries.is_empty() {
        return Err("invalid_archive");
    }
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use xdzip_compression::crc32;

    fn local(name: &str, bytes: &[u8], descriptor: bool) -> Vec<u8> {
        let mut entry = vec![0u8; 30];
        entry[..4].copy_from_slice(&LOCAL.to_le_bytes());
        entry[4] = 20;
        entry[6] = if descriptor { 8 } else { 0 };
        entry[26..28].copy_from_slice(&(name.len() as u16).to_le_bytes());
        entry.extend_from_slice(name.as_bytes());
        entry.extend_from_slice(bytes);
        let n = bytes.len() as u32;
        let values = [crc32(bytes), n, n]
            .into_iter()
            .flat_map(u32::to_le_bytes)
            .collect::<Vec<_>>();
        if descriptor {
            entry.extend_from_slice(&DESCRIPTOR.to_le_bytes());
            entry.extend_from_slice(&values);
        } else {
            entry[14..26].copy_from_slice(&values);
        }
        entry
    }
    #[test]
    fn nested_signatures_and_split_markers_are_not_boundaries() {
        let mut bytes = vec![0u8; 65534];
        let mut nested = local("inner", b"opaque", true);
        nested.extend_from_slice(&CENTRAL.to_le_bytes());
        bytes.extend(local("nested.zip", &nested, true));
        bytes.extend(local("after", b"tail", true));
        let cancel = Cancellation::default();
        let mut source = Cursor::new(bytes.as_slice());
        let entries = scan(&mut source, &cancel).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].offset, 65534);
        assert_eq!(entries[1].name, "after");
        let mut data = vec![];
        entries[0].replay(&mut source, &mut data, &cancel).unwrap();
        assert_eq!(data, nested);
    }
    #[test]
    fn unsupported_and_damaged_records_do_not_authorize_writes() {
        let mut encrypted = local("secret", b"secret", false);
        encrypted[6] = 1;
        let mut unknown = local("unknown", b"data", false);
        unknown[8] = 99;
        let mut bad = local("bad", b"bad", false);
        bad[14] ^= 1;
        let mut missing = local("unknown-length", b"opaque", true);
        missing.truncate(missing.len() - 16);
        let mut truncated = local("last", b"abc", false);
        truncated.pop();
        let bytes = [
            encrypted,
            unknown,
            bad,
            missing,
            local("../outside", b"", false),
            local("ok", b"", false),
            truncated,
        ]
        .concat();
        let cancel = Cancellation::default();
        let mut source = Cursor::new(bytes.as_slice());
        let entries = scan(&mut source, &cancel).unwrap();
        use Status::*;
        assert_eq!(
            entries.iter().map(|e| e.status).collect::<Vec<_>>(),
            [
                Unverified("encrypted"),
                Unverified("unsupported_feature"),
                Failed("integrity_error"),
                Unverified("missing_descriptor"),
                Unverified("unsafe_name"),
                Verified,
                Failed("truncated")
            ]
        );
        for entry in entries.iter().filter(|e| e.status != Verified) {
            let mut bytes = vec![];
            assert!(entry.replay(&mut source, &mut bytes, &cancel).is_err());
            assert!(bytes.is_empty());
        }
    }
    #[test]
    fn cancelled_or_changed_bytes_fail_replay() {
        let cancel = Cancellation::default();
        let mut data = local("a", b"bytes", false);
        let entries = scan(&mut Cursor::new(data.as_slice()), &cancel).unwrap();
        *data.last_mut().unwrap() ^= 1;
        let mut source = Cursor::new(data.as_slice());
        assert_eq!(
            entries[0].replay(&mut source, &mut io::sink(), &cancel),
            Err("integrity_error")
        );
        cancel.cancel();
        assert_eq!(
            entries[0].replay(&mut source, &mut io::sink(), &cancel),
            Err("cancelled")
        );
        assert!(matches!(scan(&mut source, &cancel), Err("cancelled")));
    }
}
