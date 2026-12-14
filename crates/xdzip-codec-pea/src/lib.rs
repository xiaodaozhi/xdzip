//! Bounded read-only PEA 1.x parsing.
//!
//! The admitted profiles support PCOMPRESS0–3, single-cipher and cascaded
//! authenticated streams, and optional integrity tags at all three levels.
//! The public PEA specification is the wire-format authority.

mod check;
mod pcompress;

use std::{
    io::{ErrorKind, SeekFrom},
    ops::Range,
};

use xdzip_codec_api::encode::{
    CreationCodec, EncodeError, EncodeInput, EncodeOutput, EncodeProgress, EncodeSettings,
    RewriteCodec, RewriteInput, RewriteOutput,
};
use xdzip_codec_api::names::{self, NameEncoding};
use xdzip_codec_api::payload::{DecodeError, DecodedSink, PayloadCodec, PayloadReader};
use xdzip_codec_api::{
    Cancellation, Entry, Format, MetadataCodec, ReadSource, ScanError, ScanLimits,
};
use xdzip_crypto::pea::{self, Cascade, OpenError, StreamControl};
use xdzip_domain::{identity::EntryId, path::archive_components};

const MAGIC: u8 = 0xea;
const VERSION: u8 = 1;
const MAX_REVISION: u8 = 6;
const HEADER_SIZE: usize = 10;
const STREAM_HEADER_SIZE: usize = 10;
const POD: [u8; 4] = *b"POD\0";
const EOA: [u8; 4] = *b"EOA\0";
const NOALGO: u8 = 0;
const PCOMPRESS0: u8 = 0;
const MAX_INPUT: u64 = 512 * 1024 * 1024;
const MAX_PAYLOAD: u64 = 512 * 1024 * 1024;

/// Read-only PEA codec for single volumes and adjacent numbered sets.
pub struct PeaCodec;

struct Record {
    entry: Entry,
    data: Option<ObjectData>,
    check: Option<ObjectCheck>,
}

struct ObjectCheck {
    profile: check::Profile,
    header: Range<usize>,
    tag: Range<usize>,
}

enum ObjectData {
    Stored(Range<usize>),
    Compressed(Vec<pcompress::Block>),
}

struct Parsed {
    rows: Vec<Entry>,
    records: Vec<Record>,
}

impl PeaCodec {
    /// Maximum number of physical volumes admitted per numbered set.
    pub const MAX_VOLUMES: usize = 1000;
    /// Key-file bytes used by the PEA key derivation.
    pub const MAX_KEYFILE: usize = pea::MAX_KEYFILE;

    /// Confirm the PEA header. The POD marker may cross a physical volume boundary.
    pub fn candidate(
        source: &mut dyn ReadSource,
        control: &Cancellation,
    ) -> Result<bool, ScanError> {
        control.check()?;
        let split = source.volume_lengths().is_some_and(|parts| parts.len() > 1);
        source.seek(SeekFrom::Start(0)).map_err(|_| ScanError::Io)?;
        let mut header = [0u8; HEADER_SIZE + STREAM_HEADER_SIZE];
        let count = if split { HEADER_SIZE } else { header.len() };
        let result = match source.read_exact(&mut header[..count]) {
            Ok(()) => Ok(header[0] == MAGIC
                && header[1] == VERSION
                && header[2] <= MAX_REVISION
                && header[4] == NOALGO
                && header[7] == 1
                && (split || header[12..16] == POD[..])),
            Err(error) if error.kind() == ErrorKind::UnexpectedEof => Ok(false),
            Err(error) => Err(ScanError::from_source_error(&error)),
        };
        source.seek(SeekFrom::Start(0)).map_err(|_| ScanError::Io)?;
        control.check()?;
        result
    }

    /// Authenticate with the password and optional binary key-file prefix before listing.
    pub fn scan_with_credential(
        &self,
        source: &mut dyn ReadSource,
        control: &Cancellation,
        limits: ScanLimits,
        credential: Option<(&str, &[u8])>,
    ) -> Result<Vec<Entry>, ScanError> {
        let mut bytes = read_source(source, control, MAX_INPUT)?;
        parse(
            &mut bytes,
            control,
            limits,
            credential,
            source.filename_encoding(),
        )
        .map(|parsed| parsed.rows)
    }

    /// Reauthenticate the archive and verify that its physical entries match the snapshot.
    pub fn open_payload_with_credential<'a>(
        &self,
        source: &'a mut dyn ReadSource,
        snapshot: &[Entry],
        control: &'a Cancellation,
        credential: Option<(&str, &[u8])>,
    ) -> Result<Box<dyn PayloadReader + 'a>, DecodeError> {
        let mut bytes = read_source(source, control, MAX_INPUT).map_err(decode_error)?;
        let parsed = parse(
            &mut bytes,
            control,
            ScanLimits::default(),
            credential,
            source.filename_encoding(),
        )
        .map_err(decode_error)?;
        if parsed.rows != snapshot {
            return Err(DecodeError::Integrity);
        }
        Ok(Box::new(Payload {
            bytes,
            records: parsed.records,
            failure: None,
        }))
    }
}

impl MetadataCodec for PeaCodec {
    fn scan(
        &self,
        source: &mut dyn ReadSource,
        control: &Cancellation,
        limits: ScanLimits,
    ) -> Result<Vec<Entry>, ScanError> {
        self.scan_with_credential(source, control, limits, None)
    }

    fn scan_with_password(
        &self,
        source: &mut dyn ReadSource,
        control: &Cancellation,
        limits: ScanLimits,
        password: Option<&str>,
    ) -> Result<Vec<Entry>, ScanError> {
        self.scan_with_credential(
            source,
            control,
            limits,
            password.map(|text| (text, &[][..])),
        )
    }
}

impl PayloadCodec for PeaCodec {
    fn open_payload<'a>(
        &self,
        source: &'a mut dyn ReadSource,
        snapshot: &[Entry],
        control: &'a Cancellation,
    ) -> Result<Box<dyn PayloadReader + 'a>, DecodeError> {
        self.open_payload_with_credential(source, snapshot, control, None)
    }

    fn open_payload_with_password<'a>(
        &self,
        source: &'a mut dyn ReadSource,
        snapshot: &[Entry],
        control: &'a Cancellation,
        password: Option<&str>,
    ) -> Result<Box<dyn PayloadReader + 'a>, DecodeError> {
        self.open_payload_with_credential(
            source,
            snapshot,
            control,
            password.map(|text| (text, &[][..])),
        )
    }
}

impl CreationCodec for PeaCodec {
    fn encode(
        &self,
        _input: &dyn EncodeInput,
        _output: &mut dyn EncodeOutput,
        _settings: EncodeSettings<'_>,
        _cancel: &Cancellation,
        _progress: &mut dyn FnMut(EncodeProgress<'_>),
    ) -> Result<(), EncodeError> {
        Err(EncodeError::Unsupported)
    }
}

impl RewriteCodec for PeaCodec {
    fn rewrite(
        &self,
        _original: &mut dyn ReadSource,
        _input: RewriteInput<'_>,
        _output: &mut dyn RewriteOutput,
        _cancel: &Cancellation,
        _progress: &mut dyn FnMut(EncodeProgress<'_>),
    ) -> Result<(), EncodeError> {
        Err(EncodeError::Unsupported)
    }
}

struct Payload {
    bytes: Vec<u8>,
    records: Vec<Record>,
    failure: Option<DecodeError>,
}

struct CheckedSink<'a> {
    sink: &'a mut dyn DecodedSink,
    check: Option<check::State>,
}

impl CheckedSink<'_> {
    fn include(&mut self, bytes: &[u8]) {
        if let Some(check) = &mut self.check {
            check.update(bytes);
        }
    }
}

impl DecodedSink for CheckedSink<'_> {
    fn write_chunk(&mut self, bytes: &[u8]) -> Result<(), DecodeError> {
        self.sink.write_chunk(bytes)?;
        self.include(bytes);
        Ok(())
    }

    fn charge_auxiliary(&mut self, bytes: u64) -> Result<(), DecodeError> {
        self.sink.charge_auxiliary(bytes)
    }
}

impl PayloadReader for Payload {
    fn decode(
        &mut self,
        entry: &Entry,
        sink: &mut dyn DecodedSink,
        control: &Cancellation,
    ) -> Result<(), DecodeError> {
        if let Some(error) = self.failure {
            return Err(error);
        }
        let result = (|| {
            control.check().map_err(decode_error)?;
            let index = entry
                .id
                .get()
                .checked_sub(1)
                .and_then(|value| usize::try_from(value).ok())
                .ok_or(DecodeError::Integrity)?;
            let record = self.records.get(index).ok_or(DecodeError::Integrity)?;
            if &record.entry != entry {
                return Err(DecodeError::Integrity);
            }
            if !entry.payload_supported() {
                return Err(DecodeError::Unsupported);
            }
            if entry.directory {
                return Ok(());
            }
            let mut output = CheckedSink {
                sink,
                check: record.check.as_ref().map(|tag| {
                    let mut state = tag.profile.start();
                    state.update(&self.bytes[tag.header.clone()]);
                    state
                }),
            };
            match record.data.as_ref().ok_or(DecodeError::Integrity)? {
                ObjectData::Stored(range) => {
                    let data = self
                        .bytes
                        .get(range.clone())
                        .ok_or(DecodeError::Integrity)?;
                    pcompress::deliver(data, &mut output, control)?;
                }
                ObjectData::Compressed(blocks) => {
                    for block in blocks {
                        output.include(block.size_field(&self.bytes));
                        block.decode(&self.bytes, &mut output, control)?;
                    }
                    if let Some(tag) = &record.check
                        && !blocks.is_empty()
                    {
                        // The last decoded size follows the final compressed block.
                        output.include(&self.bytes[tag.tag.start - 4..tag.tag.start]);
                    }
                }
            }
            if let Some((state, tag)) = output.check.zip(record.check.as_ref())
                && !state.matches(&self.bytes[tag.tag.clone()])
            {
                return Err(DecodeError::Integrity);
            }
            Ok(())
        })();
        if let Err(error) = result {
            self.failure = Some(error);
        }
        result
    }
}

fn decode_error(error: ScanError) -> DecodeError {
    match error {
        ScanError::Io | ScanError::SourceChanged => DecodeError::SourceIo,
        ScanError::Limit => DecodeError::Limit,
        ScanError::Cancelled => DecodeError::Cancelled,
        ScanError::Unsupported => DecodeError::Unsupported,
        ScanError::PasswordRequired => DecodeError::PasswordRequired,
        ScanError::WrongPassword => DecodeError::WrongPassword,
        _ => DecodeError::Integrity,
    }
}

fn read_source(
    source: &mut dyn ReadSource,
    control: &Cancellation,
    limit: u64,
) -> Result<Vec<u8>, ScanError> {
    if let Some(lengths) = source.volume_lengths() {
        if lengths.is_empty() {
            return Err(ScanError::Invalid);
        }
        if lengths.len() > PeaCodec::MAX_VOLUMES {
            return Err(ScanError::Limit);
        }
    }
    let length = source.seek(SeekFrom::End(0)).map_err(|_| ScanError::Io)?;
    if length < (HEADER_SIZE + STREAM_HEADER_SIZE + 6) as u64 {
        return Err(ScanError::Invalid);
    }
    if length > limit {
        return Err(ScanError::Limit);
    }
    source.seek(SeekFrom::Start(0)).map_err(|_| ScanError::Io)?;
    let capacity = usize::try_from(length).map_err(|_| ScanError::Limit)?;
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(capacity)
        .map_err(|_| ScanError::Limit)?;
    bytes.resize(capacity, 0);
    let mut offset = 0usize;
    while offset != capacity {
        control.check()?;
        let read = match source.read(&mut bytes[offset..]) {
            Ok(read) => read,
            Err(error) if error.kind() == ErrorKind::Interrupted && error.get_ref().is_none() => {
                continue;
            }
            Err(error) => return Err(ScanError::from_source_error(&error)),
        };
        if read == 0 {
            return Err(ScanError::Invalid);
        }
        offset = offset.checked_add(read).ok_or(ScanError::Limit)?;
    }
    source.seek(SeekFrom::Start(0)).map_err(|_| ScanError::Io)?;
    verify_volumes(&mut bytes, source.volume_lengths(), control)?;
    Ok(bytes)
}

fn verify_volumes(
    bytes: &mut Vec<u8>,
    lengths: Option<&[u64]>,
    control: &Cancellation,
) -> Result<(), ScanError> {
    let profile = check::Profile::from_byte(bytes[3])?;
    let tag_size = profile.map_or(0, check::Profile::len);
    let single = [bytes.len() as u64];
    let mut start = 0usize;
    let mut output = 0usize;
    for (index, &length) in lengths.unwrap_or(&single).iter().enumerate() {
        control.check()?;
        let length = usize::try_from(length).map_err(|_| ScanError::Limit)?;
        let minimum = if index == 0 { HEADER_SIZE } else { 1 };
        if length < minimum + tag_size {
            return Err(ScanError::Invalid);
        }
        let end = start.checked_add(length).ok_or(ScanError::Limit)?;
        let volume = bytes.get(start..end).ok_or(ScanError::Invalid)?;
        if let Some(profile) = profile {
            profile.verify_footer(volume, control)?;
        }
        let body_end = end - tag_size;
        if output != start {
            bytes.copy_within(start..body_end, output);
        }
        output += body_end - start;
        start = end;
    }
    if start != bytes.len() {
        return Err(ScanError::Invalid);
    }
    bytes.truncate(output);
    Ok(())
}

fn parse(
    bytes: &mut [u8],
    control: &Cancellation,
    limits: ScanLimits,
    credential: Option<(&str, &[u8])>,
    encoding: Option<&'static str>,
) -> Result<Parsed, ScanError> {
    if bytes.len() < HEADER_SIZE + STREAM_HEADER_SIZE
        || bytes[0] != MAGIC
        || bytes[1] != VERSION
        || bytes[2] > MAX_REVISION
        || bytes[4] != NOALGO
        || bytes[7] != 1
        || bytes[10..16] != [0, 0, POD[0], POD[1], POD[2], POD[3]]
        || bytes[16] > 3
        || bytes[17] != NOALGO
    {
        return Err(ScanError::Unsupported);
    }
    let method = bytes[16];
    let windows_attributes = matches!(bytes[5], 0x10..=0x13);
    let object_profile = check::Profile::from_byte(bytes[19])?;
    let (mut cursor, end, encryption) = authenticate_stream(bytes, control, credential)?;
    let bytes = &bytes[..end];
    let mut blocks_left = pcompress::MAX_BLOCKS;
    let buffer = if method != PCOMPRESS0 {
        let size = read_u32(bytes, cursor)? as usize;
        if size == 0 {
            return Err(ScanError::Invalid);
        }
        cursor += 4;
        size
    } else {
        0
    };
    let mut records = Vec::new();
    records
        .try_reserve(limits.entries)
        .map_err(|_| ScanError::Limit)?;
    let mut total_names = 0usize;
    let mut total_payload = 0u64;
    loop {
        control.check()?;
        let header_start = cursor;
        let name_len = usize::from(read_u16(bytes, cursor)?);
        cursor = cursor.checked_add(2).ok_or(ScanError::Limit)?;
        if name_len == 0 {
            if bytes.get(cursor..cursor + 4) != Some(&EOA) {
                return Err(ScanError::Unsupported);
            }
            cursor = cursor.checked_add(4).ok_or(ScanError::Limit)?;
            if cursor != bytes.len() {
                return Err(ScanError::Invalid);
            }
            break;
        }
        if name_len > limits.name_bytes {
            return Err(ScanError::Limit);
        }
        let name_end = cursor.checked_add(name_len).ok_or(ScanError::Limit)?;
        let raw_name = bytes
            .get(cursor..name_end)
            .ok_or(ScanError::Invalid)?
            .to_vec();
        cursor = name_end;
        total_names = total_names
            .checked_add(raw_name.len())
            .ok_or(ScanError::Limit)?;
        if total_names > limits.total_name_bytes {
            return Err(ScanError::Limit);
        }
        let modified_offset = cursor;
        let metadata_end = cursor.checked_add(8).ok_or(ScanError::Limit)?;
        let _modified = read_u32(bytes, modified_offset)?;
        let attributes = read_u32(bytes, modified_offset + 4)?;
        let (name, name_encoding) = decode_name(
            &raw_name,
            encoding,
            windows_attributes && attributes & 0x10 == 0,
        )?;
        if name.contains('\0') || name.is_empty() {
            return Err(ScanError::Invalid);
        }
        let directory = name.ends_with('/') || name.ends_with('\\');
        cursor = metadata_end;
        let (size, header_end, data) = if directory {
            (0, cursor, None)
        } else {
            let size = read_u64(bytes, cursor)?;
            cursor = cursor.checked_add(8).ok_or(ScanError::Limit)?;
            total_payload = total_payload.checked_add(size).ok_or(ScanError::Limit)?;
            if total_payload > MAX_PAYLOAD {
                return Err(ScanError::Limit);
            }
            let data_offset = cursor;
            let decoded = usize::try_from(size).map_err(|_| ScanError::Limit)?;
            let data = if method == PCOMPRESS0 {
                cursor = cursor.checked_add(decoded).ok_or(ScanError::Limit)?;
                bytes.get(data_offset..cursor).ok_or(ScanError::Invalid)?;
                ObjectData::Stored(data_offset..cursor)
            } else {
                ObjectData::Compressed(pcompress::scan(
                    bytes,
                    &mut cursor,
                    decoded,
                    buffer,
                    &mut blocks_left,
                    control,
                )?)
            };
            (size, data_offset, Some(data))
        };
        let packed_size = (cursor - header_end) as u64;
        let check = if let Some(profile) = object_profile {
            let tag_start = cursor;
            cursor = cursor.checked_add(profile.len()).ok_or(ScanError::Limit)?;
            let tag = bytes.get(tag_start..cursor).ok_or(ScanError::Invalid)?;
            let header = header_start..header_end;
            if directory {
                let mut state = profile.start();
                state.update(&bytes[header]);
                if !state.matches(tag) {
                    return Err(ScanError::Invalid);
                }
                None
            } else {
                Some(ObjectCheck {
                    profile,
                    header,
                    tag: tag_start..cursor,
                })
            }
        } else {
            None
        };
        if records.len() >= limits.entries {
            return Err(ScanError::Limit);
        }
        let id = EntryId::try_from(records.len() as u64 + 1).map_err(|_| ScanError::Limit)?;
        records.push(Record {
            entry: Entry {
                details: xdzip_codec_api::EntryDetails {
                    encryption: encryption.map(str::to_owned),
                    ..Default::default()
                },
                format: Format::Pea,
                id,
                raw_name,
                decoded_name: Some(name.replace('\\', "/")),
                name_encoding,
                display_name: String::new(),
                directory,
                link: false,
                unix_mode: 0,
                size,
                size_known: true,
                packed_size,
                method: u16::from(method),
                modified_dos: 0,
                encrypted: encryption.is_some(),
                password_supported: encryption.is_some(),
                warning: false,
            },
            data,
            check,
        });
    }
    if records.is_empty() {
        return Err(ScanError::Invalid);
    }
    resolve_paths(&mut records, control, limits)?;
    let rows = records.iter().map(|record| record.entry.clone()).collect();
    Ok(Parsed { rows, records })
}

fn decode_name(
    raw: &[u8],
    encoding: Option<&'static str>,
    regular_windows_entry: bool,
) -> Result<(String, NameEncoding), ScanError> {
    // PEA 1.x names have an ANSI marker without a code page. Real writers use
    // UTF-8 or their local encoding. The spelling also determines object framing.
    if let Some(label) = encoding {
        return names::decode_legacy(raw, label)
            .map(|name| (name, NameEncoding::Legacy(label)))
            .ok_or(ScanError::Unsupported);
    }
    if let Ok(name) = std::str::from_utf8(raw) {
        let origin = if raw.is_ascii() {
            NameEncoding::Utf8
        } else {
            NameEncoding::UnmarkedUtf8
        };
        return Ok((name.to_owned(), origin));
    }
    let mut sample = names::NameSample::default();
    sample.observe_bytes(raw);
    let resolved = sample
        .finish(false)
        .decode_unmarked(raw)
        .ok_or(ScanError::Unsupported)?;
    // An undecorated Windows file may end with 0x5c as a DBCS trail byte.
    // A real directory's DOS attribute preserves its trailing separator.
    if regular_windows_entry && resolved.0.ends_with('\\') {
        for label in ["Shift_JIS", "GB18030", "Big5"] {
            if let Some(name) = names::decode_legacy(raw, label)
                && !name.ends_with('\\')
            {
                return Ok((name, NameEncoding::Legacy(label)));
            }
        }
    }
    Ok(resolved)
}

fn authenticate_stream(
    bytes: &mut [u8],
    control: &Cancellation,
    credential: Option<(&str, &[u8])>,
) -> Result<(usize, usize, Option<&'static str>), ScanError> {
    if bytes[18] == NOALGO {
        return Ok((HEADER_SIZE + STREAM_HEADER_SIZE, bytes.len(), None));
    }
    if let Some(cascade) = Cascade::from_byte(bytes[18]) {
        let (password, keyfile) = required_credential(credential)?;
        let range = cascade
            .open(password, keyfile, bytes, || control.check().is_err())
            .map_err(auth_error)?;
        return Ok((range.start, range.end, Some(cascade.name())));
    }
    let Some(cipher) = StreamControl::from_byte(bytes[18]) else {
        let profile = check::Profile::from_byte(bytes[18])?.ok_or(ScanError::Invalid)?;
        let end = profile.verify_footer(bytes, control)?.len();
        return Ok((HEADER_SIZE + STREAM_HEADER_SIZE, end, None));
    };
    let end = bytes.len();
    let (header, sealed) = bytes
        .split_first_chunk_mut::<{ pea::HEADER_SIZE }>()
        .ok_or(ScanError::Invalid)?;
    if sealed.len() < pea::TAG_SIZE + 6 || header[20..22] != [0, 0] {
        return Err(ScanError::Invalid);
    }
    let (password, keyfile) = required_credential(credential)?;
    cipher
        .open(password, keyfile, header, sealed, || {
            control.check().is_err()
        })
        .map_err(auth_error)?;
    Ok((pea::HEADER_SIZE, end - pea::TAG_SIZE, Some(cipher.name())))
}

fn required_credential<'a>(
    credential: Option<(&'a str, &'a [u8])>,
) -> Result<(&'a str, &'a [u8]), ScanError> {
    match credential {
        Some((password, keyfile)) if !password.is_empty() => Ok((password, keyfile)),
        // Pea supplies this literal passphrase for the key-file-only UI profile.
        Some((_, keyfile)) if !keyfile.is_empty() => Ok(("default", keyfile)),
        _ => Err(ScanError::PasswordRequired),
    }
}

fn auth_error(error: OpenError) -> ScanError {
    match error {
        OpenError::WrongPassword => ScanError::WrongPassword,
        OpenError::Cancelled => ScanError::Cancelled,
        OpenError::Limit => ScanError::Limit,
        OpenError::Integrity | OpenError::Invalid => ScanError::Invalid,
    }
}

fn split_root(name: &str) -> (Option<u8>, &str) {
    if let [drive, b':', b'/', ..] = name.as_bytes()
        && drive.is_ascii_alphabetic()
    {
        (Some(drive.to_ascii_uppercase()), &name[3..])
    } else if let Some(path) = name.strip_prefix('/') {
        (Some(b'/'), path)
    } else {
        (None, name)
    }
}

fn resolve_paths(
    records: &mut [Record],
    control: &Cancellation,
    limits: ScanLimits,
) -> Result<(), ScanError> {
    let mut common = Vec::<String>::new();
    let mut root = None;
    let mut mixed = false;
    for record in records.iter_mut() {
        control.check()?;
        let entry = &mut record.entry;
        let name = entry.decoded_name.as_ref().expect("parsed filename");
        let (origin, path) = split_root(name);
        let Some(parts) = archive_components(path.as_bytes(), entry.directory) else {
            entry.warning = true;
            continue;
        };
        let parent = &parts[..parts.len() - 1];
        match root {
            None => {
                root = Some(origin);
                if origin.is_some() {
                    common.extend(parent.iter().map(|part| (*part).to_owned()));
                }
            }
            Some(expected) if expected != origin => mixed = true,
            Some(_) => {
                let length = common
                    .iter()
                    .zip(parent)
                    .take_while(|(a, b)| a.as_str() == **b)
                    .count();
                common.truncate(length);
            }
        }
    }
    let mut prefix = common.join("/");
    if !prefix.is_empty() {
        prefix.push('/');
    }
    let mut retained = 0;
    for record in records {
        control.check()?;
        let entry = &mut record.entry;
        let mut name = entry.decoded_name.take().expect("parsed filename");
        let (origin, path) = split_root(&name);
        if origin.is_some() {
            if mixed || entry.warning {
                entry.warning = true;
            } else {
                let relative = path.strip_prefix(&prefix).ok_or(ScanError::Invalid)?;
                name.drain(..name.len() - relative.len());
            }
        }
        entry.display_name = names::display(&name);
        entry.decoded_name = (entry.raw_name != name.as_bytes()).then_some(name);
        retained +=
            entry.display_name.capacity() + entry.decoded_name.as_ref().map_or(0, String::capacity);
        if retained > limits.display_name_bytes {
            return Err(ScanError::Limit);
        }
    }
    Ok(())
}

fn read_u16(bytes: &[u8], offset: usize) -> Result<u16, ScanError> {
    let data = bytes.get(offset..offset + 2).ok_or(ScanError::Invalid)?;
    Ok(u16::from_le_bytes([data[0], data[1]]))
}

fn read_u32(bytes: &[u8], offset: usize) -> Result<u32, ScanError> {
    let data = bytes.get(offset..offset + 4).ok_or(ScanError::Invalid)?;
    Ok(u32::from_le_bytes([data[0], data[1], data[2], data[3]]))
}

fn read_u64(bytes: &[u8], offset: usize) -> Result<u64, ScanError> {
    let data = bytes.get(offset..offset + 8).ok_or(ScanError::Invalid)?;
    Ok(u64::from_le_bytes([
        data[0], data[1], data[2], data[3], data[4], data[5], data[6], data[7],
    ]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    macro_rules! authenticated_fixture {
        ($name:literal) => {
            include_bytes!(concat!(
                "../../../tests/fixtures/pea/fixture-",
                $name,
                ".pea"
            ))
            .as_slice()
        };
    }

    #[derive(Default)]
    struct Sink(Vec<u8>);

    #[test]
    fn binary_keyfile_authenticates_single_ciphers_and_cascade() {
        let keyfile: Vec<_> = (0..PeaCodec::MAX_KEYFILE)
            .map(|n| (n % 251) as u8)
            .collect();
        let control = Cancellation::default();
        let limits = ScanLimits::default();
        let expected = b"PEA block fixture\n".repeat(40);
        for (bytes, password) in [
            (
                include_bytes!("../../../tests/fixtures/pea/fixture-keyfile-eax256.pea").as_slice(),
                "fixture-password",
            ),
            (
                include_bytes!("../../../tests/fixtures/pea/fixture-keyfile-triats.pea").as_slice(),
                "fixture-password",
            ),
            (
                include_bytes!("../../../tests/fixtures/pea/fixture-keyfile-hmac.pea").as_slice(),
                "",
            ),
        ] {
            let mut input = Cursor::new(bytes);
            assert!(matches!(
                PeaCodec.scan(&mut input, &control, limits),
                Err(ScanError::PasswordRequired)
            ));
            let mut wrong = keyfile.clone();
            wrong[2047] ^= 1;
            assert!(matches!(
                PeaCodec.scan_with_credential(
                    &mut input,
                    &control,
                    limits,
                    Some((password, &wrong))
                ),
                Err(ScanError::WrongPassword),
            ));
            let auth = Some((password, keyfile.as_slice()));
            let rows = PeaCodec
                .scan_with_credential(&mut input, &control, limits, auth)
                .unwrap();
            let row = rows
                .iter()
                .find(|entry| entry.display_name == "short.txt")
                .unwrap();
            let mut payload = PeaCodec
                .open_payload_with_credential(&mut input, &rows, &control, auth)
                .unwrap();
            let mut output = Sink(Vec::new());
            payload.decode(row, &mut output, &control).unwrap();
            assert_eq!(output.0, expected);

            let mut corrupted = bytes.to_vec();
            *corrupted.last_mut().unwrap() ^= 1;
            assert!(matches!(
                PeaCodec.scan_with_credential(&mut Cursor::new(corrupted), &control, limits, auth),
                Err(ScanError::Invalid),
            ));
        }
    }

    impl DecodedSink for Sink {
        fn write_chunk(&mut self, data: &[u8]) -> Result<(), DecodeError> {
            self.0.extend_from_slice(data);
            Ok(())
        }
    }

    fn fixture() -> Vec<u8> {
        let mut bytes = vec![MAGIC, VERSION, MAX_REVISION, 0, 0, 0, 0, 1, 0x21, 0];
        bytes.extend_from_slice(&[0, 0, POD[0], POD[1], POD[2], POD[3], 0, 0, 0, 0]);
        push_file(&mut bytes, b"hello.txt", b"hello");
        push_dir(&mut bytes, b"folder/");
        push_file(&mut bytes, "utf8-文件".as_bytes(), b"payload");
        bytes.extend_from_slice(&[0, 0, EOA[0], EOA[1], EOA[2], EOA[3]]);
        bytes
    }

    fn push_file(bytes: &mut Vec<u8>, name: &[u8], data: &[u8]) {
        bytes.extend_from_slice(&(name.len() as u16).to_le_bytes());
        bytes.extend_from_slice(name);
        bytes.extend_from_slice(&0u32.to_le_bytes());
        bytes.extend_from_slice(&0u32.to_le_bytes());
        bytes.extend_from_slice(&(data.len() as u64).to_le_bytes());
        bytes.extend_from_slice(data);
    }

    fn push_dir(bytes: &mut Vec<u8>, name: &[u8]) {
        bytes.extend_from_slice(&(name.len() as u16).to_le_bytes());
        bytes.extend_from_slice(name);
        bytes.extend_from_slice(&0u32.to_le_bytes());
        bytes.extend_from_slice(&0u32.to_le_bytes());
    }

    #[test]
    fn scans_store_only_profile_and_preserves_duplicate_physical_rows() {
        let rows = PeaCodec
            .scan(
                &mut Cursor::new(fixture()),
                &Cancellation::default(),
                ScanLimits::default(),
            )
            .unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].raw_name, b"hello.txt");
        assert_eq!(rows[0].size, 5);
        assert!(!rows[0].warning);
        assert!(rows[1].directory);
        assert_eq!(rows[2].display_name, "utf8-文件");
    }

    #[test]
    fn legacy_multibyte_names_are_decoded_before_classifying_directories() {
        let mut bytes = fixture()[..20].to_vec();
        bytes[5] = 0x12;
        push_file(&mut bytes, b"C:\\Fixture\\\x95\x5c", b"contents");
        push_dir(&mut bytes, b"C:\\Fixture\\\x93\xfa\x96\x7b\\");
        let last = bytes.len();
        bytes[last - 4] = 0x10;
        bytes.extend_from_slice(b"\0\0EOA\0");
        let cancel = Cancellation::default();
        let limits = ScanLimits::default();
        let parsed = parse(&mut bytes, &cancel, limits, None, Some("Shift_JIS")).unwrap();
        assert_eq!(parsed.rows[0].display_name, "表");
        assert!(!parsed.rows[0].directory);
        assert_eq!(parsed.rows[0].raw_name, b"C:\\Fixture\\\x95\x5c");
        assert_eq!(parsed.rows[1].display_name, "日本/");
        assert!(parsed.rows[1].directory);
        assert_eq!(
            parsed.rows[1].name_encoding,
            NameEncoding::Legacy("Shift_JIS")
        );
        assert_eq!(parsed.rows[0].size, 8);
        let auto = parse(&mut bytes, &cancel, limits, None, None).unwrap();
        assert_eq!(auto.rows[0].display_name, "表");
        assert!(!auto.rows[0].directory);
        assert!(auto.rows[1].directory);
    }

    #[test]
    fn rejects_compression_checks_encryption_and_trailing_bytes() {
        let mut compressed = fixture();
        compressed[16] = 4;
        assert_eq!(
            PeaCodec.scan(
                &mut Cursor::new(compressed),
                &Cancellation::default(),
                ScanLimits::default()
            ),
            Err(ScanError::Unsupported)
        );
        let mut trailing = fixture();
        trailing.push(0);
        assert_eq!(
            PeaCodec.scan(
                &mut Cursor::new(trailing),
                &Cancellation::default(),
                ScanLimits::default()
            ),
            Err(ScanError::Invalid)
        );
    }

    #[test]
    fn reference_pcompress_levels_and_absolute_names_extract_exactly() {
        let cancel = Cancellation::default();
        let mut expected = vec![b'A'; 1024 * 1024];
        expected.extend(0..=250);
        let short = b"PEA block fixture\n".repeat(40);
        for (method, fixture) in [
            (
                1,
                include_bytes!("../../../tests/fixtures/pea/pcompress1.pea").as_slice(),
            ),
            (
                2,
                include_bytes!("../../../tests/fixtures/pea/pcompress2.pea").as_slice(),
            ),
            (
                3,
                include_bytes!("../../../tests/fixtures/pea/pcompress3.pea").as_slice(),
            ),
        ] {
            let mut input = Cursor::new(fixture);
            let rows = PeaCodec
                .scan(&mut input, &cancel, ScanLimits::default())
                .unwrap();
            assert_eq!(rows.len(), 3);
            let mut payload = PeaCodec.open_payload(&mut input, &rows, &cancel).unwrap();
            for (entry, name, data) in [
                (&rows[0], "many.bin", expected.as_slice()),
                (&rows[1], "short.txt", short.as_slice()),
                (&rows[2], "empty.txt", &[][..]),
            ] {
                assert!(entry.payload_supported());
                assert_eq!(entry.method, method);
                assert_eq!(entry.name_bytes(), name.as_bytes());
                assert!(entry.raw_name.starts_with(b"C:\\XDZipFixture\\inputs\\"));
                let mut sink = Sink(Vec::new());
                payload.decode(entry, &mut sink, &cancel).unwrap();
                assert_eq!(sink.0, data);
            }
            let mut corrupted = fixture.to_vec();
            let parsed = parse(
                &mut fixture.to_vec(),
                &cancel,
                ScanLimits::default(),
                None,
                None,
            )
            .unwrap();
            let Some(ObjectData::Compressed(blocks)) = &parsed.records[1].data else {
                panic!("short reference member has compressed blocks");
            };
            blocks[0].damage_checksum(&mut corrupted);
            let mut input = Cursor::new(corrupted);
            let mut reader = PeaCodec.open_payload(&mut input, &rows, &cancel).unwrap();
            assert_eq!(
                reader.decode(&rows[1], &mut Sink(Vec::new()), &cancel),
                Err(DecodeError::Integrity)
            );
        }
    }

    #[test]
    fn native_integrity_profiles_cover_stream_volume_and_objects() {
        macro_rules! fixtures {
            ($($name:literal),+ $(,)?) => {
                [$(include_bytes!(concat!(
                    "../../../tests/fixtures/pea/checks/", $name, ".pea"
                )).as_slice()),+]
            };
        }
        let cancel = Cancellation::default();
        let limits = ScanLimits::default();
        for fixture in fixtures!(
            "adler32",
            "crc32",
            "crc64",
            "md5",
            "ripemd160",
            "sha1",
            "sha256",
            "sha512",
            "whirlpool",
            "sha3_256",
            "sha3_512",
            "blake2s",
            "blake2b",
        ) {
            let mut input = Cursor::new(fixture);
            let rows = PeaCodec.scan(&mut input, &cancel, limits).unwrap();
            assert_eq!(rows.len(), 3);
            let mut reader = PeaCodec.open_payload(&mut input, &rows, &cancel).unwrap();
            let expected = b"abc".repeat(70);
            for (row, (name, bytes)) in rows.iter().zip([
                ("dir/", &[][..]),
                ("dir/bytes.txt", &expected),
                ("empty.bin", &[]),
            ]) {
                assert_eq!(row.display_name, name);
                let mut sink = Sink::default();
                reader.decode(row, &mut sink, &cancel).unwrap();
                assert_eq!(sink.0, bytes);
            }
        }
    }

    #[test]
    fn reports_corruption_at_each_integrity_boundary() {
        const OBJECT: &[u8] = include_bytes!("../../../tests/fixtures/pea/checks/crc64.pea");
        const ALL: &[u8] = include_bytes!("../../../tests/fixtures/pea/checks/adler32.pea");
        let cancel = Cancellation::default();
        let limits = ScanLimits::default();
        let mut damaged = ALL.to_vec();
        *damaged.last_mut().unwrap() ^= 1;
        assert_eq!(
            PeaCodec.scan(&mut Cursor::new(damaged), &cancel, limits),
            Err(ScanError::Invalid)
        );

        let mut damaged = ALL[..ALL.len() - 4].to_vec();
        damaged[3] = 0;
        assert_eq!(
            PeaCodec.scan(&mut Cursor::new(damaged), &cancel, limits),
            Err(ScanError::Invalid)
        );

        let mut damaged = OBJECT.to_vec();
        let parsed = parse(&mut damaged, &cancel, limits, None, None).unwrap();
        let file_check = parsed.records[1].check.as_ref().unwrap();
        damaged[file_check.tag.start] ^= 1;
        let mut input = Cursor::new(damaged);
        let mut reader = PeaCodec
            .open_payload(&mut input, &parsed.rows, &cancel)
            .unwrap();
        assert_eq!(
            reader.decode(&parsed.rows[1], &mut Sink::default(), &cancel),
            Err(DecodeError::Integrity)
        );

        let mut damaged = OBJECT.to_vec();
        let directory_tag = HEADER_SIZE + STREAM_HEADER_SIZE + 2 + b"dir/".len() + 8;
        damaged[directory_tag] ^= 1;
        assert_eq!(
            PeaCodec.scan(&mut Cursor::new(damaged), &cancel, limits),
            Err(ScanError::Invalid)
        );
    }

    #[test]
    fn volume_checks_cover_each_physical_part_before_assembling_the_stream() {
        const CHECKED: &[u8] = include_bytes!("../../../tests/fixtures/pea/checks/adler32.pea");
        let cancel = Cancellation::default();
        let body = &CHECKED[..CHECKED.len() - 4];
        let parts = [&body[..10], &body[10..11], &body[11..]];
        let lengths = parts.map(|part| part.len() as u64 + 4);
        let mut split = Vec::new();
        for part in parts {
            split.extend_from_slice(part);
            split.extend_from_slice(&adler2::adler32_slice(part).to_le_bytes());
        }
        let mut checked = split.clone();
        verify_volumes(&mut checked, Some(&lengths), &cancel).unwrap();
        assert_eq!(checked, body);
        let parsed = parse(&mut checked, &cancel, ScanLimits::default(), None, None).unwrap();
        assert_eq!(parsed.rows.len(), 3);
        split[14] ^= 1;
        assert_eq!(
            verify_volumes(&mut split, Some(&lengths), &cancel),
            Err(ScanError::Invalid)
        );
    }

    #[test]
    fn single_cipher_profiles_authenticate_before_exposing_rows_or_payload() {
        const PASSWORD: &str = "fixture-password";
        let cancel = Cancellation::default();
        let limits = ScanLimits::default();
        let short = b"PEA block fixture\n".repeat(40);
        for (data, encryption) in [
            (authenticated_fixture!("hmac"), "AES-128 HMAC-SHA1"),
            (authenticated_fixture!("eax"), "AES-128 EAX"),
            (authenticated_fixture!("tf"), "Twofish-128 EAX"),
            (authenticated_fixture!("sp"), "Serpent-128 EAX"),
            (authenticated_fixture!("eax256"), "AES-256 EAX"),
            (authenticated_fixture!("tf256"), "Twofish-256 EAX"),
            (authenticated_fixture!("sp256"), "Serpent-256 EAX"),
        ] {
            let mut source = Cursor::new(data);
            assert_eq!(
                PeaCodec.scan(&mut source, &cancel, limits),
                Err(ScanError::PasswordRequired)
            );
            assert_eq!(
                PeaCodec.scan_with_password(&mut source, &cancel, limits, Some("wrong")),
                Err(ScanError::WrongPassword)
            );
            let rows = PeaCodec
                .scan_with_password(&mut source, &cancel, limits, Some(PASSWORD))
                .unwrap();
            let row = &rows[1];
            assert!(row.encrypted && row.password_supported);
            assert_eq!(row.details.encryption.as_deref(), Some(encryption));
            assert_eq!(row.display_name, "short.txt");
            let mut sink = Sink::default();
            PeaCodec
                .open_payload_with_password(&mut source, &rows, &cancel, Some(PASSWORD))
                .unwrap()
                .decode(row, &mut sink, &cancel)
                .unwrap();
            assert_eq!(sink.0, short);

            let mut corrupted = data.to_vec();
            corrupted[data.len() - 1] ^= 1;
            let mut source = Cursor::new(corrupted);
            assert_eq!(
                PeaCodec.scan_with_password(&mut source, &cancel, limits, Some(PASSWORD)),
                Err(ScanError::Invalid)
            );
            assert!(matches!(
                PeaCodec.open_payload_with_password(&mut source, &rows, &cancel, Some(PASSWORD)),
                Err(DecodeError::Integrity)
            ));
        }
    }

    #[test]
    fn cascade_profiles_check_authentication_and_derivation_cost() {
        let cancel = Cancellation::default();
        let limits = ScanLimits::default();
        let password = Some("fixture-password");
        for fixture in [
            authenticated_fixture!("triats0"),
            authenticated_fixture!("tritsa0"),
            authenticated_fixture!("trisat0"),
            authenticated_fixture!("sriats0"),
            authenticated_fixture!("sritsa0"),
            authenticated_fixture!("srisat0"),
            authenticated_fixture!("hriats0"),
            authenticated_fixture!("hritsa0"),
            authenticated_fixture!("hrisat0"),
            authenticated_fixture!("sriats1"),
        ] {
            let rows = PeaCodec
                .scan_with_password(&mut Cursor::new(fixture), &cancel, limits, password)
                .unwrap();
            assert_eq!(rows.len(), 3);
            assert!(rows[1].encrypted && rows[1].password_supported);
            assert_eq!(rows[1].display_name, "short.txt");
        }
        let mut bad_tag = authenticated_fixture!("triats0").to_vec();
        *bad_tag.last_mut().unwrap() ^= 1;
        assert_eq!(
            PeaCodec.scan_with_password(&mut Cursor::new(bad_tag), &cancel, limits, password),
            Err(ScanError::Invalid)
        );
        let mut excessive = authenticated_fixture!("sriats1").to_vec();
        excessive[9] = 3;
        assert_eq!(
            PeaCodec.scan_with_password(&mut Cursor::new(excessive), &cancel, limits, password),
            Err(ScanError::Limit)
        );
        let mut source = Cursor::new(authenticated_fixture!("triats0"));
        assert_eq!(
            PeaCodec.scan_with_password(&mut source, &cancel, limits, Some("wrong")),
            Err(ScanError::WrongPassword)
        );
    }

    #[test]
    fn payload_snapshot_and_copy_are_bounded() {
        let bytes = fixture();
        let rows = PeaCodec
            .scan(
                &mut Cursor::new(bytes.clone()),
                &Cancellation::default(),
                ScanLimits::default(),
            )
            .unwrap();
        let mut source = Cursor::new(bytes);
        let cancellation = Cancellation::default();
        let mut reader = PeaCodec
            .open_payload(&mut source, &rows, &cancellation)
            .unwrap();
        let mut output = Vec::new();
        struct Sink<'a>(&'a mut Vec<u8>);
        impl DecodedSink for Sink<'_> {
            fn write_chunk(&mut self, bytes: &[u8]) -> Result<(), DecodeError> {
                self.0.extend_from_slice(bytes);
                Ok(())
            }
        }
        reader
            .decode(&rows[0], &mut Sink(&mut output), &Cancellation::default())
            .unwrap();
        assert_eq!(output, b"hello");
        reader
            .decode(&rows[1], &mut Sink(&mut output), &Cancellation::default())
            .unwrap();
        assert_eq!(output, b"hello");
    }
}
