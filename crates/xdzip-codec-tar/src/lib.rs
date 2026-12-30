//! Bounded TAR scanning and GZIP composition. Codecs never receive filesystem paths.
mod delivery;
mod hardlink;
mod record;
mod rewrite;
mod sparse;
mod writer;
use std::io::{Read, SeekFrom};
use std::{cell::Cell, rc::Rc};
use xdzip_codec_api::payload::{DecodeError, DecodedSink, PayloadCodec, PayloadReader};
use xdzip_codec_api::{
    Cancellation, Entry, Format, MetadataCodec, ReadSource, ScanError, ScanLimits,
};
use xdzip_codec_stream::controlled::ControlledStream as Stream;
pub use xdzip_codec_stream::controlled::Filter;
use xdzip_domain::identity::EntryId;

/// TAR container, optionally behind one admitted sequential filter.
pub struct TarCodec {
    /// Outer filter; creation and rewrite remain independently admitted.
    pub filter: Filter,
}
const EXTENSION_LIMIT: u64 = 64 * 1024;
const STREAM_LIMIT: u64 = 24 * 1024 * 1024 * 1024;

/// Recognize a nonempty TAR header before selecting a compressed container.
/// A damaged ustar header remains TAR so a later failure cannot downgrade it.
pub fn recognizes_header(bytes: &[u8]) -> bool {
    bytes.get(257..262) == Some(b"ustar")
        || <&[u8; 512]>::try_from(bytes).is_ok_and(|block| {
            block.iter().any(|b| *b != 0) && record::Record(block).validate().is_ok()
        })
}
/// Check the fixed GZIP comment emitted for an empty rewritten TAR.
/// Call only after validating a stream containing exactly two zero TAR blocks.
pub fn has_empty_gzip_marker(
    source: &mut dyn ReadSource,
    control: &Cancellation,
) -> Result<bool, ScanError> {
    use xdzip_compression::EMPTY_TAR_GZIP_HEADER;
    control.check()?;
    source
        .seek(SeekFrom::Start(0))
        .map_err(|error| ScanError::from_source_error(&error))?;
    let mut prefix = [0; EMPTY_TAR_GZIP_HEADER.len()];
    match source.read_exact(&mut prefix) {
        Ok(()) => Ok(prefix == EMPTY_TAR_GZIP_HEADER),
        Err(error) if error.kind() == std::io::ErrorKind::UnexpectedEof => Ok(false),
        Err(error) => Err(ScanError::from_source_error(&error)),
    }
}

impl TarCodec {
    /// Select the TAR reader for an already identified format.
    pub fn for_format(format: Format) -> Option<Self> {
        let filter = match format {
            Format::Tar => Filter::Identity,
            Format::TarGzip => Filter::Gzip,
            Format::TarBzip2 => Filter::Bzip2,
            Format::TarLzma => Filter::Lzma,
            Format::TarLzip => Filter::Lzip,
            Format::TarXz => Filter::Xz,
            Format::TarLz4 => Filter::Lz4,
            Format::TarZstd => Filter::Zstd,
            Format::TarCompress => Filter::Compress,
            Format::TarBrotli => Filter::Brotli,
            _ => return None,
        };
        Some(Self { filter })
    }

    /// Container capability for this specific filter.
    pub const fn format(&self) -> Format {
        match self.filter {
            Filter::Identity => Format::Tar,
            Filter::Gzip => Format::TarGzip,
            Filter::Bzip2 => Format::TarBzip2,
            Filter::Lzma => Format::TarLzma,
            Filter::Lzip => Format::TarLzip,
            Filter::Xz => Format::TarXz,
            Filter::Lz4 => Format::TarLz4,
            Filter::Zstd => Format::TarZstd,
            Filter::Compress => Format::TarCompress,
            Filter::Brotli => Format::TarBrotli,
        }
    }

    fn stream<'a>(
        &self,
        source: &'a mut dyn ReadSource,
        control: &'a Cancellation,
        limit: u64,
    ) -> Result<Stream<'a>, ScanError> {
        Stream::new(source, control, self.filter, limit, limit)
    }
    fn inspect(
        &self,
        source: &mut dyn ReadSource,
        control: &Cancellation,
        limits: ScanLimits,
    ) -> Result<(Vec<Entry>, Vec<PayloadLocation>), ScanError> {
        self.inspect_metered(source, control, limits, None)
    }
    fn inspect_metered(
        &self,
        source: &mut dyn ReadSource,
        control: &Cancellation,
        limits: ScanLimits,
        budget: Option<Rc<Cell<u64>>>,
    ) -> Result<(Vec<Entry>, Vec<PayloadLocation>), ScanError> {
        let encoding = source.filename_encoding();
        let mut stream = self.stream(source, control, limits.read_bytes)?;
        if let Some(budget) = budget {
            stream = stream.with_output_budget(budget);
        }
        let result = scan(&mut stream, self.format(), limits, encoding);
        stream.failure().map_or(result, Err)
    }
    /// For top-level browsing only. Keep the legacy scanner and its archive-wide
    /// name resolution for ordinary inputs. Once the in-memory entry limit is
    /// crossed, stream plain UTF-8 records to a private, unpublished index.
    pub fn scan_for_browse(
        &self,
        source: &mut dyn ReadSource,
        control: &Cancellation,
        limits: ScanLimits,
        emit: &mut dyn FnMut(Entry) -> Result<(), ScanError>,
    ) -> Result<Vec<Entry>, ScanError> {
        let encoding = source.filename_encoding();
        let mut stream = self.stream(source, control, limits.read_bytes)?;
        let result = scan_records(
            &mut stream,
            self.format(),
            limits,
            encoding,
            Some(emit),
            None,
        );
        stream.failure().map_or(result, Err).map(|(rows, _)| rows)
    }

    /// Scan nested TAR content against an additional aggregate decoded-work budget.
    pub fn scan_with_budget(
        &self,
        source: &mut dyn ReadSource,
        control: &Cancellation,
        limits: ScanLimits,
        budget: Rc<Cell<u64>>,
    ) -> Result<Vec<Entry>, ScanError> {
        self.inspect_metered(source, control, limits, Some(budget))
            .map(|(rows, _)| rows)
    }
    /// Index an immutable, metered input once and retain its verified offsets for delivery.
    /// Callers must keep the underlying bytes unchanged for the reader's lifetime.
    pub fn index_immutable_payload<'a>(
        &self,
        source: &'a mut dyn ReadSource,
        control: &'a Cancellation,
        limits: ScanLimits,
    ) -> Result<(Vec<Entry>, Box<dyn PayloadReader + 'a>), ScanError> {
        let (rows, offsets) = self.inspect(source, control, limits)?;
        let reader = Reader::open(
            delivery::Source::Borrowed(source),
            self.filter,
            control,
            rows.clone(),
            offsets,
            None,
        )?;
        Ok((rows, Box::new(reader)))
    }

    fn verified_payload(
        &self,
        source: &mut dyn ReadSource,
        snapshot: &[Entry],
        control: &Cancellation,
        budget: Option<Rc<Cell<u64>>>,
    ) -> Result<(Vec<Entry>, Vec<PayloadLocation>), DecodeError> {
        let limits = ScanLimits {
            read_bytes: STREAM_LIMIT,
            ..ScanLimits::default()
        };
        let (rows, offsets) = self
            .inspect_metered(source, control, limits, budget)
            .map_err(decode_error)?;
        if rows.as_slice() != snapshot {
            return Err(DecodeError::Integrity);
        }
        Ok((rows, offsets))
    }

    /// Revalidate the TAR index for a selected preview without reading unrelated plain
    /// payloads. Compressed TAR shares one decoded-byte quota across revalidation and delivery.
    pub fn open_preview_payload<'a>(
        &self,
        source: &'a mut dyn ReadSource,
        snapshot: &[Entry],
        control: &'a Cancellation,
        work: Rc<Cell<u64>>,
    ) -> Result<Box<dyn PayloadReader + 'a>, DecodeError> {
        if matches!(self.filter, Filter::Identity) {
            let encoding = source.filename_encoding();
            let mut input = PlainInput::new(source, control).map_err(decode_error)?;
            let (rows, offsets) = scan(&mut input, Format::Tar, ScanLimits::default(), encoding)
                .map_err(|error| decode_error(input.failure.unwrap_or(error)))?;
            if rows != snapshot {
                return Err(DecodeError::Integrity);
            }
            return Ok(Box::new(PlainPayload {
                input,
                rows,
                offsets,
            }));
        }
        let (rows, offsets) =
            self.verified_payload(source, snapshot, control, Some(work.clone()))?;
        Ok(Box::new(
            Reader::open(
                delivery::Source::Borrowed(source),
                self.filter,
                control,
                rows,
                offsets,
                Some(work),
            )
            .map_err(decode_error)?,
        ))
    }
    /// Own a restricted inner source and share separate preparation/delivery quotas.
    pub fn open_payload_owned<'a>(
        &self,
        source: Box<dyn ReadSource + 'a>,
        snapshot: &[Entry],
        control: &'a Cancellation,
        preparation: Rc<Cell<u64>>,
        delivery: Rc<Cell<u64>>,
    ) -> Result<Box<dyn PayloadReader + 'a>, DecodeError> {
        let (rows, reader) = self.index_payload_owned(source, control, preparation, delivery)?;
        if rows.as_slice() != snapshot {
            return Err(DecodeError::Integrity);
        }
        Ok(reader)
    }
    /// Scan and retain an owned nested reader; the parent validates its combined snapshot.
    pub fn index_payload_owned<'a>(
        &self,
        mut source: Box<dyn ReadSource + 'a>,
        control: &'a Cancellation,
        preparation: Rc<Cell<u64>>,
        delivery: Rc<Cell<u64>>,
    ) -> Result<(Vec<Entry>, Box<dyn PayloadReader + 'a>), DecodeError> {
        let limits = ScanLimits {
            read_bytes: STREAM_LIMIT,
            ..ScanLimits::default()
        };
        let (rows, offsets) = self
            .inspect_metered(source.as_mut(), control, limits, Some(preparation))
            .map_err(decode_error)?;
        let reader = Reader::open(
            delivery::Source::Owned(source),
            self.filter,
            control,
            rows.clone(),
            offsets,
            Some(delivery),
        )
        .map_err(decode_error)?;
        Ok((rows, Box::new(reader)))
    }
}
fn skip(stream: &mut Stream<'_>, mut count: u64) -> Result<(), ScanError> {
    let mut bytes = [0; 64 * 1024];
    while count != 0 {
        let take = count.min(bytes.len() as u64) as usize;
        stream
            .read_exact(&mut bytes[..take])
            .map_err(|_| ScanError::Invalid)?;
        count -= take as u64;
    }
    Ok(())
}

trait ScanInput: Read {
    fn scan_control(&self) -> &Cancellation;
    fn scan_position(&self) -> u64;
    fn skip_bytes(&mut self, count: u64) -> Result<(), ScanError>;
}

struct PayloadLocation {
    offset: u64,
    sparse: Option<Vec<sparse::Extent>>,
    referent: Option<usize>,
}

impl ScanInput for Stream<'_> {
    fn scan_control(&self) -> &Cancellation {
        self.control()
    }
    fn scan_position(&self) -> u64 {
        self.position()
    }
    fn skip_bytes(&mut self, count: u64) -> Result<(), ScanError> {
        skip(self, count)
    }
}

struct PlainInput<'a> {
    source: &'a mut dyn ReadSource,
    control: &'a Cancellation,
    length: u64,
    position: u64,
    failure: Option<ScanError>,
}

impl<'a> PlainInput<'a> {
    fn new(source: &'a mut dyn ReadSource, control: &'a Cancellation) -> Result<Self, ScanError> {
        use std::io::SeekFrom;
        let length = source
            .seek(SeekFrom::End(0))
            .map_err(|error| ScanError::from_source_error(&error))?;
        source
            .seek(SeekFrom::Start(0))
            .map_err(|error| ScanError::from_source_error(&error))?;
        Ok(Self {
            source,
            control,
            length,
            position: 0,
            failure: None,
        })
    }

    fn seek_to(&mut self, position: u64) -> Result<(), ScanError> {
        self.control.check()?;
        if position > self.length {
            return Err(ScanError::Invalid);
        }
        let actual = self
            .source
            .seek(std::io::SeekFrom::Start(position))
            .map_err(|error| ScanError::from_source_error(&error))?;
        if actual != position {
            return Err(ScanError::Invalid);
        }
        self.position = position;
        Ok(())
    }
}

impl Read for PlainInput<'_> {
    fn read(&mut self, bytes: &mut [u8]) -> std::io::Result<usize> {
        let count = (self.length - self.position).min(bytes.len() as u64) as usize;
        let read = self
            .control
            .check()
            .map_err(std::io::Error::other)
            .and_then(|()| self.source.read(&mut bytes[..count]))
            .inspect_err(|error| self.failure = Some(ScanError::from_source_error(error)))?;
        self.position += read as u64;
        Ok(read)
    }
}

impl ScanInput for PlainInput<'_> {
    fn scan_control(&self) -> &Cancellation {
        self.control
    }
    fn scan_position(&self) -> u64 {
        self.position
    }
    fn skip_bytes(&mut self, count: u64) -> Result<(), ScanError> {
        self.seek_to(self.position.checked_add(count).ok_or(ScanError::Invalid)?)
    }
}
fn padded(size: u64) -> Result<u64, ScanError> {
    size.checked_add(511)
        .map(|n| n & !511)
        .ok_or(ScanError::Limit)
}
// UTC civil conversion keeps the existing display wire shape without guessing a
// timezone for ZIP timestamps. Values outside its representable years stay unknown.
fn display_time(seconds: u64) -> u32 {
    if seconds > 4_354_819_199 {
        return 0;
    }
    let days = (seconds / 86400) as i64 + 719468;
    let era = days / 146097;
    let doe = days - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let month_part = (5 * doy + 2) / 153;
    let day = doy - (153 * month_part + 2) / 5 + 1;
    let month = month_part + if month_part < 10 { 3 } else { -9 };
    let year = year + i64::from(month <= 2);
    if !(1980..=2107).contains(&year) {
        return 0;
    }
    (((year - 1980) as u32) << 25)
        | ((month as u32) << 21)
        | ((day as u32) << 16)
        | (((seconds % 86400 / 3600) as u32) << 11)
        | (((seconds % 3600 / 60) as u32) << 5)
        | ((seconds % 60 / 2) as u32)
}
fn validate_global_comments(mut data: &[u8]) -> Result<(), ScanError> {
    while !data.is_empty() {
        let space = data
            .iter()
            .position(|b| *b == b' ')
            .ok_or(ScanError::Invalid)?;
        if space == 0 || !data[..space].iter().all(u8::is_ascii_digit) {
            return Err(ScanError::Invalid);
        }
        let length = std::str::from_utf8(&data[..space])
            .map_err(|_| ScanError::Invalid)?
            .parse::<usize>()
            .map_err(|_| ScanError::Invalid)?;
        let record = data.get(..length).ok_or(ScanError::Invalid)?;
        let value = record.get(space + 1..).ok_or(ScanError::Invalid)?;
        if value.last() != Some(&b'\n') {
            return Err(ScanError::Invalid);
        }
        let equals = value
            .iter()
            .position(|b| *b == b'=')
            .ok_or(ScanError::Invalid)?;
        if &value[..equals] != b"comment" {
            return Err(ScanError::Unsupported);
        }
        data = &data[length..];
    }
    Ok(())
}
fn scan(
    stream: &mut impl ScanInput,
    format: Format,
    limits: ScanLimits,
    encoding: Option<&'static str>,
) -> Result<(Vec<Entry>, Vec<PayloadLocation>), ScanError> {
    scan_records(stream, format, limits, encoding, None, None)
}

/// Observe only structural evidence up to the first malformed header or short record.
/// This never returns a partial extraction index. TAR has no per-file checksum.
pub fn inspect_prefix(
    source: &mut dyn ReadSource,
    control: &Cancellation,
    limits: ScanLimits,
    observe: &mut dyn FnMut(&Entry, bool),
) -> Result<(), ScanError> {
    let codec = TarCodec {
        filter: Filter::Identity,
    };
    let mut stream = codec.stream(source, control, limits.read_bytes)?;
    let result = scan_records(&mut stream, Format::Tar, limits, None, None, Some(observe));
    stream.failure().map_or(result, Err).map(|_| ())
}

type RecordObserver<'a> = &'a mut dyn FnMut(&Entry, bool);

fn scan_records(
    stream: &mut impl ScanInput,
    format: Format,
    limits: ScanLimits,
    encoding: Option<&'static str>,
    mut sink: Option<&mut dyn FnMut(Entry) -> Result<(), ScanError>>,
    mut observe: Option<RecordObserver<'_>>,
) -> Result<(Vec<Entry>, Vec<PayloadLocation>), ScanError> {
    let mut rows = Vec::new();
    let mut offsets = Vec::new();
    let mut count = 0;
    let mut spilled = false;
    let mut display_bytes = 0;
    let resolution = xdzip_codec_api::names::NameSample::default()
        .finish(false)
        .with_encoding(encoding);
    let expandable = sink.is_some();
    let mut send = |mut row: Entry, allowed: bool| {
        // No per-page charset guessing or partial hard-link graphs.
        if row.link
            || row.details.sparse
            || row.details.hard_link_target.is_some()
            || (encoding.is_none() && std::str::from_utf8(&row.raw_name).is_err())
        {
            return Err(ScanError::Limit);
        }
        resolution.resolve(&mut row, allowed, false, limits, &mut display_bytes)?;
        sink.as_mut().ok_or(ScanError::Limit)?(row)
    };
    let mut names = 0usize;
    let mut legacy = Vec::new();
    let mut next_utf8 = false;
    let mut next_binary = None;
    let mut next_name: Option<Vec<u8>> = None;
    let mut next_link: Option<Vec<u8>> = None;
    let mut next_size = None;
    let mut next_time = None;
    let mut next_special = false;
    let mut sparse_header = sparse::PaxSparse::default();
    let mut sparse_extents_left = sparse::MAX_EXTENTS;
    let mut extensions = 0usize;
    let mut local_extensions = 0usize;
    loop {
        let mut block = [0; 512];
        stream
            .read_exact(&mut block)
            .map_err(|_| ScanError::Invalid)?;
        if block.iter().all(|b| *b == 0) {
            // Require both TAR end blocks and drain the GZIP trailer. Reject concatenated
            // hidden TAR records/nonzero garbage rather than silently showing a partial index.
            if local_extensions != 0 {
                return Err(ScanError::Invalid);
            }
            stream
                .read_exact(&mut block)
                .map_err(|_| ScanError::Invalid)?;
            if block.iter().any(|b| *b != 0) {
                return Err(ScanError::Invalid);
            }
            let mut tail = [0; 64 * 1024];
            loop {
                let n = stream.read(&mut tail).map_err(|_| ScanError::Invalid)?;
                if n == 0 {
                    let mut limits = limits;
                    if expandable && !spilled {
                        let ordinary = ScanLimits::default();
                        if names > ordinary.total_name_bytes {
                            return Err(ScanError::Limit);
                        }
                        limits.display_name_bytes =
                            limits.display_name_bytes.min(ordinary.display_name_bytes);
                    }
                    xdzip_codec_api::names::resolve_with_encoding(
                        &mut rows,
                        &legacy,
                        false,
                        encoding,
                        stream.scan_control(),
                        limits,
                    )?;
                    hardlink::resolve(&mut rows, &mut offsets, stream.scan_control())?;
                    return Ok((rows, offsets));
                }
                if tail[..n].iter().any(|b| *b != 0) {
                    return Err(ScanError::Invalid);
                }
            }
        }
        let header = record::Record(&block);
        header.validate()?;
        let kind = header.kind();
        let size = header.size()?;
        if matches!(kind, b'L' | b'x' | b'g' | b'K') {
            extensions += 1;
            if extensions > 4 || size > EXTENSION_LIMIT {
                return Err(ScanError::Limit);
            }
            let mut data = vec![0; size as usize];
            stream
                .read_exact(&mut data)
                .map_err(|_| ScanError::Invalid)?;
            stream.skip_bytes(padded(size)? - size)?;
            if kind == b'g' {
                // Git archives carry their commit in a global comment. Only this
                // inert annotation is admitted; never ignore global path, size,
                // link, sparse or unknown semantics. No global state is retained.
                validate_global_comments(&data)?;
                continue;
            }
            local_extensions += 1;
            if matches!(kind, b'L' | b'K') {
                if data.is_empty() {
                    return Err(ScanError::Invalid);
                }
                let field = if kind == b'L' {
                    &mut next_name
                } else {
                    &mut next_link
                };
                if field.is_some() {
                    return Err(ScanError::Invalid);
                }
                if data.last() == Some(&0) {
                    data.pop();
                }
                *field = Some(data);
            } else {
                for item in record::Pax(&data) {
                    let item = item.map_err(|_| ScanError::Invalid)?;
                    match item.0 {
                        b"path" => {
                            if next_name.is_some() {
                                return Err(ScanError::Invalid);
                            }
                            next_name = Some(item.1.to_vec());
                            next_utf8 = true;
                        }
                        b"hdrcharset" => {
                            if next_binary.is_some() {
                                return Err(ScanError::Invalid);
                            }
                            next_binary = Some(match item.1 {
                                b"BINARY" => true,
                                b"ISO-IR 10646 2000 UTF-8" => false,
                                _ => return Err(ScanError::Unsupported),
                            });
                        }
                        b"linkpath" => {
                            if next_link.replace(item.1.to_vec()).is_some() {
                                return Err(ScanError::Invalid);
                            }
                        }
                        b"mtime" => {
                            next_time = std::str::from_utf8(item.1)
                                .ok()
                                .and_then(|v| v.split('.').next())
                                .and_then(|v| v.parse::<u64>().ok());
                        }
                        b"size" => {
                            if next_size.is_some() {
                                return Err(ScanError::Invalid);
                            }
                            next_size = Some(
                                std::str::from_utf8(item.1)
                                    .map_err(|_| ScanError::Invalid)?
                                    .parse::<u64>()
                                    .map_err(|_| ScanError::Invalid)?,
                            );
                        }
                        key if key.starts_with(b"GNU.sparse.") => {
                            next_special |= !sparse_header.read(key, item.1)?;
                        }
                        b"SCHILY.filetype" => next_special = true,
                        _ => {}
                    }
                }
            }
            continue;
        }
        let info = std::mem::take(&mut sparse_header);
        let seen_sparse = info.seen;
        let packed = next_size.take().unwrap_or(size);
        let mut extents = None;
        let (logical, sparse_name) = if kind == b'S' && &header.0[257..265] == b"ustar  \0" {
            if seen_sparse || next_special || packed != size {
                return Err(ScanError::Invalid);
            }
            let (logical, map) =
                sparse::old_gnu(stream, &header, packed, &mut sparse_extents_left)?;
            extents = Some(map);
            (Some(logical), None)
        } else if !next_special
            && matches!(kind, 0 | b'0')
            && let Some(info) = info.finish()?
        {
            if let (Some(next), Some(sparse)) = (&next_name, &info.name)
                && next != sparse
            {
                return Err(ScanError::Invalid);
            }
            if let Some(header_map) = info.extents {
                extents = Some(sparse::header_map(
                    header_map,
                    info.size,
                    packed,
                    &mut sparse_extents_left,
                    stream.scan_control(),
                )?);
            }
            (Some(info.size), info.name)
        } else {
            next_special |= seen_sparse;
            (None, None)
        };
        let unlabelled = (!next_utf8 && sparse_name.is_none()) || next_binary.unwrap_or(false);
        let mut name = sparse_name
            .or_else(|| next_name.take())
            .unwrap_or_else(|| header.name());
        next_name = None;
        if name.len() > limits.name_bytes {
            return Err(ScanError::Limit);
        }
        let target = next_link.take();
        if target.is_some() && !matches!(kind, b'1' | b'2') {
            return Err(ScanError::Invalid);
        }
        let link_name = if matches!(kind, b'1' | b'2') && packed == 0 && !next_special {
            let raw = target.unwrap_or_else(|| {
                let field = &header.0[157..257];
                let end = field
                    .iter()
                    .position(|&byte| byte == 0)
                    .unwrap_or(field.len());
                field[..end].to_vec()
            });
            if raw.is_empty() || raw.len() > limits.name_bytes.min(4096) || raw.contains(&0) {
                None
            } else {
                Some(raw)
            }
        } else {
            None
        };
        let (link_target, hard_link_target) = if kind == b'1' {
            (None, link_name)
        } else {
            (link_name, None)
        };
        let size = link_target
            .as_ref()
            .map_or(logical.unwrap_or(packed), |target| target.len() as u64);
        let modified = next_time
            .take()
            .or_else(|| header.timestamp().ok())
            .map(display_time)
            .unwrap_or(0);
        // V7 represents directories with a NUL flag and a trailing slash.
        let directory = kind == b'5'
            || (kind == 0
                && packed == 0
                && logical.is_none()
                && !header.0[257..263].starts_with(b"ustar")
                && name.ends_with(b"/"));
        // Common system-tar roots are structural markers, not output directories.
        let mut prefix = 0;
        while name[prefix..].starts_with(b"./") {
            prefix += 2;
        }
        name.drain(..prefix);
        if directory && (name.is_empty() || name == b".") && size == 0 {
            extensions = 0;
            local_extensions = 0;
            next_special = false;
            next_utf8 = false;
            next_binary = None;
            continue;
        }
        if directory && !name.ends_with(b"/") {
            name.push(b'/');
        }
        names = names
            .checked_add(name.len())
            .and_then(|names| {
                names.checked_add(
                    link_target
                        .as_ref()
                        .or(hard_link_target.as_ref())
                        .map_or(0, Vec::len),
                )
            })
            .ok_or(ScanError::Limit)?;
        if count >= limits.entries
            || name.len() > limits.name_bytes
            || names > limits.total_name_bytes
        {
            return Err(ScanError::Limit);
        }
        let warning = next_special
            || !(matches!(kind, 0 | b'0')
                || directory
                || link_target.is_some()
                || hard_link_target.is_some()
                || logical.is_some())
            || (directory && size != 0);
        if expandable && count == xdzip_codec_api::MAX_ENTRIES {
            for (entry, allowed) in rows.drain(..).zip(legacy.drain(..)) {
                stream.scan_control().check()?;
                send(entry, allowed)?;
            }
            rows.shrink_to_fit();
            offsets = Vec::new();
            spilled = true;
        }
        let start = stream.scan_position();
        let sparse = match (extents, logical) {
            (None, Some(logical)) => Some(sparse::map(
                stream,
                packed,
                logical,
                &mut sparse_extents_left,
            )?),
            (extents, _) => extents,
        };
        if !spilled {
            legacy.push(unlabelled);
            offsets.push(PayloadLocation {
                offset: stream.scan_position(),
                sparse,
                referent: None,
            });
        }
        count += 1;
        let entry = Entry {
            details: xdzip_codec_api::EntryDetails {
                rejection: warning.then_some(xdzip_codec_api::EntryRejection::Object),
                sparse: logical.is_some(),
                link_target,
                hard_link_target,
                attributes: record::number(&header.0[100..108])
                    .ok()
                    .and_then(|mode| u32::try_from(mode).ok())
                    .map(|mode| xdzip_codec_api::display_posix_attributes(directory, mode)),
                ..Default::default()
            },
            id: EntryId::try_from(count as u64).map_err(|_| ScanError::Limit)?,
            raw_name: name,
            decoded_name: None,
            name_encoding: xdzip_codec_api::names::NameEncoding::Utf8,
            display_name: String::new(),
            directory,
            link: matches!(kind, b'1' | b'2'),
            unix_mode: 0,
            size,
            size_known: true,
            packed_size: if format == Format::Tar { packed } else { 0 },
            method: match format {
                Format::Tar => 0,
                Format::TarBzip2 => 12,
                Format::TarLzma | Format::TarLzip => 14,
                Format::TarXz => 95,
                Format::TarLz4 => 256,
                Format::TarZstd => 93,
                Format::TarCompress => 257,
                Format::TarBrotli => 258,
                _ => 8,
            },
            modified_dos: modified,
            encrypted: false,
            password_supported: false,
            warning,
            format,
        };
        let skip = stream.skip_bytes(padded(packed)? - (stream.scan_position() - start));
        if let Some(observer) = observe.as_mut() {
            observer(&entry, skip.is_ok());
        }
        skip?;
        if spilled {
            send(entry, unlabelled)?;
        } else {
            rows.push(entry);
        }
        extensions = 0;
        local_extensions = 0;
        next_special = false;
        next_utf8 = false;
        next_binary = None;
    }
}
impl MetadataCodec for TarCodec {
    fn scan(
        &self,
        source: &mut dyn ReadSource,
        control: &Cancellation,
        limits: ScanLimits,
    ) -> Result<Vec<Entry>, ScanError> {
        self.inspect(source, control, limits).map(|(rows, _)| rows)
    }
}
struct Reader<'a> {
    stream: Stream<'a>,
    restart: Option<delivery::Restart<'a>>,
    rows: Vec<Entry>,
    offsets: Vec<PayloadLocation>,
}

impl<'a> Reader<'a> {
    fn open(
        source: delivery::Source<'a>,
        filter: Filter,
        control: &'a Cancellation,
        rows: Vec<Entry>,
        offsets: Vec<PayloadLocation>,
        work: Option<Rc<Cell<u64>>>,
    ) -> Result<Self, ScanError> {
        let (stream, restart) = if offsets.iter().any(|location| location.referent.is_some()) {
            let budget = work.unwrap_or_else(|| Rc::new(Cell::new(STREAM_LIMIT)));
            let restart = delivery::restartable(source, filter, control, budget);
            (restart()?, Some(restart))
        } else {
            let mut stream = source.stream(filter, control)?;
            if let Some(budget) = work {
                stream = stream.with_output_budget(budget);
            }
            (stream, None)
        };
        Ok(Self {
            stream,
            restart,
            rows,
            offsets,
        })
    }
}

struct PlainPayload<'a> {
    input: PlainInput<'a>,
    rows: Vec<Entry>,
    offsets: Vec<PayloadLocation>,
}
fn decode_error(error: ScanError) -> DecodeError {
    match error {
        ScanError::Cancelled => DecodeError::Cancelled,
        ScanError::Limit => DecodeError::Limit,
        ScanError::Io => DecodeError::SourceIo,
        ScanError::Unsupported => DecodeError::Unsupported,
        _ => DecodeError::Integrity,
    }
}
impl PayloadCodec for TarCodec {
    fn open_payload<'a>(
        &self,
        source: &'a mut dyn ReadSource,
        snapshot: &[Entry],
        control: &'a Cancellation,
    ) -> Result<Box<dyn PayloadReader + 'a>, DecodeError> {
        let (rows, offsets) = self.verified_payload(source, snapshot, control, None)?;
        if self.filter == Filter::Identity
            && offsets.iter().any(|location| location.referent.is_some())
        {
            return Ok(Box::new(PlainPayload {
                input: PlainInput::new(source, control).map_err(decode_error)?,
                rows,
                offsets,
            }));
        }
        Ok(Box::new(
            Reader::open(
                delivery::Source::Borrowed(source),
                self.filter,
                control,
                rows,
                offsets,
                None,
            )
            .map_err(decode_error)?,
        ))
    }
}
impl PayloadReader for Reader<'_> {
    fn decode(
        &mut self,
        entry: &Entry,
        sink: &mut dyn DecodedSink,
        control: &Cancellation,
    ) -> Result<(), DecodeError> {
        let at = usize::try_from(entry.id.get() - 1).map_err(|_| DecodeError::Integrity)?;
        if self.rows.get(at) != Some(entry) {
            return Err(DecodeError::Integrity);
        }
        if entry.warning {
            return Err(DecodeError::Unsupported);
        }
        if let Some(target) = &entry.details.link_target {
            control.check().map_err(decode_error)?;
            return sink.write_chunk(target);
        }
        let location = &self.offsets[self.offsets[at].referent.unwrap_or(at)];
        if self.stream.position() > location.offset {
            if let Some(error) = self.stream.failure() {
                return Err(decode_error(error));
            }
            let restart = self.restart.as_ref().ok_or(DecodeError::Integrity)?;
            self.stream = restart().map_err(decode_error)?;
        }
        let distance = location
            .offset
            .checked_sub(self.stream.position())
            .ok_or(DecodeError::Integrity)?;
        let result = skip(&mut self.stream, distance);
        if let Some(e) = self.stream.failure() {
            return Err(decode_error(e));
        }
        result.map_err(decode_error)?;
        let result = if let Some(extents) = &location.sparse {
            sparse::decode(&mut self.stream, extents, entry.size, sink, control)
        } else {
            deliver(&mut self.stream, entry.size, sink, control)
        };
        result.map_err(|error| self.stream.failure().map_or(error, decode_error))
    }
}

impl PayloadReader for PlainPayload<'_> {
    fn decode(
        &mut self,
        entry: &Entry,
        sink: &mut dyn DecodedSink,
        control: &Cancellation,
    ) -> Result<(), DecodeError> {
        let at = usize::try_from(entry.id.get() - 1).map_err(|_| DecodeError::Integrity)?;
        if self.rows.get(at) != Some(entry) {
            return Err(DecodeError::Integrity);
        }
        if !entry.payload_supported() {
            return Err(DecodeError::Unsupported);
        }
        if let Some(target) = &entry.details.link_target {
            control.check().map_err(decode_error)?;
            return sink.write_chunk(target);
        }
        let location = &self.offsets[self.offsets[at].referent.unwrap_or(at)];
        self.input.seek_to(location.offset).map_err(decode_error)?;
        let result = if let Some(extents) = &location.sparse {
            sparse::decode(&mut self.input, extents, entry.size, sink, control)
        } else {
            deliver(&mut self.input, entry.size, sink, control)
        };
        result.map_err(|error| self.input.failure.map_or(error, decode_error))
    }
}

fn deliver(
    reader: &mut impl Read,
    mut remaining: u64,
    sink: &mut dyn DecodedSink,
    control: &Cancellation,
) -> Result<(), DecodeError> {
    let mut bytes = [0; 64 * 1024];
    while remaining != 0 {
        control.check().map_err(decode_error)?;
        let count = remaining.min(bytes.len() as u64) as usize;
        reader
            .read_exact(&mut bytes[..count])
            .map_err(|_| DecodeError::Integrity)?;
        sink.write_chunk(&bytes[..count])?;
        remaining -= count as u64;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{self, Cursor, SeekFrom, Write};
    use xdzip_codec_api::encode::{
        CreationCodec, EncodeEntry, EncodeError, EncodeInput, EncodeSettings,
    };
    struct Inputs {
        entries: Vec<EncodeEntry>,
        data: Vec<Vec<u8>>,
    }
    impl EncodeInput for Inputs {
        fn entries(&self) -> &[EncodeEntry] {
            &self.entries
        }
        fn open(&self, at: usize) -> Result<Box<dyn Read + '_>, EncodeError> {
            Ok(Box::new(Cursor::new(&self.data[at])))
        }
    }
    struct Sink(Vec<u8>);
    impl DecodedSink for Sink {
        fn write_chunk(&mut self, bytes: &[u8]) -> Result<(), DecodeError> {
            self.0.extend_from_slice(bytes);
            Ok(())
        }
    }

    fn hard_link_archive(entries: &[(&str, Option<&str>, &[u8])]) -> Vec<u8> {
        let mut builder = tar::Builder::new(Vec::new());
        for &(name, target, data) in entries {
            let mut header = tar::Header::new_ustar();
            header.set_path(name).unwrap();
            if let Some(target) = target {
                header.set_entry_type(tar::EntryType::Link);
                header.set_link_name(target).unwrap();
            } else {
                header.set_entry_type(tar::EntryType::Regular);
            }
            header.set_size(data.len() as u64);
            header.set_cksum();
            builder.append(&header, data).unwrap();
        }
        builder.into_inner().unwrap()
    }

    #[test]
    fn tar_hard_links_materialize_forward_and_backward_referents() {
        let plain = hard_link_archive(&[
            ("first", Some("copy"), b""),
            ("middle", None, b"other"),
            ("folder/target", None, b"expected"),
            ("copy", Some("./folder/target"), b""),
        ]);
        let mut gzip = flate2::write::GzEncoder::new(Vec::new(), Default::default());
        gzip.write_all(&plain).unwrap();
        let gzip = gzip.finish().unwrap();
        let cancel = Cancellation::default();
        for (filter, bytes) in [(Filter::Identity, &plain), (Filter::Gzip, &gzip)] {
            let codec = TarCodec { filter };
            let mut source = Cursor::new(bytes);
            let entries = codec
                .scan(&mut source, &cancel, ScanLimits::default())
                .unwrap();
            assert!(!entries[0].link && entries[0].payload_supported());
            assert_eq!(
                entries[0].details.hard_link_target.as_deref(),
                Some(b"copy".as_slice())
            );
            assert_eq!(entries[0].size, 8);
            let mut reader = codec.open_payload(&mut source, &entries, &cancel).unwrap();
            for (row, expected) in
                entries
                    .iter()
                    .zip([b"expected".as_slice(), b"other", b"expected", b"expected"])
            {
                let mut sink = Sink(Vec::new());
                reader.decode(row, &mut sink, &cancel).unwrap();
                assert_eq!(sink.0, expected);
            }
        }
    }

    #[test]
    fn tar_hard_links_do_not_resolve_cycles_missing_or_ambiguous_targets() {
        let plain = hard_link_archive(&[
            ("first", Some("second"), b""),
            ("second", Some("first"), b""),
            ("missing", Some("not-present"), b""),
            ("ambiguous", Some("repeat"), b""),
            ("repeat", None, b"one"),
            ("repeat", None, b"two"),
        ]);
        let rows = scan_bytes(plain, false).unwrap();
        assert!(
            rows[..4]
                .iter()
                .all(|row| row.link && row.warning && !row.payload_supported())
        );
        assert!(rows[4..].iter().all(Entry::payload_supported));
    }

    #[test]
    fn compressed_tar_hard_link_replay_uses_the_existing_delivery_budget() {
        let plain = hard_link_archive(&[
            ("alias", Some("target"), b""),
            ("earlier", None, b"other"),
            ("target", None, b"payload"),
        ]);
        let mut gzip = flate2::write::GzEncoder::new(Vec::new(), Default::default());
        gzip.write_all(&plain).unwrap();
        let cancel = Cancellation::default();
        let codec = TarCodec {
            filter: Filter::Gzip,
        };
        let delivery = Rc::new(Cell::new(4 * 512 + 7 + 64));
        let (rows, mut reader) = codec
            .index_payload_owned(
                Box::new(Cursor::new(gzip.finish().unwrap())),
                &cancel,
                Rc::new(Cell::new(STREAM_LIMIT)),
                Rc::clone(&delivery),
            )
            .unwrap();
        let mut first = Sink(Vec::new());
        reader.decode(&rows[0], &mut first, &cancel).unwrap();
        assert_eq!(first.0, b"payload");
        assert_eq!(delivery.get(), 64);
        assert_eq!(
            reader.decode(&rows[1], &mut Sink(Vec::new()), &cancel),
            Err(DecodeError::Limit)
        );
        assert_eq!(delivery.get(), 0);
    }

    #[test]
    fn gnu_pax_sparse_1_reads_logical_bytes_and_rejects_overlapping_extents() {
        use std::io::Write;
        let bytes = include_bytes!("../../../tests/fixtures/streams/tar-pax-sparse.tar");
        let mut gzip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        gzip.write_all(bytes).unwrap();
        let gzip = gzip.finish().unwrap();
        for (filter, contents) in [(Filter::Identity, bytes.as_slice()), (Filter::Gzip, &gzip)] {
            let codec = TarCodec { filter };
            let mut source = Cursor::new(contents);
            let cancel = Cancellation::default();
            let rows = codec
                .scan(&mut source, &cancel, ScanLimits::default())
                .unwrap();
            assert_eq!(rows.len(), 1);
            assert!(rows[0].details.sparse && rows[0].payload_supported());
            assert_eq!(rows[0].size, 1_048_588);
            let mut reader = codec.open_payload(&mut source, &rows, &cancel).unwrap();
            let mut output = Sink(Vec::new());
            reader.decode(&rows[0], &mut output, &cancel).unwrap();
            let mut expected = b"first extent\n".to_vec();
            expected.resize(1_048_576, 0);
            expected.extend_from_slice(b"last extent\n");
            assert_eq!(output.0, expected);
        }
        let mut overlapping = bytes.to_vec();
        let map = overlapping
            .windows(b"3\n0\n4096\n1048576\n".len())
            .position(|part| part == b"3\n0\n4096\n1048576\n")
            .unwrap();
        overlapping[map + 9..map + 16].copy_from_slice(b"0002048");
        assert!(matches!(
            scan_bytes(overlapping, false),
            Err(ScanError::Invalid)
        ));
    }

    #[test]
    fn legacy_sparse_profiles_read_exact_bytes_before_the_following_record() {
        let pax_00 = include_bytes!("../../../tests/fixtures/streams/tar-pax-sparse-0.0.tar");
        let pax_01 = include_bytes!("../../../tests/fixtures/streams/tar-pax-sparse-0.1.tar");
        let old_gnu = include_bytes!("../../../tests/fixtures/streams/tar-oldgnu-sparse.tar");
        let mut expected = b"first extent\n".to_vec();
        expected.resize(1_048_576, 0);
        expected.extend_from_slice(b"last extent\n");
        let mut extended = vec![0; 7 * 65536 + 1];
        for index in 0..8 {
            extended[index * 65536] = (index + 1) as u8;
        }
        for bytes in [pax_00.as_slice(), pax_01.as_slice(), old_gnu.as_slice()] {
            let mut gzip =
                flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
            gzip.write_all(bytes).unwrap();
            let gzip = gzip.finish().unwrap();
            for (filter, archive) in [(Filter::Identity, bytes), (Filter::Gzip, &gzip)] {
                let codec = TarCodec { filter };
                let mut source = Cursor::new(archive);
                let cancel = Cancellation::default();
                let rows = codec
                    .scan(&mut source, &cancel, ScanLimits::default())
                    .unwrap();
                assert_eq!(rows[0].name_bytes(), b"sparse.bin");
                assert!(rows[0].details.sparse && rows[0].payload_supported());
                let mut reader = codec.open_payload(&mut source, &rows, &cancel).unwrap();
                let mut output = Sink(Vec::new());
                reader.decode(&rows[0], &mut output, &cancel).unwrap();
                assert_eq!(output.0, expected);
                if bytes == old_gnu {
                    assert_eq!(rows.len(), 3);
                    assert!(rows[1].details.sparse);
                    output.0.clear();
                    reader.decode(&rows[1], &mut output, &cancel).unwrap();
                    assert_eq!(output.0, extended);
                    assert_eq!(rows[2].name_bytes(), b"after.txt");
                    assert!(!rows[2].details.sparse);
                    output.0.clear();
                    reader.decode(&rows[2], &mut output, &cancel).unwrap();
                    assert_eq!(output.0, b"end\n");
                }
            }
        }
        for bytes in [pax_00.as_slice(), pax_01.as_slice()] {
            let mut changed = bytes.to_vec();
            let offset = changed
                .windows(7)
                .position(|part| part == b"1048576")
                .unwrap();
            changed[offset..offset + 7].copy_from_slice(b"0002048");
            assert!(matches!(
                scan_bytes(changed, false),
                Err(ScanError::Invalid)
            ));
        }
        let mut changed = old_gnu.to_vec();
        let header = changed
            .windows(9)
            .position(|part| part == b"many.bin\0")
            .unwrap();
        assert_eq!(changed[header + 482], 1);
        changed[header + 512 + 504] = 2;
        assert!(matches!(
            scan_bytes(changed, false),
            Err(ScanError::Invalid)
        ));
    }
    fn input() -> Inputs {
        Inputs {
            entries: vec![
                EncodeEntry {
                    name: "资料".into(),
                    directory: true,
                    size: 0,
                    modified_unix: 1_700_000_000,
                },
                EncodeEntry {
                    name: format!("资料/{}/数据.txt", "深层".repeat(45)),
                    directory: false,
                    size: 7,
                    modified_unix: 1_700_000_000,
                },
                EncodeEntry {
                    name: "empty".into(),
                    directory: false,
                    size: 0,
                    modified_unix: 0,
                },
            ],
            data: vec![vec![], b"payload".to_vec(), vec![]],
        }
    }
    #[test]
    fn private_tar_index_scans_once_before_sequential_delivery() {
        struct Counted<'a> {
            cursor: Cursor<Vec<u8>>,
            read: &'a Cell<usize>,
        }
        impl ReadSource for Counted<'_> {}
        impl Read for Counted<'_> {
            fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
                let count = self.cursor.read(buf)?;
                self.read.set(self.read.get() + count);
                Ok(count)
            }
        }
        impl std::io::Seek for Counted<'_> {
            fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
                self.cursor.seek(pos)
            }
        }
        let bytes = encoded(false);
        let length = bytes.len();
        let read = Cell::new(0);
        let mut source = Counted {
            cursor: Cursor::new(bytes),
            read: &read,
        };
        let cancel = Cancellation::default();
        let (rows, mut reader) = TarCodec {
            filter: Filter::Identity,
        }
        .index_immutable_payload(&mut source, &cancel, ScanLimits::default())
        .unwrap();
        assert_eq!(read.get(), length);
        let mut sink = Sink(Vec::new());
        reader.decode(&rows[1], &mut sink, &cancel).unwrap();
        assert_eq!(sink.0, b"payload");
        assert!(read.get() <= length * 2);
    }

    #[test]
    fn owned_nested_readers_share_preparation_and_delivery_budgets() {
        let work = encoded(false).len() as u64;
        for gzip in [false, true] {
            let codec = TarCodec {
                filter: if gzip { Filter::Gzip } else { Filter::Identity },
            };
            let bytes = encoded(gzip);
            let control = Cancellation::default();
            let mut source = Cursor::new(&bytes);
            let (rows, offsets) = codec
                .inspect(&mut source, &control, ScanLimits::default())
                .unwrap();
            let preparation = Rc::new(Cell::new(2 * work));
            let first_work = offsets[1].offset + rows[1].size;
            let delivery = Rc::new(Cell::new(2 * first_work - 1));
            let mut first = codec
                .open_payload_owned(
                    Box::new(Cursor::new(bytes.clone())),
                    &rows,
                    &control,
                    preparation.clone(),
                    delivery.clone(),
                )
                .unwrap();
            let mut second = codec
                .open_payload_owned(
                    Box::new(Cursor::new(bytes)),
                    &rows,
                    &control,
                    preparation.clone(),
                    delivery.clone(),
                )
                .unwrap();
            assert_eq!(preparation.get(), 0);
            let mut sink = Sink(vec![]);
            first.decode(&rows[1], &mut sink, &control).unwrap();
            assert_eq!(sink.0, b"payload");
            assert_eq!(delivery.get(), first_work - 1);
            assert_eq!(
                second.decode(&rows[1], &mut Sink(vec![]), &control),
                Err(DecodeError::Limit)
            );
            delivery.set(1 << 20);
            assert!(
                second
                    .decode(&rows[1], &mut Sink(vec![]), &control)
                    .is_err()
            );
        }
    }
    #[test]
    fn nested_metadata_cannot_publish_rows_after_aggregate_work_is_exhausted() {
        let bytes = encoded(false);
        let budget = Rc::new(Cell::new(2 * bytes.len() as u64 - 1));
        let control = Cancellation::default();
        let codec = TarCodec {
            filter: Filter::Identity,
        };
        let mut source = Cursor::new(bytes);
        codec
            .scan_with_budget(&mut source, &control, ScanLimits::default(), budget.clone())
            .unwrap();
        assert_eq!(
            codec.scan_with_budget(&mut source, &control, ScanLimits::default(), budget),
            Err(ScanError::Limit)
        );
    }
    #[test]
    fn rewrite_only_tar_filters_reject_creation_before_touching_streams() {
        for filter in [
            Filter::Bzip2,
            Filter::Lzma,
            Filter::Lzip,
            Filter::Compress,
            Filter::Brotli,
        ] {
            let settings = EncodeSettings {
                method: "store",
                level: 6,
                solid: false,
                encrypt_headers: false,
                password: None,
            };
            let cancel = Cancellation::default();
            let mut output = vec![];
            let codec = TarCodec { filter };
            assert_eq!(
                codec.encode(&input(), &mut output, settings, &cancel, &mut |_| {}),
                Err(EncodeError::Unsupported)
            );
            assert!(output.is_empty());
        }
    }
    fn encoded(gzip: bool) -> Vec<u8> {
        let mut bytes = Vec::new();
        TarCodec {
            filter: if gzip { Filter::Gzip } else { Filter::Identity },
        }
        .encode(
            &input(),
            &mut bytes,
            EncodeSettings {
                solid: false,
                encrypt_headers: false,
                method: if gzip { "deflate" } else { "store" },
                level: 6,
                password: None,
            },
            &Cancellation::default(),
            &mut |_| {},
        )
        .unwrap();
        bytes
    }
    fn scan_bytes(bytes: Vec<u8>, gzip: bool) -> Result<Vec<Entry>, ScanError> {
        TarCodec {
            filter: if gzip { Filter::Gzip } else { Filter::Identity },
        }
        .scan(
            &mut Cursor::new(bytes),
            &Cancellation::default(),
            ScanLimits::default(),
        )
    }
    fn global_header(data: &[u8]) -> Vec<u8> {
        let mut header = tar::Header::new_ustar();
        header.set_path("pax_global_header").unwrap();
        header.set_entry_type(tar::EntryType::XGlobalHeader);
        header.set_size(data.len() as u64);
        header.set_cksum();
        let mut bytes = header.as_bytes().to_vec();
        bytes.extend(data);
        bytes.resize(512 + padded(data.len() as u64).unwrap() as usize, 0);
        bytes
    }
    fn pax_record(key: &str, value: &str) -> Vec<u8> {
        let mut length = key.len() + value.len() + 4;
        loop {
            let record = format!("{length} {key}={value}\n");
            if record.len() == length {
                return record.into_bytes();
            }
            length = record.len();
        }
    }
    #[test]
    fn raw_filename_encoding_keeps_utf8_and_resolves_legacy_bytes() {
        for name in ["中文.txt".as_bytes(), b"\xD6\xD0\xCE\xC4.txt"] {
            let mut header = tar::Header::new_ustar();
            header.set_entry_type(tar::EntryType::Regular);
            header.set_size(0);
            header.set_mode(0o644);
            header.as_mut_bytes()[..name.len()].copy_from_slice(name);
            header.set_cksum();
            let mut builder = tar::Builder::new(Vec::new());
            builder.append(&header, io::empty()).unwrap();
            let bytes = builder.into_inner().unwrap();
            let rows = scan_bytes(bytes, false).unwrap();
            assert_eq!(rows[0].raw_name, name);
            assert!(!rows[0].warning);
            assert_eq!(rows[0].display_name, "中文.txt");
            assert_eq!(rows[0].name_bytes(), "中文.txt".as_bytes());
        }
    }
    #[test]
    fn recognizes_v7_directory_markers_without_treating_regular_members_as_directories() {
        let mut archive = Vec::new();
        for (name, kind, modern) in [
            (b"./".as_slice(), 0, false),
            (b"./directory/", 0, false),
            (b"./directory/empty", 0, false),
            (b"./modern/", 0, true),
        ] {
            let mut header = record::header(name, kind, 0, 0, 0o755).unwrap();
            if !modern {
                header[257..].fill(0);
                record::seal(&mut header);
            }
            archive.extend_from_slice(&header);
        }
        archive.extend_from_slice(&[0; 1024]);
        let rows = TarCodec {
            filter: Filter::Identity,
        }
        .scan(
            &mut std::io::Cursor::new(archive),
            &Cancellation::default(),
            ScanLimits::default(),
        )
        .unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].raw_name, b"directory/");
        assert!(rows[0].directory);
        assert_eq!(rows[1].raw_name, b"directory/empty");
        assert!(!rows[1].directory);
        assert!(!rows[2].directory);
    }

    #[test]
    fn git_global_comments_preserve_local_paths_and_payload_offsets() {
        let mut comment = pax_record("comment", "0123456789abcdef0123456789abcdef01234567");
        comment.extend(pax_record("comment", "annotation\nwith a newline"));
        let mut plain = global_header(&comment);
        plain.extend(encoded(false));
        for gzip in [false, true] {
            let bytes = if gzip {
                let mut encoder = flate2::write::GzEncoder::new(Vec::new(), Default::default());
                encoder.write_all(&plain).unwrap();
                encoder.finish().unwrap()
            } else {
                plain.clone()
            };
            let codec = TarCodec {
                filter: if gzip { Filter::Gzip } else { Filter::Identity },
            };
            let cancel = Cancellation::default();
            let mut source = Cursor::new(bytes);
            let rows = codec
                .scan(&mut source, &cancel, ScanLimits::default())
                .unwrap();
            assert_eq!(rows.len(), 3);
            assert_eq!(rows[1].raw_name, input().entries[1].name.as_bytes());
            assert!(rows.iter().all(|row| !row.warning));
            let mut payload = codec.open_payload(&mut source, &rows, &cancel).unwrap();
            let mut sink = Sink(vec![]);
            payload.decode(&rows[1], &mut sink, &cancel).unwrap();
            assert_eq!(sink.0, b"payload");
        }
        let mut empty = global_header(&comment);
        empty.extend([0; 1024]);
        assert!(scan_bytes(empty, false).unwrap().is_empty());
    }
    #[test]
    fn global_overrides_malformed_records_and_extension_floods_are_rejected() {
        for key in [
            "path",
            "size",
            "mtime",
            "linkpath",
            "GNU.sparse.map",
            "SCHILY.filetype",
            "unknown",
        ] {
            let mut bytes = global_header(&pax_record(key, "value"));
            bytes.extend(encoded(false));
            assert_eq!(
                scan_bytes(bytes, false).unwrap_err(),
                ScanError::Unsupported
            );
        }
        for record in [
            b"0 comment=x\n".as_slice(),
            b"999 comment=x\n",
            b"\n12 path=x\n",
            b"13 comment=x",
            b"+13 comment=x\n",
        ] {
            let mut bytes = global_header(record);
            bytes.extend(encoded(false));
            assert_eq!(scan_bytes(bytes, false).unwrap_err(), ScanError::Invalid);
        }
        let mut bytes = global_header(&pax_record("comment", "git")).repeat(5);
        bytes.extend(encoded(false));
        assert_eq!(scan_bytes(bytes, false).unwrap_err(), ScanError::Limit);
        let bytes = global_header(&vec![b'x'; EXTENSION_LIMIT as usize + 1]);
        assert_eq!(scan_bytes(bytes, false).unwrap_err(), ScanError::Limit);
    }
    #[test]
    fn host_read_failures_keep_their_stable_io_class() {
        struct Broken;
        impl ReadSource for Broken {}
        impl Read for Broken {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(io::Error::other("owned fault"))
            }
        }
        impl std::io::Seek for Broken {
            fn seek(&mut self, at: SeekFrom) -> io::Result<u64> {
                Ok(if matches!(at, SeekFrom::End(0)) {
                    1024
                } else {
                    0
                })
            }
        }
        for gzip in [false, true] {
            assert_eq!(
                TarCodec {
                    filter: if gzip { Filter::Gzip } else { Filter::Identity }
                }
                .scan(&mut Broken, &Cancellation::default(), ScanLimits::default())
                .unwrap_err(),
                ScanError::Io
            );
        }
    }
    #[test]
    fn utc_display_dates_keep_seconds_and_boundaries() {
        assert_eq!(display_time(0), 0);
        assert_eq!(display_time(315532800), (1 << 21) | (1 << 16));
        assert_eq!(
            display_time(1700000000),
            (43 << 25) | (11 << 21) | (14 << 16) | (22 << 11) | (13 << 5) | 10
        );
    }
    #[test]
    fn unicode_long_names_empty_records_and_sequential_selected_payloads() {
        for gzip in [false, true] {
            let mut source = Cursor::new(encoded(gzip));
            let codec = TarCodec {
                filter: if gzip { Filter::Gzip } else { Filter::Identity },
            };
            let cancel = Cancellation::default();
            let rows = codec
                .scan(&mut source, &cancel, ScanLimits::default())
                .unwrap();
            assert_eq!(rows.len(), 3);
            assert!(!rows[1].warning);
            assert_eq!(rows[1].raw_name, input().entries[1].name.as_bytes());
            let mut payload = codec.open_payload(&mut source, &rows, &cancel).unwrap();
            let mut sink = Sink(vec![]);
            payload.decode(&rows[1], &mut sink, &cancel).unwrap();
            assert_eq!(sink.0, b"payload");
            payload.decode(&rows[2], &mut sink, &cancel).unwrap();
            assert_eq!(
                payload.decode(&rows[0], &mut sink, &cancel),
                Err(DecodeError::Integrity)
            );
        }
    }
    #[test]
    fn truncated_headers_missing_end_blocks_gzip_crc_and_trailing_junk_fail() {
        for gzip in [false, true] {
            let bytes = encoded(gzip);
            for length in [0, 100, bytes.len() / 2, bytes.len() - 1] {
                assert!(scan_bytes(bytes[..length].to_vec(), gzip).is_err());
            }
        }
        let mut gzip = encoded(true);
        let at = gzip.len() - 8;
        gzip[at] ^= 1;
        assert!(scan_bytes(gzip, true).is_err());
        let mut tar = encoded(false);
        tar.push(1);
        assert!(scan_bytes(tar, false).is_err());
        let mut tar = encoded(false);
        tar[0] ^= 1;
        assert!(scan_bytes(tar, false).is_err());
    }
    #[test]
    fn cancellation_byte_name_entry_and_extension_budgets_are_enforced() {
        let bytes = encoded(false);
        let cancel = Cancellation::default();
        cancel.cancel();
        assert_eq!(
            TarCodec {
                filter: Filter::Identity
            }
            .scan(&mut Cursor::new(&bytes), &cancel, ScanLimits::default())
            .unwrap_err(),
            ScanError::Cancelled
        );
        for limits in [
            ScanLimits {
                read_bytes: 1024,
                ..Default::default()
            },
            ScanLimits {
                entries: 1,
                ..Default::default()
            },
            ScanLimits {
                name_bytes: 2,
                ..Default::default()
            },
        ] {
            assert_eq!(
                TarCodec {
                    filter: Filter::Identity
                }
                .scan(&mut Cursor::new(&bytes), &Cancellation::default(), limits)
                .unwrap_err(),
                ScanError::Limit
            );
        }
        let mut header = tar::Header::new_gnu();
        header.set_path("long").unwrap();
        header.set_entry_type(tar::EntryType::GNULongName);
        header.set_size(EXTENSION_LIMIT + 1);
        header.set_cksum();
        assert_eq!(
            scan_bytes(header.as_bytes().to_vec(), false).unwrap_err(),
            ScanError::Limit
        );
    }
    #[test]
    fn links_devices_and_traversal_are_not_payload_capabilities() {
        for kind in [
            tar::EntryType::Symlink,
            tar::EntryType::Link,
            tar::EntryType::Fifo,
            tar::EntryType::Char,
            tar::EntryType::Block,
        ] {
            let mut header = tar::Header::new_gnu();
            header.set_path("item").unwrap();
            header.set_size(0);
            header.set_entry_type(kind);
            header.set_cksum();
            let mut bytes = header.as_bytes().to_vec();
            bytes.resize(1536, 0);
            let mut source = Cursor::new(bytes);
            let cancel = Cancellation::default();
            let codec = TarCodec {
                filter: Filter::Identity,
            };
            let rows = codec
                .scan(&mut source, &cancel, ScanLimits::default())
                .unwrap();
            assert!(rows[0].warning);
            let mut reader = codec.open_payload(&mut source, &rows, &cancel).unwrap();
            assert_eq!(
                reader.decode(&rows[0], &mut Sink(vec![]), &cancel),
                Err(DecodeError::Unsupported)
            );
        }
        let mut unsafe_header = tar::Header::new_gnu();
        unsafe_header.set_path("safe").unwrap();
        unsafe_header.set_size(0);
        unsafe_header.set_cksum();
        let mut bytes = unsafe_header.as_bytes().to_vec();
        bytes.resize(1536, 0);
        bytes[..100].fill(0);
        bytes[..9].copy_from_slice(b"../escape");
        let header = tar::Header::from_byte_slice(&bytes[..512]).clone();
        let mut header = header;
        header.set_cksum();
        bytes[..512].copy_from_slice(header.as_bytes());
        assert!(scan_bytes(bytes, false).unwrap()[0].warning);
        let mut builder = tar::Builder::new(Vec::new());
        builder
            .append_pax_extensions([("path", b"../escape".as_slice())])
            .unwrap();
        builder
            .append_data(&mut unsafe_header, "safe", io::empty())
            .unwrap();
        assert!(scan_bytes(builder.into_inner().unwrap(), false).unwrap()[0].warning);
    }
    #[test]
    fn gzip_members_compose_one_tar_stream_and_non_tar_gzip_is_rejected() {
        let plain = encoded(false);
        let mut joined = Vec::new();
        for half in plain.chunks(plain.len() / 2) {
            let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
            e.write_all(half).unwrap();
            joined.extend(e.finish().unwrap());
        }
        assert_eq!(scan_bytes(joined, true).unwrap().len(), 3);
        let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        e.write_all(b"not a TAR").unwrap();
        assert!(scan_bytes(e.finish().unwrap(), true).is_err());
    }
    #[test]
    fn empty_gzip_members_cannot_evade_input_budget_and_special_extensions_fail() {
        let empty = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default())
            .finish()
            .unwrap();
        let mut members = empty.repeat(1000);
        members.extend(encoded(true));
        let error = TarCodec {
            filter: Filter::Gzip,
        }
        .scan(
            &mut Cursor::new(members),
            &Cancellation::default(),
            ScanLimits {
                read_bytes: 1024,
                ..Default::default()
            },
        )
        .unwrap_err();
        assert_eq!(error, ScanError::Limit);
        let mut header = tar::Header::new_gnu();
        header.set_path("extension").unwrap();
        header.set_size(0);
        header.set_entry_type(tar::EntryType::GNULongLink);
        header.set_cksum();
        assert_eq!(
            scan_bytes(header.as_bytes().to_vec(), false).unwrap_err(),
            ScanError::Invalid
        );
    }
    #[test]
    fn source_length_mismatch_and_non_tar_capabilities_never_succeed() {
        let mut inputs = input();
        inputs.entries[1].size += 1;
        assert!(
            TarCodec {
                filter: Filter::Identity
            }
            .encode(
                &inputs,
                &mut Vec::new(),
                EncodeSettings {
                    solid: false,
                    encrypt_headers: false,
                    method: "store",
                    level: 6,
                    password: None
                },
                &Cancellation::default(),
                &mut |_| {}
            )
            .is_err()
        );
        assert!(
            TarCodec {
                filter: Filter::Gzip
            }
            .encode(
                &input(),
                &mut Vec::new(),
                EncodeSettings {
                    solid: false,
                    encrypt_headers: false,
                    method: "deflate",
                    level: 6,
                    password: Some("secret")
                },
                &Cancellation::default(),
                &mut |_| {}
            )
            .is_err()
        );
    }
}

#[cfg(test)]
mod names_tests;
