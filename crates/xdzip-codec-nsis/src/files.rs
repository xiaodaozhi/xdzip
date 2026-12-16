//! Static file declarations in the NSIS 3 Unicode data block.
use super::{FIRSTHEADER_SIZE, FirstHeader, decode_error, read_exact};
use std::{
    collections::BTreeMap,
    io::{Read, SeekFrom},
    ops::Range,
};
use xdzip_codec_api::names::{self, NameEncoding};
use xdzip_codec_api::payload::{DecodeError, DecodedSink, PayloadReader};
use xdzip_codec_api::{
    Cancellation, Entry, EntryDetails, Format, ReadSource, ScanError, ScanLimits,
};
use xdzip_compression::{Bzip2Reader, Crc32, DeflateReader, LzmaReader};
use xdzip_domain::{identity::EntryId, path::archive_components};

const MAX_DATA: usize = 128 * 1024 * 1024;
const DECODER_MEMORY: u64 = 96 * 1024 * 1024;
const COMPRESSED: u32 = 1 << 31;
const ENTRY_SIZE: usize = 28;
const SET_OUT_PATH: u32 = 11;
const FILE: u32 = 20;

pub(super) struct Files {
    pub(super) rows: Vec<Entry>,
    contents: Vec<Range<usize>>,
    decoded: Vec<u8>,
    stored: Vec<u8>,
}

impl PayloadReader for Files {
    fn decode(
        &mut self,
        entry: &Entry,
        sink: &mut dyn DecodedSink,
        control: &Cancellation,
    ) -> Result<(), DecodeError> {
        let index = self
            .rows
            .binary_search_by_key(&entry.id.get(), |row| row.id.get())
            .map_err(|_| DecodeError::Integrity)?;
        if &self.rows[index] != entry {
            return Err(DecodeError::Integrity);
        }
        let buffer = if entry.method == Codec::Store as u16 {
            &self.stored
        } else {
            &self.decoded
        };
        for chunk in buffer[self.contents[index].clone()].chunks(64 * 1024) {
            control.check().map_err(decode_error)?;
            sink.write_chunk(chunk)?;
        }
        control.check().map_err(decode_error)
    }
}

pub(super) fn read(
    source: &mut dyn ReadSource,
    control: &Cancellation,
    limits: ScanLimits,
    header: FirstHeader,
) -> Result<Option<Files>, ScanError> {
    match read_index(source, control, limits, header) {
        Err(ScanError::Unsupported) => Ok(None),
        result => result,
    }
}

fn read_index(
    source: &mut dyn ReadSource,
    control: &Cancellation,
    limits: ScanLimits,
    header: FirstHeader,
) -> Result<Option<Files>, ScanError> {
    // Uninstallers have additional executable reconstruction records.
    if header.flags & 1 != 0 {
        return Ok(None);
    }
    let end = header.offset + u64::from(header.following_length);
    let body = header.offset + FIRSTHEADER_SIZE as u64;
    let footer = if header.flags & 4 == 0 { 4 } else { 0 };
    if end < body + footer + 4 {
        return Ok(None);
    }
    let length = usize::try_from(end - 512).map_err(|_| ScanError::Limit)?;
    if length > MAX_DATA || length as u64 > limits.read_bytes {
        return Ok(None);
    }
    let mut data = Vec::new();
    data.try_reserve_exact(length)
        .map_err(|_| ScanError::Limit)?;
    data.resize(length, 0);
    source
        .seek(SeekFrom::Start(512))
        .map_err(|e| ScanError::from_source_error(&e))?;
    for chunk in data.chunks_mut(64 * 1024) {
        read_exact(source, chunk, control)?;
    }
    let body =
        &data[usize::try_from(body - 512).map_err(|_| ScanError::Limit)?..length - footer as usize];
    if body.first_chunk::<4>() == Some(&[0; 4]) {
        return Ok(None);
    }
    if footer != 0 {
        let crc_at = length - 4;
        let mut crc = Crc32::new();
        for chunk in data[..crc_at].chunks(64 * 1024) {
            control.check()?;
            crc.update(chunk);
        }
        if crc.checksum() != word(&data, crc_at)? {
            return Err(ScanError::Invalid);
        }
    }
    let expected = header.header_length as usize;
    let header_len = word(body, 0)?;
    let (header, mut payload) = if !Codec::is_lzma(body)
        && header_len & COMPRESSED != 0
        && (header_len & !COMPRESSED) as usize <= body.len() - 4
    {
        match split_header(body, expected, control) {
            Err(ScanError::Invalid) => solid_header(body, expected, control)?,
            result => result?,
        }
    } else if header_len as usize == expected && expected <= body.len() - 4 {
        (
            body[4..4 + expected].to_vec(),
            Payload::Split(&body[4 + expected..]),
        )
    } else {
        solid_header(body, expected, control)?
    };
    if header.len() != expected {
        return Err(ScanError::Invalid);
    }
    let (rows, mut contents, decoded) = collect(&header, &mut payload, control, limits)?;
    if rows.is_empty() {
        return Ok(None);
    }
    // Stored ranges are relative to the tail after the split header. Keep the
    // verified input allocation only when it backs a member.
    let mut stored = Vec::new();
    if let Payload::Split(tail) = payload {
        let base = length - footer as usize - tail.len();
        let mut used = false;
        for (row, range) in rows.iter().zip(&mut contents) {
            if row.method == Codec::Store as u16 {
                *range = base + range.start..base + range.end;
                used = true;
            }
        }
        if used {
            stored = data;
        }
    }
    Ok(Some(Files {
        rows,
        contents,
        decoded,
        stored,
    }))
}

enum Payload<'a> {
    Split(&'a [u8]),
    Solid(Vec<u8>, usize, Codec),
}

fn split_header<'a>(
    body: &'a [u8],
    expected: usize,
    control: &Cancellation,
) -> Result<(Vec<u8>, Payload<'a>), ScanError> {
    let block = item(body, 0, true)?;
    let method = Codec::of(block.bytes)?;
    let mut decoded = Vec::new();
    method.decode(block.bytes, &mut decoded, expected, control)?;
    if decoded.len() != expected {
        return Err(ScanError::Invalid);
    }
    Ok((decoded, Payload::Split(&body[block.end..])))
}

fn solid_header<'a>(
    body: &'a [u8],
    expected: usize,
    control: &Cancellation,
) -> Result<(Vec<u8>, Payload<'a>), ScanError> {
    let method = Codec::of(body)?;
    let mut plain = Vec::new();
    method.decode(body, &mut plain, MAX_DATA, control)?;
    if word(&plain, 0)? as usize != expected || plain.len() < 4 + expected {
        return Err(ScanError::Invalid);
    }
    let header = plain[4..4 + expected].to_vec();
    Ok((header, Payload::Solid(plain, 4 + expected, method)))
}

struct Item<'a> {
    bytes: &'a [u8],
    compressed: bool,
    end: usize,
}

fn item(bytes: &[u8], offset: usize, split: bool) -> Result<Item<'_>, ScanError> {
    let size = word(bytes, offset)?;
    let compressed = split && size & COMPRESSED != 0;
    let length = if compressed { size & !COMPRESSED } else { size } as usize;
    let start = offset.checked_add(4).ok_or(ScanError::Invalid)?;
    let end = start.checked_add(length).ok_or(ScanError::Invalid)?;
    let bytes = bytes.get(start..end).ok_or(ScanError::Invalid)?;
    Ok(Item {
        bytes,
        compressed,
        end,
    })
}

#[derive(Clone, Copy)]
enum Codec {
    Store = 0,
    Deflate = 8,
    Bzip2 = 12,
    Lzma = 14,
}

impl Codec {
    fn is_lzma(bytes: &[u8]) -> bool {
        matches!(bytes, [0x5d, _, _, _, _, 0, ..])
            && word(bytes, 1)
                .is_ok_and(|dictionary| dictionary >= 4096 && dictionary.is_power_of_two())
    }

    fn of(bytes: &[u8]) -> Result<Self, ScanError> {
        if Self::is_lzma(bytes) {
            return Ok(Self::Lzma);
        }
        match bytes {
            [0 | 1, rest @ ..] if Self::is_lzma(rest) => Err(ScanError::Unsupported),
            [0x31 | 0x17, ..] => Ok(Self::Bzip2),
            [_, ..] => Ok(Self::Deflate),
            [] => Err(ScanError::Invalid),
        }
    }

    fn decode(
        self,
        bytes: &[u8],
        out: &mut Vec<u8>,
        limit: usize,
        control: &Cancellation,
    ) -> Result<(), ScanError> {
        let span = bytes.len() as u64;
        let reader: Box<dyn Read> = match self {
            Self::Deflate => {
                let start = out.len();
                let standard = DeflateReader::new(bytes, span);
                match Self::drain(standard, out, limit, control) {
                    Err(ScanError::Invalid) => out.truncate(start),
                    result => return result,
                }
                Box::new(DeflateReader::new_nsis(bytes, span))
            }
            Self::Bzip2 => {
                Box::new(Bzip2Reader::new_nsis(bytes, span, DECODER_MEMORY).map_err(codec_error)?)
            }
            Self::Lzma => {
                let (props, data) = bytes.split_first_chunk::<5>().ok_or(ScanError::Invalid)?;
                Box::new(
                    LzmaReader::new(data, data.len() as u64, None, props, DECODER_MEMORY)
                        .map_err(codec_error)?,
                )
            }
            Self::Store => Box::new(bytes),
        };
        Self::drain(reader, out, limit, control)
    }

    fn drain(
        mut reader: impl Read,
        out: &mut Vec<u8>,
        limit: usize,
        control: &Cancellation,
    ) -> Result<(), ScanError> {
        let mut buffer = [0; 16 * 1024];
        loop {
            control.check()?;
            let size = reader.read(&mut buffer).map_err(codec_error)?;
            if size == 0 {
                return Ok(());
            }
            if size > limit.saturating_sub(out.len()) {
                return Err(ScanError::Limit);
            }
            out.try_reserve(size).map_err(|_| ScanError::Limit)?;
            out.extend_from_slice(&buffer[..size]);
        }
    }
}

struct Frame {
    content: Range<usize>,
    wire_end: usize,
    packed: usize,
    codec: Codec,
}

fn frame(
    payload: &Payload<'_>,
    decoded: &mut Vec<u8>,
    decoded_limit: &mut usize,
    prior: &BTreeMap<usize, Frame>,
    offset: usize,
    control: &Cancellation,
) -> Result<Frame, ScanError> {
    let (block, base, solid) = match payload {
        Payload::Split(data) => (item(data, offset, true)?, 0, None),
        Payload::Solid(data, base, codec) => {
            let at = base.checked_add(offset).ok_or(ScanError::Invalid)?;
            (item(data, at, false)?, *base, Some(*codec))
        }
    };
    let wire_end = block.end - base;
    if prior
        .range(..offset)
        .next_back()
        .is_some_and(|(_, prior)| prior.wire_end > offset)
        || prior
            .range(offset..)
            .next()
            .is_some_and(|(&next, _)| next < wire_end)
    {
        return Err(ScanError::Invalid);
    }
    match solid {
        Some(codec) => Ok(Frame {
            content: base + offset + 4..block.end,
            wire_end,
            packed: 0,
            codec,
        }),
        None if !block.compressed => {
            // Each distinct stored frame still consumes the shared output budget.
            *decoded_limit = decoded_limit
                .checked_sub(block.bytes.len())
                .filter(|&limit| limit >= decoded.len())
                .ok_or(ScanError::Limit)?;
            Ok(Frame {
                content: offset + 4..block.end,
                wire_end,
                packed: block.bytes.len(),
                codec: Codec::Store,
            })
        }
        None => {
            let codec = Codec::of(block.bytes)?;
            let start = decoded.len();
            codec.decode(block.bytes, decoded, *decoded_limit, control)?;
            Ok(Frame {
                content: start..decoded.len(),
                wire_end,
                packed: block.bytes.len(),
                codec,
            })
        }
    }
}

type Listing = (Vec<Entry>, Vec<Range<usize>>, Vec<u8>);

fn collect(
    header: &[u8],
    payload: &mut Payload<'_>,
    control: &Cancellation,
    limits: ScanLimits,
) -> Result<Listing, ScanError> {
    let commands = word(header, 20)? as usize;
    let count = word(header, 24)? as usize;
    let strings = word(header, 28)? as usize;
    let languages = word(header, 36)? as usize;
    if count > limits.entries {
        return Err(ScanError::Limit);
    }
    let entries_size = count.checked_mul(ENTRY_SIZE).ok_or(ScanError::Limit)?;
    if commands < 68 || commands.checked_add(entries_size) != Some(strings) {
        return Err(ScanError::Unsupported);
    }
    let instructions = header.get(commands..strings).ok_or(ScanError::Invalid)?;
    let names = header.get(strings..languages).ok_or(ScanError::Invalid)?;
    if !names.starts_with(&[0, 0]) || !names.len().is_multiple_of(2) {
        return Err(ScanError::Unsupported);
    }
    let shared = matches!(payload, Payload::Solid(..));
    let mut output_prefix = Some(String::new());
    let mut rows = Vec::new();
    let mut contents = Vec::new();
    let mut decoded = Vec::new();
    let mut decoded_limit = MAX_DATA;
    let mut frames = BTreeMap::<usize, Frame>::new();
    let mut name_bytes = limits.total_name_bytes;
    let mut display_bytes = limits.display_name_bytes;
    for command in instructions.as_chunks::<ENTRY_SIZE>().0 {
        control.check()?;
        match word(command, 0)? {
            SET_OUT_PATH if word(command, 8)? == 1 => {
                output_prefix = match name_at(names, word(command, 4)?)? {
                    Some(name) => rooted(&name)?,
                    None => None,
                };
            }
            FILE => {
                let id =
                    EntryId::try_from((rows.len() + 1) as u64).map_err(|_| ScanError::Limit)?;
                let name = name_at(names, word(command, 8)?)?;
                let name = match name {
                    Some(name) => member_name(&name, output_prefix.as_deref(), id)?,
                    None => format!("NSIS/entries/{}.bin", id.get()),
                };
                if name.len() > limits.name_bytes
                    || archive_components(name.as_bytes(), false).is_none()
                {
                    return Err(ScanError::Invalid);
                }
                let display_name = names::display(&name);
                name_bytes = name_bytes.checked_sub(name.len()).ok_or(ScanError::Limit)?;
                display_bytes = display_bytes
                    .checked_sub(display_name.len())
                    .ok_or(ScanError::Limit)?;
                let offset = word(command, 12)? as usize;
                if !frames.contains_key(&offset) {
                    let file = frame(
                        payload,
                        &mut decoded,
                        &mut decoded_limit,
                        &frames,
                        offset,
                        control,
                    )?;
                    frames.insert(offset, file);
                }
                let file = &frames[&offset];
                contents.push(file.content.clone());
                rows.push(Entry {
                    format: Format::Nsis,
                    id,
                    raw_name: name.into_bytes(),
                    decoded_name: None,
                    name_encoding: NameEncoding::Utf8,
                    display_name,
                    directory: false,
                    link: false,
                    unix_mode: 0,
                    size: file.content.len() as u64,
                    size_known: true,
                    packed_size: file.packed as u64,
                    method: file.codec as u16,
                    modified_dos: 0,
                    encrypted: false,
                    password_supported: false,
                    warning: false,
                    details: EntryDetails {
                        shared_packed_data: shared,
                        ..Default::default()
                    },
                });
            }
            // A transfer of control makes the current output path uncertain.
            1..=5 => output_prefix = None,
            _ => {}
        }
    }
    if let Payload::Solid(data, ..) = payload {
        decoded = std::mem::take(data);
    }
    Ok((rows, contents, decoded))
}

fn name_at(strings: &[u8], index: u32) -> Result<Option<Vec<u16>>, ScanError> {
    if index > i32::MAX as u32 {
        return Ok(None);
    }
    let start = (index as usize).checked_mul(2).ok_or(ScanError::Invalid)?;
    let tail = strings.get(start..).ok_or(ScanError::Invalid)?;
    let mut name = Vec::new();
    for word in tail.as_chunks::<2>().0.iter().take(4096) {
        let character = u16::from_le_bytes(*word);
        if character == 0 {
            return Ok(Some(name));
        }
        name.push(character);
    }
    Err(ScanError::Invalid)
}

fn literal(units: &[u16]) -> Option<String> {
    if units
        .iter()
        .any(|&unit| matches!(unit, 0..=4 | 0xe000..=0xe003))
    {
        return None;
    }
    String::from_utf16(units)
        .ok()
        .map(|value| value.replace('\\', "/"))
}

fn rooted(units: &[u16]) -> Result<Option<String>, ScanError> {
    const SEPARATOR: u16 = b'\\' as u16;
    // Only fixed directory identifiers have a static archive representation.
    // NSIS 3 packs two 7-bit chunks, older Unicode strings use a tagged word.
    let (variable, tail) = match units {
        [3, code, tail @ ..] if code & 0x8080 == 0x8080 => {
            ((code & 0x7f) | ((code & 0x7f00) >> 1), tail)
        }
        [0xe001, code, tail @ ..] if code & 0x8000 != 0 => (code & 0x7fff, tail),
        _ => return Ok(None),
    };
    let root = match variable {
        21 => "",
        23 => "$EXEDIR",
        25 => "$TEMP",
        26 => "$PLUGINSDIR",
        _ => return Ok(None),
    };
    match tail {
        [] | [SEPARATOR] => Ok(Some(root.to_owned())),
        [SEPARATOR, rest @ ..] => {
            let Some(path) = literal(rest) else {
                return Ok(None);
            };
            if archive_components(path.as_bytes(), false).is_none() {
                return Err(ScanError::Invalid);
            }
            Ok(Some(if root.is_empty() {
                path
            } else {
                format!("{root}/{path}")
            }))
        }
        _ => Ok(None),
    }
}

fn member_name(units: &[u16], directory: Option<&str>, id: EntryId) -> Result<String, ScanError> {
    if let Some(path) = rooted(units)? {
        return Ok(path);
    }
    let Some(name) = literal(units) else {
        return Ok(format!("NSIS/entries/{}.bin", id.get()));
    };
    if archive_components(name.as_bytes(), false).is_none() {
        return Err(ScanError::Invalid);
    }
    Ok(match directory {
        Some("") => name,
        Some(directory) => format!("{directory}/{name}"),
        None => format!("NSIS/entries/{}/{name}", id.get()),
    })
}

fn word(bytes: &[u8], offset: usize) -> Result<u32, ScanError> {
    let data = bytes
        .get(offset..)
        .and_then(|slice| slice.first_chunk::<4>())
        .ok_or(ScanError::Invalid)?;
    Ok(u32::from_le_bytes(*data))
}

fn codec_error(error: std::io::Error) -> ScanError {
    match error.kind() {
        std::io::ErrorKind::OutOfMemory => ScanError::Limit,
        std::io::ErrorKind::Unsupported => ScanError::Unsupported,
        _ => ScanError::Invalid,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_and_solid_frames_preserve_each_file_instruction() {
        struct Sink(Vec<u8>);
        impl DecodedSink for Sink {
            fn write_chunk(&mut self, bytes: &[u8]) -> Result<(), DecodeError> {
                self.0.extend_from_slice(bytes);
                Ok(())
            }
        }
        fn put(bytes: &mut [u8], at: usize, value: u32) {
            bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        fn compressed(plain: &[u8]) -> Vec<u8> {
            let mut block = vec![1];
            block.extend(u16::try_from(plain.len()).unwrap().to_le_bytes());
            block.extend(plain);
            block
        }
        let mut header = vec![0; 68 + 4 * ENTRY_SIZE];
        let strings = header.len() as u32;
        for unit in [0u16, 3, 0x8099, 0, 97, 0, 98, 0] {
            header.extend(unit.to_le_bytes());
        }
        let size = header.len() as u32;
        for (at, value) in [(20, 68), (24, 4), (28, strings), (36, size)] {
            put(&mut header, at, value);
        }
        put(&mut header, 68, SET_OUT_PATH);
        put(&mut header, 72, 1);
        put(&mut header, 76, 1);
        for (i, name, offset) in [(1, 4, 0), (2, 4, 0), (3, 6, 7)] {
            let at = 68 + i * ENTRY_SIZE;
            put(&mut header, at, FILE);
            put(&mut header, at + 8, name);
            put(&mut header, at + 12, offset);
        }
        let control = Cancellation::default();
        for solid in [false, true] {
            let mut body = if solid {
                [size.to_le_bytes().as_slice(), &header].concat()
            } else {
                let block = compressed(&header);
                let len = COMPRESSED | block.len() as u32;
                [len.to_le_bytes().as_slice(), &block].concat()
            };
            body.extend(b"\x03\0\0\0abc");
            if solid {
                body.extend(b"\x02\0\0\0de");
                body = compressed(&body);
            } else {
                body.extend((COMPRESSED | 5).to_le_bytes());
                body.extend(compressed(b"de"));
            }
            let first = FirstHeader {
                flags: 4,
                offset: 512,
                header_length: size,
                following_length: FIRSTHEADER_SIZE as u32 + body.len() as u32,
            };
            let mut bytes = vec![0; 512 + FIRSTHEADER_SIZE];
            bytes.extend(body);
            let mut input = std::io::Cursor::new(bytes);
            let mut files = read(&mut input, &control, ScanLimits::default(), first)
                .unwrap()
                .unwrap();
            assert_eq!(files.rows.len(), 3);
            if !solid {
                assert_eq!(files.decoded, b"de");
                assert_eq!(files.contents[0], files.contents[1]);
            }
            for (i, row) in files.rows.clone().iter().enumerate() {
                assert_eq!(row.id.get(), i as u64 + 1);
                assert_eq!(row.display_name, if i < 2 { "$TEMP/a" } else { "$TEMP/b" });
                let mut sink = Sink(Vec::new());
                files.decode(row, &mut sink, &control).unwrap();
                assert_eq!(sink.0, if i < 2 { &b"abc"[..] } else { b"de" });
                let mut changed = row.clone();
                changed.size += 1;
                assert_eq!(
                    files.decode(&changed, &mut sink, &control),
                    Err(DecodeError::Integrity)
                );
            }
            let limits = ScanLimits {
                read_bytes: u64::from(first.following_length) - 1,
                ..Default::default()
            };
            assert!(read(&mut input, &control, limits, first).unwrap().is_none());
        }
    }

    #[test]
    fn stored_and_compressed_frames_share_the_output_limit() {
        let blocks = Payload::Split(b"\x03\0\0\0abc\x05\0\0\x80\x01\x02\0de");
        for offsets in [[0, 7], [7, 0]] {
            let mut limit = 4;
            let mut bytes = Vec::new();
            let frames = BTreeMap::new();
            let control = Cancellation::default();
            frame(
                &blocks, &mut bytes, &mut limit, &frames, offsets[0], &control,
            )
            .unwrap();
            assert!(matches!(
                frame(
                    &blocks, &mut bytes, &mut limit, &frames, offsets[1], &control
                ),
                Err(ScanError::Limit)
            ));
        }
    }

    #[test]
    fn deflate_handles_both_stored_layouts_and_preserves_prior_output() {
        let control = Cancellation::default();
        for stream in [&[1, 3, 0, 0xfc, 0xff, 1, 2, 3][..], &[1, 3, 0, 1, 2, 3]] {
            let mut out = vec![42];
            Codec::Deflate
                .decode(stream, &mut out, 4, &control)
                .unwrap();
            assert_eq!(out, [42, 1, 2, 3]);
            assert_eq!(
                Codec::Deflate.decode(stream, &mut Vec::new(), 2, &control),
                Err(ScanError::Limit)
            );
            let mut extra = stream.to_vec();
            extra.push(0);
            assert_eq!(
                Codec::Deflate.decode(&extra, &mut Vec::new(), 10, &control),
                Err(ScanError::Invalid)
            );
        }
        let mut stream = vec![0, 0, 0x40, 0xff, 0xbf];
        // The first two bytes mimic NLEN. Standard decoding emits a full buffer
        // before the following block reveals the different framing.
        stream.resize(3 + 16384, 7);
        stream.extend([1, 3, 0, 1, 0, 8]);
        let mut out = vec![42];
        Codec::Deflate
            .decode(&stream, &mut out, 16388, &control)
            .unwrap();
        assert_eq!(out.len(), 16388);
        assert_eq!(&out[..4], &[42, 0xff, 0xbf, 7]);
        assert_eq!(out.last(), Some(&8));
        control.cancel();
        assert_eq!(
            Codec::Deflate.decode(&stream, &mut Vec::new(), MAX_DATA, &control),
            Err(ScanError::Cancelled)
        );
    }

    #[test]
    fn static_roots_are_archive_names_only() {
        let id = EntryId::try_from(1u64).unwrap();
        for (index, path) in [
            (21, "a"),
            (23, "$EXEDIR/a"),
            (25, "$TEMP/a"),
            (26, "$PLUGINSDIR/a"),
        ] {
            for prefix in [[3, 0x8080 | index], [0xe001, 0x8000 | index]] {
                let mut name = prefix.to_vec();
                name.extend("\\a".encode_utf16());
                assert_eq!(member_name(&name, Some("unused"), id).unwrap(), path);
            }
        }
        assert_eq!(
            member_name(&[3, 0x8096], None, id).unwrap(),
            "NSIS/entries/1.bin"
        );
        assert_eq!(
            member_name(&[0xe001, 0x8016], None, id).unwrap(),
            "NSIS/entries/1.bin"
        );
        let mut unsafe_name = vec![3, 0x8099];
        unsafe_name.extend("\\..\\x".encode_utf16());
        assert_eq!(member_name(&unsafe_name, None, id), Err(ScanError::Invalid));
    }
}
