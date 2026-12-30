// crates/xdzip-codec-zip/src/payload.rs

//! Strict ZIP payload ranges from APPNOTE 6.3.10 sections 4.3.7-4.3.9/4.5.3.
//! The host retains every output and commit capability.
use crate::{
    ZipCodec, aes,
    record::{self, ExtraFields},
};
use std::cell::Cell;
use std::io::{self, Read, Seek, SeekFrom};
use std::rc::Rc;
use xdzip_codec_api::payload::{DecodeError, DecodedSink, PayloadCodec, PayloadReader};
use xdzip_codec_api::{Cancellation, Entry, ReadSource, ScanError, ScanLimits};
use xdzip_codec_stream::xz::XzReader;
use xdzip_codec_stream::zstd::ZstdReader;
use xdzip_compression::{
    Bzip2Reader, Crc32, DeflateReader, LegacyZipReader, LzmaReader, PpmdIReader, PpmdWork,
};
use xdzip_crypto::zip_crypto::{HEADER_LEN, ZipCrypto};

const BLOCK: usize = 128 * 1024;
const INPUT_LIMIT: u64 = 20 * 1024 * 1024 * 1024;
struct Input<'a> {
    source: &'a mut dyn ReadSource,
    control: &'a Cancellation,
    remaining: Rc<Cell<u64>>,
}
fn source_error(error: io::Error) -> io::Error {
    if let Some(value) = error
        .get_ref()
        .and_then(|value| value.downcast_ref::<ScanError>())
    {
        io::Error::other(*value)
    } else {
        io::Error::other(ScanError::Io)
    }
}
impl Read for Input<'_> {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        self.control.check().map_err(io::Error::other)?;
        let remaining = self.remaining.get();
        if remaining == 0 && !bytes.is_empty() {
            return Err(io::Error::other(ScanError::Limit));
        }
        let bound = bytes.len().min(remaining.min(usize::MAX as u64) as usize);
        let count = loop {
            self.control.check().map_err(io::Error::other)?;
            match self.source.read(&mut bytes[..bound]) {
                Err(error)
                    if error.kind() == io::ErrorKind::Interrupted && error.get_ref().is_none() =>
                {
                    continue;
                }
                result => break result.map_err(source_error)?,
            }
        };
        self.remaining.set(remaining - count as u64);
        Ok(count)
    }
}
impl Seek for Input<'_> {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        self.control.check().map_err(io::Error::other)?;
        self.source.seek(position).map_err(source_error)
    }
}
impl ReadSource for Input<'_> {}
struct PayloadRecord {
    id: u64,
    central: record::Record,
    effective_name: Vec<u8>,
    boundary: u64,
}
struct ZipPayload<'a> {
    input: Input<'a>,
    records: Vec<PayloadRecord>,
    output: Vec<u8>,
    model_work: Cell<u64>,
}
const ZIP_MODEL_WORK: u64 = 8 << 30;
fn matches_snapshot(expected: &Entry, header: &record::Record) -> bool {
    let (rejection, effective_method) = header.payload_profile();
    header.name == expected.raw_name
        && crate::names::matches(expected, header.utf8(), &header.extra)
        && header.is_dir() == expected.directory
        && header.size == expected.size
        && header.packed_size == expected.packed_size
        && header.method == expected.method
        && header.encrypted() == expected.encrypted
        && (header.encrypted() && rejection.is_none()) == expected.password_supported
        && rejection == expected.details.rejection
        && effective_method == expected.details.effective_method
}
impl PayloadCodec for ZipCodec {
    fn open_payload<'a>(
        &self,
        source: &'a mut dyn ReadSource,
        snapshot: &[Entry],
        control: &'a Cancellation,
    ) -> Result<Box<dyn PayloadReader + 'a>, DecodeError> {
        self.open_full(source, snapshot, INPUT_LIMIT, control)
    }
}
impl ZipCodec {
    /// Open a confirmed large ZIP with a bounded cumulative input allowance.
    /// Reserve one GiB above the output ceiling for headers, descriptors and
    /// compression overhead. Metadata and model-work limits do not change.
    pub fn open_large_payload<'a>(
        &self,
        source: &'a mut dyn ReadSource,
        snapshot: &[Entry],
        subset: bool,
        control: &'a Cancellation,
    ) -> Result<Box<dyn PayloadReader + 'a>, DecodeError> {
        const LARGE_INPUT_LIMIT: u64 = 65 << 30;
        if subset {
            self.open_subset(source, snapshot, LARGE_INPUT_LIMIT, control)
        } else {
            self.open_full(source, snapshot, LARGE_INPUT_LIMIT, control)
        }
    }
    fn open_full<'a>(
        &self,
        source: &'a mut dyn ReadSource,
        snapshot: &[Entry],
        input_limit: u64,
        control: &'a Cancellation,
    ) -> Result<Box<dyn PayloadReader + 'a>, DecodeError> {
        check(control)?;
        if snapshot.len() > xdzip_codec_api::MAX_ENTRIES {
            return Err(DecodeError::Limit);
        }
        let remaining = Rc::new(Cell::new(64 * 1024 * 1024));
        let mut input = Input {
            source,
            control,
            remaining: Rc::clone(&remaining),
        };
        let directory = record::read_directory(&mut input, control, ScanLimits::default())
            .map_err(scan_error)?;
        if directory.records.len() != snapshot.len() {
            return Err(DecodeError::Integrity);
        }
        let mut offsets: Vec<_> = directory
            .records
            .iter()
            .map(|record| record.local_offset)
            .collect();
        offsets.sort_unstable();
        check(control)?;
        if offsets
            .iter()
            .any(|offset| *offset < directory.base_offset || *offset >= directory.central_offset)
            || offsets.windows(2).any(|pair| pair[0] == pair[1])
        {
            return Err(DecodeError::Integrity);
        }
        let mut records = Vec::with_capacity(snapshot.len());
        let mut names = 0usize;
        for (index, central) in directory.records.into_iter().enumerate() {
            check(control)?;
            let expected = &snapshot[index];
            if expected.id.get() != index as u64 + 1 || !matches_snapshot(expected, &central) {
                return Err(DecodeError::Integrity);
            }
            names = names
                .checked_add(expected.name_bytes().len())
                .ok_or(DecodeError::Limit)?;
            if expected.name_bytes().len() > 4096 || names > 16 * 1024 * 1024 {
                return Err(DecodeError::Limit);
            }
            let physical = offsets
                .binary_search(&central.local_offset)
                .map_err(|_| DecodeError::Integrity)?;
            let boundary = offsets
                .get(physical + 1)
                .copied()
                .unwrap_or(directory.central_offset);
            records.push(PayloadRecord {
                id: expected.id.get(),
                boundary,
                central,
                effective_name: expected.name_bytes().to_vec(),
            });
        }
        remaining.set(input_limit);
        Ok(Box::new(ZipPayload {
            input,
            records,
            output: vec![0; BLOCK],
            model_work: Cell::new(ZIP_MODEL_WORK),
        }))
    }
}
impl ZipCodec {
    /// Validate a bounded selected snapshot against every central-directory record, then
    /// decode only selected payloads. All local offsets participate in overlap checks.
    pub fn open_selected_payload<'a>(
        &self,
        source: &'a mut dyn ReadSource,
        snapshot: &[Entry],
        control: &'a Cancellation,
    ) -> Result<Box<dyn PayloadReader + 'a>, DecodeError> {
        self.open_subset(source, snapshot, INPUT_LIMIT, control)
    }
    fn open_subset<'a>(
        &self,
        source: &'a mut dyn ReadSource,
        snapshot: &[Entry],
        input_limit: u64,
        control: &'a Cancellation,
    ) -> Result<Box<dyn PayloadReader + 'a>, DecodeError> {
        check(control)?;
        if snapshot.len() > xdzip_codec_api::MAX_ENTRIES {
            return Err(DecodeError::Limit);
        }
        let expected: std::collections::BTreeMap<_, _> =
            snapshot.iter().map(|e| (e.id.get(), e)).collect();
        if expected.len() != snapshot.len() {
            return Err(DecodeError::Integrity);
        }
        let limits = indexed_limits();
        let mut offsets = Vec::new();
        let mut selected = Vec::new();
        let mut ordinal = 0;
        let mut retained = 0;
        let directory = record::visit_directory(
            source,
            control,
            limits,
            xdzip_codec_api::MAX_INDEX_ENTRIES,
            256 * 1024 * 1024,
            &mut |record| {
                ordinal += 1;
                offsets.push(record.local_offset);
                if let Some(entry) = expected.get(&ordinal) {
                    retained += std::mem::size_of::<PayloadRecord>()
                        + record.name.len()
                        + record.extra.len()
                        + record.comment.len()
                        + entry.name_bytes().len();
                    if retained > 64 * 1024 * 1024 {
                        return Err(ScanError::Limit);
                    }
                    if !matches_snapshot(entry, &record) {
                        return Err(ScanError::SourceChanged);
                    }
                    selected.push((ordinal, record, entry.name_bytes().to_vec()));
                }
                Ok(())
            },
        )
        .map_err(scan_error)?;
        if selected.len() != snapshot.len() {
            return Err(DecodeError::Integrity);
        }
        offsets.sort_unstable();
        check(control)?;
        if offsets
            .iter()
            .any(|at| *at < directory.base_offset || *at >= directory.central_offset)
            || offsets.windows(2).any(|pair| pair[0] == pair[1])
        {
            return Err(DecodeError::Integrity);
        }
        let mut records = Vec::with_capacity(selected.len());
        for (id, central, effective_name) in selected {
            let at = offsets
                .binary_search(&central.local_offset)
                .map_err(|_| DecodeError::Integrity)?;
            let boundary = offsets
                .get(at + 1)
                .copied()
                .unwrap_or(directory.central_offset);
            records.push(PayloadRecord {
                id,
                central,
                effective_name,
                boundary,
            });
        }
        Ok(Box::new(ZipPayload {
            input: Input {
                source,
                control,
                remaining: Rc::new(Cell::new(input_limit)),
            },
            records,
            output: vec![0; BLOCK],
            model_work: Cell::new(ZIP_MODEL_WORK),
        }))
    }
}
fn indexed_limits() -> ScanLimits {
    ScanLimits {
        entries: xdzip_codec_api::MAX_INDEX_ENTRIES,
        total_name_bytes: 128 * 1024 * 1024,
        display_name_bytes: 128 * 1024 * 1024,
        read_bytes: 256 * 1024 * 1024,
        ..Default::default()
    }
}

/// A single read-only check owns both the cross-page layout and the cumulative
/// decoder budgets. Only the current page retains variable-sized ZIP headers.
pub struct IndexedCheck<'a> {
    payload: ZipPayload<'a>,
    positions: Vec<(u64, u64)>,
    offsets: Vec<u64>,
    base: u64,
    central: u64,
    end: u64,
    next: usize,
    names: usize,
}

/// Maximum physical records loaded together for a disk-indexed check.
pub const CHECK_PAGE: usize = 64;

impl ZipCodec {
    /// Bind central ordinals to their local offsets once, before decoding.
    /// Local records may appear in a different order from the central directory.
    pub fn open_indexed_check<'a>(
        &self,
        source: &'a mut dyn ReadSource,
        count: usize,
        control: &'a Cancellation,
    ) -> Result<IndexedCheck<'a>, DecodeError> {
        self.open_indexed_extraction(source, count, control, false)
    }
    /// Validate all local boundaries once. Share the input budget across every page.
    pub fn open_indexed_extraction<'a>(
        &self,
        source: &'a mut dyn ReadSource,
        count: usize,
        control: &'a Cancellation,
        large: bool,
    ) -> Result<IndexedCheck<'a>, DecodeError> {
        if count > xdzip_codec_api::MAX_INDEX_ENTRIES {
            return Err(DecodeError::Limit);
        }
        let mut positions = Vec::with_capacity(count);
        let mut end = 0;
        let limits = indexed_limits();
        let directory = record::visit_directory(
            source,
            control,
            limits,
            limits.entries,
            limits.read_bytes,
            &mut |r| {
                if positions.len() >= count {
                    return Err(ScanError::Invalid);
                }
                positions.push((r.central_offset, r.local_offset));
                end =
                    r.central_offset + 46 + (r.name.len() + r.extra.len() + r.comment.len()) as u64;
                Ok(())
            },
        )
        .map_err(scan_error)?;
        if positions.len() != count {
            return Err(DecodeError::Integrity);
        }
        let mut offsets: Vec<_> = positions.iter().map(|&(_, local)| local).collect();
        offsets.sort_unstable();
        check(control)?;
        if offsets.windows(2).any(|pair| pair[0] == pair[1]) {
            return Err(DecodeError::Integrity);
        }
        Ok(IndexedCheck {
            payload: ZipPayload {
                input: Input {
                    source,
                    control,
                    remaining: Rc::new(Cell::new(if large { 65 << 30 } else { INPUT_LIMIT })),
                },
                records: Vec::with_capacity(CHECK_PAGE),
                output: vec![0; BLOCK],
                model_work: Cell::new(ZIP_MODEL_WORK),
            },
            positions,
            offsets,
            base: directory.base_offset,
            central: directory.central_offset,
            end,
            next: 0,
            names: 0,
        })
    }
}
impl IndexedCheck<'_> {
    /// Read the next contiguous central range. The second pass is bounded by
    /// the first pass's disjoint record spans, independent of payload retries.
    pub fn page(&mut self, entries: &[Entry]) -> Result<&mut dyn PayloadReader, DecodeError> {
        if entries.is_empty() || entries.len() > CHECK_PAGE {
            return Err(DecodeError::Limit);
        }
        let after = self.next + entries.len();
        let positions = self
            .positions
            .get(self.next..after)
            .ok_or(DecodeError::Integrity)?;
        let start = positions[0].0;
        let end = self.positions.get(after).map_or(self.end, |p| p.0);
        let control = self.payload.input.control;
        check(control)?;
        let source = &mut *self.payload.input.source;
        source.seek(SeekFrom::Start(start)).map_err(read_error)?;
        let mut stream = io::BufReader::with_capacity(8192, source.take(end - start));
        self.payload.records.clear();
        for (i, (&(at, local), entry)) in positions.iter().zip(entries).enumerate() {
            check(control)?;
            let (central, next) = record::read_central(
                &mut stream,
                at,
                self.base,
                self.central,
                end,
                indexed_limits(),
                &mut self.names,
            )
            .map_err(scan_error)?;
            if next != positions.get(i + 1).map_or(end, |p| p.0)
                || central.local_offset != local
                || entry.id.get() != (self.next + i + 1) as u64
                || !matches_snapshot(entry, &central)
                || entry
                    .details
                    .crc
                    .is_some_and(|crc| crc != (central.crc, 32))
            {
                return Err(DecodeError::Integrity);
            }
            let index = self
                .offsets
                .binary_search(&local)
                .map_err(|_| DecodeError::Integrity)?;
            self.payload.records.push(PayloadRecord {
                id: entry.id.get(),
                central,
                effective_name: entry.name_bytes().to_vec(),
                boundary: self.offsets.get(index + 1).copied().unwrap_or(self.central),
            });
        }
        self.next = after;
        Ok(&mut self.payload)
    }
}
impl PayloadReader for ZipPayload<'_> {
    fn decode(
        &mut self,
        expected: &Entry,
        sink: &mut dyn DecodedSink,
        control: &Cancellation,
    ) -> Result<(), DecodeError> {
        self.decode_with_password(expected, sink, control, None)
    }
    fn decode_with_password(
        &mut self,
        expected: &Entry,
        sink: &mut dyn DecodedSink,
        control: &Cancellation,
        password: Option<&str>,
    ) -> Result<(), DecodeError> {
        check(control)?;
        if expected.warning || !(crate::rewritable_method(expected.method) || expected.method == 99)
        {
            return Err(DecodeError::Unsupported);
        }
        let index = expected
            .id
            .get()
            .checked_sub(1)
            .and_then(|index| usize::try_from(index).ok())
            .ok_or(DecodeError::Integrity)?;
        let index = self
            .records
            .binary_search_by_key(&(index as u64 + 1), |record| record.id)
            .map_err(|_| DecodeError::Integrity)?;
        let record = self.records.get(index).ok_or(DecodeError::Integrity)?;
        let central = &record.central;
        if expected.name_bytes() != record.effective_name || !matches_snapshot(expected, central) {
            return Err(DecodeError::Integrity);
        }
        if !expected.encrypted && expected.method == 99 {
            return Err(DecodeError::Unsupported);
        }
        let profile = if expected.method == 99 {
            Some(aes::profile(ExtraFields::new(&central.extra))?.ok_or(DecodeError::Integrity)?)
        } else {
            None
        };
        if profile.is_some_and(|profile| profile.version == 2 && central.crc != 0) {
            return Err(DecodeError::Integrity);
        }
        if expected.encrypted && !central.password_supported() {
            return Err(DecodeError::Unsupported);
        }
        let admitted_flags = if expected.encrypted { 0x080f } else { 0x080e };
        if central.flags & !admitted_flags != 0 || (expected.directory && expected.size != 0) {
            return Err(DecodeError::Unsupported);
        }
        let local = local_record(
            &mut self.input,
            central,
            expected.name_bytes(),
            record.boundary,
            control,
        )?;
        self.input
            .seek(SeekFrom::Start(local.data_start))
            .map_err(read_error)?;
        let mut range = (&mut self.input).take(local.data_end - local.data_start);
        let model_work = PpmdZipWork {
            control,
            left: &self.model_work,
        };
        if let Some(profile) = profile {
            let packed = profile.compressed_size(central.packed_size)?;
            if profile.method == 0 && expected.size != packed {
                return Err(DecodeError::Integrity);
            }
            let password = password.ok_or(DecodeError::PasswordRequired)?;
            let mut plain =
                aes::AesReader::new(&mut range, central.packed_size, password, profile)?;
            {
                let mut payload = method_reader(
                    &mut plain,
                    profile.method,
                    central.flags,
                    packed,
                    central.size,
                    model_work,
                )?;
                read_to_sink(
                    &mut payload,
                    &mut self.output,
                    expected.size,
                    (profile.version == 1).then_some(central.crc),
                    sink,
                    control,
                )?;
            }
            plain.finish_auth().map_err(read_error)?;
            if range.limit() != 0 {
                return Err(DecodeError::Integrity);
            }
            return check(control);
        }
        if central.zip_crypto() {
            let packed = central
                .packed_size
                .checked_sub(HEADER_LEN as u64)
                .ok_or(DecodeError::Integrity)?;
            if central.method == 0 && central.size != packed {
                return Err(DecodeError::Integrity);
            }
            let password = password.ok_or(DecodeError::PasswordRequired)?;
            let mut header = [0; HEADER_LEN];
            range.read_exact(&mut header).map_err(read_error)?;
            let verifier = if central.flags & 8 != 0 {
                (local.modified_time >> 8) as u8
            } else {
                (central.crc >> 24) as u8
            };
            let mut cipher = ZipCrypto::new(password.as_bytes(), header, verifier)
                .ok_or(DecodeError::WrongPassword)?;
            (|| {
                let mut payload = method_reader(
                    cipher.reader(&mut range),
                    central.method,
                    central.flags,
                    packed,
                    central.size,
                    model_work,
                )?;
                read_to_sink(
                    &mut payload,
                    &mut self.output,
                    expected.size,
                    Some(central.crc),
                    sink,
                    control,
                )
            })()
            .map_err(|error| match error {
                DecodeError::Integrity => DecodeError::PasswordOrIntegrity,
                other => other,
            })?;
            if range.limit() != 0 {
                return Err(DecodeError::PasswordOrIntegrity);
            }
            return check(control);
        }
        if central.method == 0 && central.size != central.packed_size {
            return Err(DecodeError::Integrity);
        }
        {
            let mut payload = method_reader(
                &mut range,
                central.method,
                central.flags,
                central.packed_size,
                central.size,
                model_work,
            )?;
            read_to_sink(
                &mut payload,
                &mut self.output,
                expected.size,
                Some(central.crc),
                sink,
                control,
            )?;
        }
        if range.limit() != 0 {
            return Err(DecodeError::Integrity);
        }
        check(control)
    }
}

// Method framing stays inside the already authorized physical ZIP payload span.
fn method_reader<'a, R: Read + 'a>(
    mut source: R,
    method: u16,
    flags: u16,
    packed: u64,
    size: u64,
    mut model_work: PpmdZipWork<'a>,
) -> Result<Box<dyn Read + 'a>, DecodeError> {
    const MEMORY: u64 = 128 << 20;
    let reader: Box<dyn Read + 'a> = match method {
        0 => Box::new(source),
        1..=6 | 10 => Box::new(
            LegacyZipReader::new(source, method, flags, packed, size, move || {
                model_work.control.check().map_err(io::Error::other)
            })
            .map_err(decoder_error)?,
        ),
        8 => Box::new(DeflateReader::new(source, packed)),
        9 => Box::new(DeflateReader::new_deflate64(source, packed)),
        12 => Box::new(Bzip2Reader::new(source, packed, size, MEMORY).map_err(decoder_error)?),
        14 => {
            // The local span and any descriptor already agree with the central
            // sizes. Bit 1 determines the termination rule for this exact span.
            let mut header = [0; 9];
            if packed < header.len() as u64 {
                return Err(DecodeError::Integrity);
            }
            source.read_exact(&mut header[..4]).map_err(read_error)?;
            if u16::from_le_bytes([header[2], header[3]]) != 5 {
                return Err(DecodeError::Unsupported);
            }
            source.read_exact(&mut header[4..]).map_err(read_error)?;
            Box::new(
                LzmaReader::new_with_end_marker(
                    source,
                    packed - 9,
                    size,
                    &header[4..],
                    MEMORY,
                    flags & 2 != 0,
                )
                .map_err(decoder_error)?,
            )
        }
        20 | 93 => Box::new(ZstdReader::new(source, packed, MEMORY).map_err(decoder_error)?),
        94 => Box::new(
            crate::mp3::Reader::new(source, packed, size, model_work.control, move |work| {
                model_work.reserve_initialization(work)
            })
            .map_err(decoder_error)?,
        ),
        95 => Box::new(XzReader::new(source, packed, MEMORY).map_err(decoder_error)?),
        96 => Box::new(crate::jpeg::Reader::new(
            source,
            packed,
            model_work.control,
            move |work| model_work.reserve_initialization(work),
        )),
        97 => Box::new(crate::wavpack::WavPackReader::new(
            source,
            packed,
            size,
            model_work.control,
        )),
        98 => Box::new(
            PpmdIReader::new(source, packed, size, 256 << 20, model_work).map_err(decoder_error)?,
        ),
        _ => return Err(DecodeError::Unsupported),
    };
    Ok(Box::new(DecoderRead(reader)))
}

struct PpmdZipWork<'a> {
    control: &'a Cancellation,
    left: &'a Cell<u64>,
}
impl PpmdWork for PpmdZipWork<'_> {
    fn checkpoint(&mut self) -> io::Result<()> {
        self.control.check().map_err(io::Error::other)
    }
    fn reserve_initialization(&mut self, bytes: u64) -> io::Result<()> {
        self.checkpoint()?;
        let remaining = self
            .left
            .get()
            .checked_sub(bytes)
            .ok_or_else(|| io::Error::other(ScanError::Limit))?;
        self.left.set(remaining);
        Ok(())
    }
}
struct DecoderRead<'a>(Box<dyn Read + 'a>);
impl Read for DecoderRead<'_> {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        self.0
            .read(bytes)
            .map_err(|error| io::Error::other(decoder_error(error)))
    }
}
fn decoder_error(error: io::Error) -> DecodeError {
    match error.kind() {
        io::ErrorKind::OutOfMemory => DecodeError::Limit,
        io::ErrorKind::Unsupported => DecodeError::Unsupported,
        _ => read_error(error),
    }
}

/// Validated physical local-header/payload/descriptor span, reusable by rewrite.
pub(crate) struct LocalRecord {
    pub data_start: u64,
    pub data_end: u64,
    pub end: u64,
    pub extra: Vec<u8>,
    modified_time: u16,
}
pub(super) fn n16(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([bytes[at], bytes[at + 1]])
}
pub(super) fn n32(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().expect("bounded ZIP field"))
}
fn n64(bytes: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(bytes[at..at + 8].try_into().expect("bounded ZIP field"))
}
fn read_at(
    source: &mut dyn ReadSource,
    at: u64,
    bytes: &mut [u8],
    boundary: u64,
) -> Result<(), DecodeError> {
    if at
        .checked_add(bytes.len() as u64)
        .is_none_or(|end| end > boundary)
    {
        return Err(DecodeError::Integrity);
    }
    source.seek(SeekFrom::Start(at)).map_err(read_error)?;
    source.read_exact(bytes).map_err(read_error)
}
pub(crate) fn local_record(
    source: &mut dyn ReadSource,
    central: &record::Record,
    effective_name: &[u8],
    boundary: u64,
    control: &Cancellation,
) -> Result<LocalRecord, DecodeError> {
    check(control)?;
    let mut fixed = [0; 30];
    read_at(source, central.local_offset, &mut fixed, boundary)?;
    if &fixed[..4] != b"PK\x03\x04"
        || n16(&fixed, 6) != central.flags
        || n16(&fixed, 8) != central.method
        || usize::from(n16(&fixed, 26)) != central.name.len()
    {
        return Err(DecodeError::Integrity);
    }
    let extra_len = usize::from(n16(&fixed, 28));
    let header_end = central
        .local_offset
        .checked_add(30)
        .and_then(|at| at.checked_add(central.name.len() as u64))
        .and_then(|at| at.checked_add(extra_len as u64))
        .ok_or(DecodeError::Integrity)?;
    if header_end > boundary {
        return Err(DecodeError::Integrity);
    }
    let mut variable = vec![0; central.name.len() + extra_len];
    read_at(source, central.local_offset + 30, &mut variable, boundary)?;
    if variable[..central.name.len()] != central.name {
        return Err(DecodeError::Integrity);
    }
    let extra = variable.split_off(central.name.len());
    let mut packed = u64::from(n32(&fixed, 18));
    let mut unpacked = u64::from(n32(&fixed, 22));
    let local_wide = packed == u64::from(u32::MAX) || unpacked == u64::from(u32::MAX);
    let mut zip64 = None;
    for field in ExtraFields::new(&extra) {
        let (id, bytes) = field.map_err(scan_error)?;
        if id == 1 && zip64.replace(bytes).is_some() {
            return Err(DecodeError::Integrity);
        }
    }
    if local_wide {
        let values = zip64.ok_or(DecodeError::Integrity)?;
        let mut at = 0;
        if unpacked == u64::from(u32::MAX) {
            if values.len() < at + 8 {
                return Err(DecodeError::Integrity);
            }
            unpacked = n64(values, at);
            at += 8;
        }
        if packed == u64::from(u32::MAX) {
            if values.len() < at + 8 {
                return Err(DecodeError::Integrity);
            }
            packed = n64(values, at);
        }
    }
    let local_profile =
        aes::profile(ExtraFields::new(&extra)).map_err(|_| DecodeError::Integrity)?;
    let central_profile =
        aes::profile(ExtraFields::new(&central.extra)).map_err(|_| DecodeError::Integrity)?;
    if central.encrypted() && central.method == 99 && local_profile != central_profile {
        return Err(DecodeError::Integrity);
    }
    if let Some(name) = crate::names::unicode_path(&central.name, central.utf8(), &extra)
        .map_err(|_| DecodeError::Integrity)?
        && name.as_bytes() != effective_name
    {
        return Err(DecodeError::Integrity);
    }
    let descriptor = central.flags & 8 != 0;
    let crc = n32(&fixed, 14);
    if (!descriptor
        && (crc != central.crc || packed != central.packed_size || unpacked != central.size))
        || (descriptor
            && ((crc != 0 && crc != central.crc)
                || (packed != 0 && packed != central.packed_size)
                || (unpacked != 0 && unpacked != central.size)))
    {
        return Err(DecodeError::Integrity);
    }
    let data_end = header_end
        .checked_add(central.packed_size)
        .ok_or(DecodeError::Integrity)?;
    if data_end > boundary {
        return Err(DecodeError::Integrity);
    }
    let end = if descriptor {
        let wide = local_wide
            || central.central_wide_sizes
            || central.size >= u64::from(u32::MAX)
            || central.packed_size >= u64::from(u32::MAX);
        verify_descriptor(source, data_end, boundary, wide, central)?
    } else {
        data_end
    };
    check(control)?;
    Ok(LocalRecord {
        data_start: header_end,
        data_end,
        end,
        extra,
        modified_time: n16(&fixed, 10),
    })
}
fn verify_descriptor(
    source: &mut dyn ReadSource,
    at: u64,
    boundary: u64,
    wide: bool,
    central: &record::Record,
) -> Result<u64, DecodeError> {
    let size = if wide { 20 } else { 12 };
    let mut bytes = [0u8; 24];
    read_at(source, at, &mut bytes[..size], boundary)?;
    let matches = |bytes: &[u8]| {
        let (packed, unpacked) = if wide {
            (n64(bytes, 4), n64(bytes, 12))
        } else {
            (u64::from(n32(bytes, 4)), u64::from(n32(bytes, 8)))
        };
        n32(bytes, 0) == central.crc && packed == central.packed_size && unpacked == central.size
    };
    // CRC can equal the optional signature, so the unsigned form has priority.
    if matches(&bytes[..size]) {
        return Ok(at + size as u64);
    }
    if bytes[..4] != *b"PK\x07\x08" {
        return Err(DecodeError::Integrity);
    }
    read_at(source, at, &mut bytes[..size + 4], boundary)?;
    if matches(&bytes[4..size + 4]) {
        Ok(at + size as u64 + 4)
    } else {
        Err(DecodeError::Integrity)
    }
}
fn read_to_sink(
    input: &mut dyn Read,
    buffer: &mut [u8],
    size: u64,
    crc: Option<u32>,
    sink: &mut dyn DecodedSink,
    control: &Cancellation,
) -> Result<(), DecodeError> {
    let mut checksum = Crc32::new();
    let mut actual = 0u64;
    loop {
        check(control)?;
        let count = input.read(buffer).map_err(read_error)?;
        if count == 0 {
            break;
        }
        actual = actual.checked_add(count as u64).ok_or(DecodeError::Limit)?;
        if actual > size {
            return Err(DecodeError::Integrity);
        }
        if crc.is_some() {
            checksum.update(&buffer[..count]);
        }
        sink.write_chunk(&buffer[..count])?;
    }
    if actual != size || crc.is_some_and(|expected| checksum.checksum() != expected) {
        return Err(DecodeError::Integrity);
    }
    check(control)
}
fn check(control: &Cancellation) -> Result<(), DecodeError> {
    control.check().map_err(|_| DecodeError::Cancelled)
}
fn scan_error(error: ScanError) -> DecodeError {
    match error {
        ScanError::Cancelled => DecodeError::Cancelled,
        ScanError::Limit => DecodeError::Limit,
        ScanError::Io | ScanError::SourceChanged => DecodeError::SourceIo,
        _ => DecodeError::Integrity,
    }
}
pub(super) fn read_error(error: io::Error) -> DecodeError {
    if let Some(value) = error
        .get_ref()
        .and_then(|error| error.downcast_ref::<DecodeError>())
    {
        return *value;
    }
    if let Some(value) = error
        .get_ref()
        .and_then(|error| error.downcast_ref::<ScanError>())
    {
        return scan_error(*value);
    }
    if matches!(
        error.kind(),
        io::ErrorKind::InvalidData | io::ErrorKind::UnexpectedEof
    ) {
        DecodeError::Integrity
    } else {
        DecodeError::SourceIo
    }
}

#[cfg(test)]
#[path = "payload_aes_tests.rs"]
mod aes_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use xdzip_codec_api::{MetadataCodec, ScanLimits};
    #[test]
    fn method_errors_never_reclassify_or_retry_terminal_host_failures() {
        struct Fault {
            calls: Rc<Cell<usize>>,
            kind: io::ErrorKind,
            typed: Option<ScanError>,
        }
        impl Read for Fault {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                self.calls.set(self.calls.get() + 1);
                assert_eq!(self.calls.get(), 1, "terminal source was retried");
                Err(if let Some(value) = self.typed {
                    io::Error::new(self.kind, value)
                } else {
                    io::Error::new(self.kind, "host source fault")
                })
            }
        }
        impl Seek for Fault {
            fn seek(&mut self, _: SeekFrom) -> io::Result<u64> {
                Err(io::ErrorKind::Unsupported.into())
            }
        }
        impl ReadSource for Fault {}
        let control = Cancellation::default();
        for method in [0, 8, 9, 12, 14, 95] {
            for (kind, typed, expected) in [
                (io::ErrorKind::Unsupported, None, DecodeError::SourceIo),
                (io::ErrorKind::OutOfMemory, None, DecodeError::SourceIo),
                (
                    io::ErrorKind::Interrupted,
                    Some(ScanError::Cancelled),
                    DecodeError::Cancelled,
                ),
                (
                    io::ErrorKind::Interrupted,
                    Some(ScanError::Limit),
                    DecodeError::Limit,
                ),
            ] {
                let calls = Rc::new(Cell::new(0));
                let mut source = Fault {
                    calls: calls.clone(),
                    kind,
                    typed,
                };
                let input = Input {
                    source: &mut source,
                    control: &control,
                    remaining: Rc::new(Cell::new(1024)),
                };
                let control = Cancellation::default();
                let work = PpmdZipWork {
                    control: &control,
                    left: &Cell::new(ZIP_MODEL_WORK),
                };
                let error = match method_reader(input, method, 2, 100, 144, work) {
                    Err(error) => error,
                    Ok(mut reader) => read_error(reader.read(&mut [0; 32]).unwrap_err()),
                };
                assert_eq!(error, expected, "method {method}");
                assert_eq!(calls.get(), 1);
            }
        }
        assert!(matches!(
            method_reader(
                Cursor::new([9, 4, 4, 0]),
                14,
                8,
                9,
                0,
                PpmdZipWork {
                    control: &Cancellation::default(),
                    left: &Cell::new(ZIP_MODEL_WORK),
                }
            ),
            Err(DecodeError::Unsupported)
        ));
    }
    struct Memory(Vec<u8>);
    impl DecodedSink for Memory {
        fn write_chunk(&mut self, bytes: &[u8]) -> Result<(), DecodeError> {
            self.0.extend_from_slice(bytes);
            Ok(())
        }
    }
    fn fixture(name: &str) -> Vec<u8> {
        std::fs::read(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../tests/fixtures/extract")
                .join(format!("{name}.zip")),
        )
        .unwrap()
    }
    #[test]
    fn selected_payload_keeps_original_noncontiguous_physical_ids() {
        let bytes = include_bytes!("../../../tests/fixtures/zip/normal.zip");
        let control = Cancellation::default();
        let rows = ZipCodec
            .scan(&mut Cursor::new(bytes), &control, ScanLimits::default())
            .unwrap();
        let mut source = Cursor::new(bytes);
        let selected = [rows[1].clone(), rows[3].clone()];
        let mut decoder = ZipCodec
            .open_selected_payload(&mut source, &selected, &control)
            .unwrap();
        for entry in &selected {
            let mut actual = Memory(Vec::new());
            decoder.decode(entry, &mut actual, &control).unwrap();
            let mut full_source = Cursor::new(bytes);
            let mut full = ZipCodec
                .open_payload(&mut full_source, &rows, &control)
                .unwrap();
            let mut expected = Memory(Vec::new());
            full.decode(entry, &mut expected, &control).unwrap();
            assert_eq!(actual.0, expected.0);
            assert!(!actual.0.is_empty());
        }
        let mut missing = Memory(Vec::new());
        assert_eq!(
            decoder.decode(&rows[2], &mut missing, &control),
            Err(DecodeError::Integrity)
        );
    }
    fn set16(bytes: &mut [u8], at: usize, value: u16) {
        bytes[at..at + 2].copy_from_slice(&value.to_le_bytes());
    }
    fn set32(bytes: &mut [u8], at: usize, value: u32) {
        bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }
    fn owned_pair(duplicate_names: bool) -> (Vec<u8>, record::Directory) {
        let first: &[u8] = if duplicate_names {
            b"same.txt"
        } else {
            b"first.txt"
        };
        let second: &[u8] = if duplicate_names {
            b"same.txt"
        } else {
            b"second.txt"
        };
        let bytes = crate::legacy_fixture::zip(&[(first, 0, &[]), (second, 0, &[])]);
        let directory = record::read_directory(
            &mut Cursor::new(&bytes),
            &Default::default(),
            Default::default(),
        )
        .unwrap();
        (bytes, directory)
    }
    #[test]
    fn stored_crc_cannot_authorize_payload_overlapping_the_next_local_record() {
        let (mut bytes, directory) = owned_pair(false);
        let first = &directory.records[0];
        let start = first.local_offset as usize + 30 + first.name.len();
        let end = directory.central_offset as usize;
        let size = (end - start) as u32;
        let crc = crate::legacy_fixture::crc(&bytes[start..end]);
        for at in [
            first.local_offset as usize + 14,
            first.central_offset as usize + 16,
        ] {
            set32(&mut bytes, at, crc);
            set32(&mut bytes, at + 4, size);
            set32(&mut bytes, at + 8, size);
        }
        let control = Cancellation::default();
        let mut source = Cursor::new(bytes);
        let rows = ZipCodec
            .scan(&mut source, &control, Default::default())
            .unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].size, u64::from(size));
        {
            let mut reader = ZipCodec
                .open_indexed_check(&mut source, rows.len(), &control)
                .unwrap();
            let mut sink = Memory(Vec::new());
            // The overlapping second header lies outside this one-record page.
            assert_eq!(
                reader
                    .page(&rows[..1])
                    .unwrap()
                    .decode(&rows[0], &mut sink, &control),
                Err(DecodeError::Integrity)
            );
            assert!(sink.0.is_empty());
        }
        let mut decoder = ZipCodec.open_payload(&mut source, &rows, &control).unwrap();
        let mut output = Memory(Vec::new());
        assert_eq!(
            decoder.decode(&rows[0], &mut output, &control),
            Err(DecodeError::Integrity)
        );
        assert!(output.0.is_empty());
    }
    #[test]
    fn descriptor_cannot_reuse_the_next_local_header_as_matching_fields() {
        let (mut bytes, directory) = owned_pair(false);
        let first = &directory.records[0];
        let second = &directory.records[1];
        // An owned CRC preimage generated independently with Python zlib. Its
        // checksum equals the local-header signature, allowing the next header
        // to look like a complete unsigned descriptor to an unbounded reader.
        let body = b"owned descriptor!\xFD\xE4\x84\x30";
        assert_eq!(body.len(), crate::legacy_fixture::CONTENT.len());
        assert_eq!(crate::legacy_fixture::crc(body), 0x04034b50);
        let start = first.local_offset as usize + 30 + first.name.len();
        bytes[start..start + body.len()].copy_from_slice(body);
        set16(&mut bytes, first.local_offset as usize + 6, 8);
        for at in [14, 18, 22] {
            set32(&mut bytes, first.local_offset as usize + at, 0);
        }
        set16(&mut bytes, first.central_offset as usize + 8, 8);
        set32(&mut bytes, first.central_offset as usize + 16, 0x04034b50);
        // Version and unsupported method 21 occupy exactly the two size fields
        // of that forged descriptor. Metadata may browse unsupported methods.
        set16(
            &mut bytes,
            second.local_offset as usize + 4,
            body.len() as u16,
        );
        set16(
            &mut bytes,
            second.local_offset as usize + 8,
            body.len() as u16,
        );
        set16(
            &mut bytes,
            second.central_offset as usize + 6,
            body.len() as u16,
        );
        set16(
            &mut bytes,
            second.central_offset as usize + 10,
            body.len() as u16,
        );
        let at = second.local_offset as usize;
        assert_eq!(
            (n32(&bytes, at), n32(&bytes, at + 4), n32(&bytes, at + 8)),
            (0x04034b50, body.len() as u32, body.len() as u32)
        );
        let control = Cancellation::default();
        let mut source = Cursor::new(bytes);
        let rows = ZipCodec
            .scan(&mut source, &control, Default::default())
            .unwrap();
        let mut decoder = ZipCodec.open_payload(&mut source, &rows, &control).unwrap();
        let mut output = Memory(Vec::new());
        assert_eq!(
            decoder.decode(&rows[0], &mut output, &control),
            Err(DecodeError::Integrity)
        );
        assert!(output.0.is_empty());
    }
    #[test]
    fn distinct_duplicate_names_decode_even_when_central_and_physical_orders_differ() {
        let (mut bytes, directory) = owned_pair(true);
        let mut expected = Vec::new();
        for (index, record) in directory.records.iter().enumerate() {
            let start = record.local_offset as usize + 30 + record.name.len();
            bytes[start] = b'A' + index as u8;
            let content = bytes[start..start + record.size as usize].to_vec();
            let crc = crate::legacy_fixture::crc(&content);
            set32(&mut bytes, record.local_offset as usize + 14, crc);
            set32(&mut bytes, record.central_offset as usize + 16, crc);
            expected.push(content);
        }
        let first = directory.records[0].central_offset as usize;
        let second = directory.records[1].central_offset as usize;
        let end = (directory.central_offset + directory.central_size) as usize;
        let first_record = bytes[first..second].to_vec();
        let second_record = bytes[second..end].to_vec();
        bytes[first..first + second_record.len()].copy_from_slice(&second_record);
        bytes[first + second_record.len()..end].copy_from_slice(&first_record);
        expected.reverse();
        let control = Cancellation::default();
        let mut source = Cursor::new(bytes);
        let rows = ZipCodec
            .scan(&mut source, &control, Default::default())
            .unwrap();
        assert_eq!(rows[0].raw_name, rows[1].raw_name);
        assert_ne!(rows[0].id, rows[1].id);
        {
            let mut reader = ZipCodec
                .open_indexed_check(&mut source, rows.len(), &control)
                .unwrap();
            assert!(matches!(
                reader.page(&rows[1..]),
                Err(DecodeError::Integrity)
            ));
            for (entry, content) in rows.iter().zip(&expected) {
                let mut sink = Memory(Vec::new());
                reader
                    .page(std::slice::from_ref(entry))
                    .unwrap()
                    .decode(entry, &mut sink, &control)
                    .unwrap();
                assert_eq!(&sink.0, content);
            }
            assert!(matches!(
                reader.page(&rows[..1]),
                Err(DecodeError::Integrity)
            ));
        }
        let mut decoder = ZipCodec.open_payload(&mut source, &rows, &control).unwrap();
        for (entry, expected) in rows.iter().zip(expected) {
            let mut output = Memory(Vec::new());
            decoder.decode(entry, &mut output, &control).unwrap();
            assert_eq!(output.0, expected);
        }
    }
    #[test]
    fn duplicate_or_out_of_range_local_offsets_never_open_a_payload_reader() {
        for outside in [None, Some(0), Some(1)] {
            let (mut bytes, directory) = owned_pair(true);
            let control = Cancellation::default();
            let snapshot = ZipCodec
                .scan(&mut Cursor::new(&bytes), &control, Default::default())
                .unwrap();
            let offset = outside.map_or(directory.records[0].local_offset, |extra| {
                directory.central_offset + extra
            });
            set32(
                &mut bytes,
                directory.records[1].central_offset as usize + 42,
                offset as u32,
            );
            assert!(matches!(
                ZipCodec.open_indexed_check(&mut Cursor::new(&bytes), snapshot.len(), &control),
                Err(DecodeError::Integrity)
            ));
            assert!(matches!(
                ZipCodec.open_payload(&mut Cursor::new(bytes), &snapshot, &control),
                Err(DecodeError::Integrity)
            ));
        }
    }
    #[test]
    fn actual_store_deflate_and_both_descriptor_widths_decode_the_same_bytes() {
        let expected = "xdzip 实际解压\n".as_bytes().repeat(100);
        for name in ["stored", "deflate", "descriptor", "descriptor64"] {
            let control = Cancellation::default();
            let mut source = Cursor::new(fixture(name));
            let rows = ZipCodec
                .scan(&mut source, &control, ScanLimits::default())
                .unwrap();
            let mut decoder = ZipCodec.open_payload(&mut source, &rows, &control).unwrap();
            let mut output = Memory(Vec::new());
            decoder
                .decode(&rows[0], &mut output, &control)
                .unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(output.0, expected, "{name}");
        }
    }
    #[test]
    fn sfx_payload_offsets_are_absolute_after_directory_relocation() {
        let expected = "xdzip 实际解压\n".as_bytes().repeat(100);
        for name in ["stored", "deflate", "descriptor", "descriptor64"] {
            let mut bytes = b"MZ owned SFX test prefix\0".to_vec();
            bytes.extend_from_slice(&fixture(name));
            let control = Cancellation::default();
            let mut source = Cursor::new(bytes);
            let rows = ZipCodec
                .scan(&mut source, &control, ScanLimits::default())
                .unwrap();
            let mut decoder = ZipCodec.open_payload(&mut source, &rows, &control).unwrap();
            let mut output = Memory(Vec::new());
            decoder.decode(&rows[0], &mut output, &control).unwrap();
            assert_eq!(output.0, expected, "{name}");
        }
    }
    #[test]
    fn bad_crc_header_descriptor_no_end_and_trailing_data_never_verify() {
        for name in [
            "crc_bad",
            "header_bad",
            "descriptor_bad",
            "descriptor64_bad",
            "no_end",
            "trailing",
        ] {
            let control = Cancellation::default();
            let mut source = Cursor::new(fixture(name));
            let rows = ZipCodec
                .scan(&mut source, &control, ScanLimits::default())
                .unwrap();
            let mut decoder = ZipCodec.open_payload(&mut source, &rows, &control).unwrap();
            assert_eq!(
                decoder.decode(&rows[0], &mut Memory(Vec::new()), &control),
                Err(DecodeError::Integrity),
                "{name}"
            );
        }
    }
    #[test]
    fn changed_central_snapshot_and_cancellation_are_rejected() {
        let control = Cancellation::default();
        let mut source = Cursor::new(fixture("stored"));
        let mut rows = ZipCodec
            .scan(&mut source, &control, ScanLimits::default())
            .unwrap();
        rows[0].size += 1;
        assert!(matches!(
            ZipCodec.open_payload(&mut source, &rows, &control),
            Err(DecodeError::Integrity)
        ));
        control.cancel();
        assert!(matches!(
            ZipCodec.open_payload(&mut source, &rows, &control),
            Err(DecodeError::Cancelled)
        ));
    }
}
