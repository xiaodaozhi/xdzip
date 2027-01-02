//! Optical image creation and isolated optical, disk and WIM readers.
mod disk;
mod image;
#[cfg(test)]
mod image_tests;
mod iso;
mod lzms;
mod udf;
mod wim;
mod wire;
mod writer;
pub use writer::update::IsoLayout;

use image::{Extent, ImageReader, Index};
use xdzip_codec_api::Format;
use xdzip_codec_api::encode::{
    CreationCodec, EncodeError, EncodeInput, EncodeOutput, EncodeProgress, EncodeSettings,
    RewriteCodec, RewriteInput, RewriteOutput,
};
use xdzip_codec_api::payload::{DecodeError, DecodedSink, PayloadCodec, PayloadReader};
use xdzip_codec_api::{Cancellation, Entry, MetadataCodec, ReadSource, ScanError, ScanLimits};

const INPUT_LIMIT: u64 = 20 * 1024 * 1024 * 1024;
const FILE_LIMIT: u64 = 8 * 1024 * 1024 * 1024;

/// An optical namespace selected by the host's bounded content probe; writing uses explicit data profiles.
pub struct OpticalCodec {
    /// ISO9660/Joliet/Rock Ridge or UDF, never inferred from the extension.
    pub format: Format,
}

fn parse(
    reader: &mut ImageReader<'_>,
    format: Format,
    limits: ScanLimits,
    password: Option<&str>,
) -> Result<Index, ScanError> {
    if format == Format::Gho {
        disk::ghost::authenticate(reader, password)?;
    }
    let mut index = match format {
        Format::Iso => iso::scan(reader, limits)?,
        Format::Wim => wim::scan(reader, limits)?,
        Format::Gho | Format::Vhd | Format::Vhdx => disk::scan(reader, format, limits, None)?,
        Format::Udf => udf::scan(reader, limits)?,
        _ => return Err(ScanError::Unsupported),
    };
    for record in &mut index.records {
        if reader.ghost.is_some() {
            record.entry.encrypted = true;
            record.entry.password_supported = true;
        }
        reader.check()?;
        for extent in &record.extents {
            if let Extent::Data { offset, length } = extent
                && offset
                    .checked_add(*length)
                    .is_none_or(|end| end > reader.len())
            {
                return Err(ScanError::Invalid);
            }
        }
    }
    reader.resolve_names(index, limits)
}

impl OpticalCodec {
    /// Single traversal for disk catalogs. The receiving host discards
    /// provisional rows if the worker fails before its completion frame.
    pub fn stream_disk(
        &self,
        source: &mut dyn ReadSource,
        control: &Cancellation,
        limits: ScanLimits,
        password: Option<&str>,
        mut publish: impl FnMut(Entry) -> Result<(), ScanError>,
    ) -> Result<(), ScanError> {
        if !matches!(self.format, Format::Vhd | Format::Vhdx | Format::Gho)
            || !matches!(source.wim_images(), Some([0, _, 0, _]))
        {
            return Err(ScanError::Invalid);
        }
        let budget = limits
            .read_bytes
            .min(ScanLimits::for_catalog(self.format).read_bytes);
        let mut reader = ImageReader::new(source, control, budget)?;
        if self.format == Format::Gho {
            disk::ghost::authenticate(&mut reader, password)?;
        }
        let protected = reader.ghost.is_some();
        let mut emit = |page: Index| {
            for record in page.records {
                control.check()?;
                let mut row = record.entry;
                row.encrypted = protected;
                row.password_supported = protected;
                publish(row)?;
            }
            Ok(())
        };
        let tail = disk::scan(&mut reader, self.format, limits, Some(&mut emit))?;
        emit(tail)
    }
    /// Stream verified UTF-8 WIM rows in a single metadata traversal. The
    /// caller discards all pages on failure. Payloads revalidate their page.
    pub fn stream_wim(
        &self,
        source: &mut dyn ReadSource,
        control: &Cancellation,
        limits: ScanLimits,
        mut publish: impl FnMut(Entry) -> Result<(), ScanError>,
    ) -> Result<(), ScanError> {
        if self.format != Format::Wim
            || !matches!(source.wim_images(), Some([0, 1..=1024, 0, 0..=257]))
        {
            return Err(ScanError::Invalid);
        }
        let mut reader = ImageReader::new(source, control, limits.read_bytes.min(512 << 20))?;
        let mut emit = |index: Index| {
            for record in index.records {
                control.check()?;
                publish(record.entry)?;
            }
            Ok(())
        };
        let tail = wim::enumerate(&mut reader, limits, Some(&mut emit))?;
        emit(tail)
    }
}

impl MetadataCodec for OpticalCodec {
    fn scan(
        &self,
        source: &mut dyn ReadSource,
        control: &Cancellation,
        limits: ScanLimits,
    ) -> Result<Vec<Entry>, ScanError> {
        self.scan_with_password(source, control, limits, None)
    }
    fn scan_with_password(
        &self,
        source: &mut dyn ReadSource,
        control: &Cancellation,
        limits: ScanLimits,
        password: Option<&str>,
    ) -> Result<Vec<Entry>, ScanError> {
        let mut reader = ImageReader::new(
            source,
            control,
            limits
                .read_bytes
                .min(ScanLimits::for_catalog(self.format).read_bytes),
        )?;
        let index = parse(&mut reader, self.format, limits, password)?;
        Ok(index
            .records
            .into_iter()
            .map(|record| record.entry)
            .collect())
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

struct Payload<'a> {
    reader: ImageReader<'a>,
    index: Index,
    work: u64,
    buffer: Vec<u8>,
}
/// Request-scoped decoder. Physical IDs cannot be supplied by another request.
pub struct IndexedPayload<'a>(Payload<'a>);
impl IndexedPayload<'_> {
    /// Recheck identity against the same immutable page used for decoding.
    pub fn indexed_entry(&self, index: usize) -> Option<(&Entry, usize)> {
        let records = &self.0.index.records;
        Some((&records.get(index)?.entry, records.len()))
    }
    /// Decode the complete physical record selected by the host.
    pub fn decode_index(
        &mut self,
        index: usize,
        sink: &mut dyn DecodedSink,
        control: &Cancellation,
    ) -> Result<(), DecodeError> {
        let entry = self
            .0
            .index
            .records
            .get(index)
            .ok_or(DecodeError::Integrity)?
            .entry
            .clone();
        self.0.decode(&entry, sink, control)
    }
}
impl OpticalCodec {
    /// Inspect just one layer in the worker before the host admits any companion.
    pub fn disk_identity(
        &self,
        source: &mut dyn ReadSource,
        control: &Cancellation,
        limits: ScanLimits,
    ) -> Result<Entry, ScanError> {
        let mut reader = ImageReader::new(source, control, limits.read_bytes)?;
        disk::identity(&mut reader, self.format, limits)?
            .records
            .pop()
            .map(|record| record.entry)
            .ok_or(ScanError::Invalid)
    }
    /// Decode a single worker request against one immutable, private index.
    /// The host independently verifies the current source and row snapshot.
    pub fn indexed_payload<'a>(
        &self,
        source: &'a mut dyn ReadSource,
        control: &'a Cancellation,
        limits: ScanLimits,
    ) -> Result<IndexedPayload<'a>, DecodeError> {
        self.indexed_payload_with_password(source, control, limits, None)
    }
    /// Authenticate again inside each isolated payload worker before reading records.
    pub fn indexed_payload_with_password<'a>(
        &self,
        source: &'a mut dyn ReadSource,
        control: &'a Cancellation,
        limits: ScanLimits,
        password: Option<&str>,
    ) -> Result<IndexedPayload<'a>, DecodeError> {
        let mut reader = ImageReader::new(
            source,
            control,
            limits
                .read_bytes
                .min(ScanLimits::for_catalog(self.format).read_bytes),
        )
        .map_err(decode_error)?;
        let index = parse(&mut reader, self.format, limits, password).map_err(decode_error)?;
        reader.set_budget(INPUT_LIMIT);
        Ok(IndexedPayload(Payload {
            reader,
            index,
            work: INPUT_LIMIT,
            buffer: vec![0; 128 * 1024],
        }))
    }
}
impl PayloadCodec for OpticalCodec {
    fn open_payload<'a>(
        &self,
        source: &'a mut dyn ReadSource,
        snapshot: &[Entry],
        control: &'a Cancellation,
    ) -> Result<Box<dyn PayloadReader + 'a>, DecodeError> {
        self.open_payload_with_password(source, snapshot, control, None)
    }
    fn open_payload_with_password<'a>(
        &self,
        source: &'a mut dyn ReadSource,
        snapshot: &[Entry],
        control: &'a Cancellation,
        password: Option<&str>,
    ) -> Result<Box<dyn PayloadReader + 'a>, DecodeError> {
        let limits = ScanLimits::for_catalog(self.format);
        let mut reader =
            ImageReader::new(source, control, limits.read_bytes).map_err(decode_error)?;
        let index = parse(&mut reader, self.format, limits, password).map_err(decode_error)?;
        if index.records.len() != snapshot.len()
            || index
                .records
                .iter()
                .zip(snapshot)
                .any(|(record, expected)| record.entry != *expected)
        {
            return Err(DecodeError::Integrity);
        }
        reader.set_budget(INPUT_LIMIT);
        Ok(Box::new(Payload {
            reader,
            index,
            work: INPUT_LIMIT,
            buffer: vec![0; 128 * 1024],
        }))
    }
}
impl PayloadReader for Payload<'_> {
    fn decode(
        &mut self,
        entry: &Entry,
        sink: &mut dyn DecodedSink,
        control: &Cancellation,
    ) -> Result<(), DecodeError> {
        control.check().map_err(decode_error)?;
        let index = entry
            .id
            .get()
            .checked_sub(1)
            .and_then(|id| usize::try_from(id).ok())
            .ok_or(DecodeError::Integrity)?;
        let record = self
            .index
            .records
            .get(index)
            .ok_or(DecodeError::Integrity)?;
        if record.entry != *entry {
            return Err(DecodeError::Integrity);
        }
        if entry.warning || entry.link || (entry.encrypted && self.reader.ghost.is_none()) {
            return Err(DecodeError::Unsupported);
        }
        if entry.size > FILE_LIMIT {
            return Err(DecodeError::Limit);
        }
        let mut total = 0u64;
        let mut crc = 0;
        for extent in &record.extents {
            let length = match extent {
                Extent::Ntfs(unit) => {
                    self.work = self.work.checked_sub(65536).ok_or(DecodeError::Limit)?;
                    let data = unit.read(&mut self.reader).map_err(decode_error)?;
                    sink.write_chunk(&data)?;
                    total += data.len() as u64;
                    continue;
                }
                Extent::GhostRun(run) => {
                    run.decode(&mut self.reader, &mut crc, &mut self.work, sink)?;
                    total = total.checked_add(run.len).ok_or(DecodeError::Limit)?;
                    continue;
                }
                Extent::Ghost(piece) => {
                    self.work = self.work.checked_sub(32768).ok_or(DecodeError::Limit)?;
                    let data = piece
                        .read_checked(&mut self.reader, &mut crc)
                        .map_err(decode_error)?;
                    sink.write_chunk(&data)?;
                    total += data.len() as u64;
                    continue;
                }
                Extent::Resource(r) => {
                    self.work = self.work.checked_sub(r.size).ok_or(DecodeError::Limit)?;
                    r.decode(&mut self.reader, |chunk| sink.write_chunk(chunk))?;
                    total = total.checked_add(r.size).ok_or(DecodeError::Limit)?;
                    continue;
                }
                Extent::Data { length, .. } | Extent::Zero { length } => *length,
                Extent::Inline(bytes) => bytes.len() as u64,
            };
            let mut at = 0;
            while at < length {
                control.check().map_err(decode_error)?;
                let take = (length - at).min(self.buffer.len() as u64) as usize;
                if take as u64 > self.work {
                    return Err(DecodeError::Limit);
                }
                match extent {
                    Extent::Ntfs(_)
                    | Extent::Ghost(_)
                    | Extent::GhostRun(_)
                    | Extent::Resource(_) => {
                        return Err(DecodeError::Integrity);
                    }
                    Extent::Data { offset, .. } => self
                        .reader
                        .read_exact_at(
                            offset.checked_add(at).ok_or(DecodeError::Integrity)?,
                            &mut self.buffer[..take],
                        )
                        .map_err(decode_error)?,
                    Extent::Zero { .. } => self.buffer[..take].fill(0),
                    Extent::Inline(bytes) => {
                        self.buffer[..take].copy_from_slice(&bytes[at as usize..at as usize + take])
                    }
                }
                self.work -= take as u64;
                sink.write_chunk(&self.buffer[..take])?;
                at += take as u64;
                total = total.checked_add(take as u64).ok_or(DecodeError::Limit)?;
                if total > entry.size {
                    return Err(DecodeError::Integrity);
                }
            }
        }
        if total != entry.size || record.ghost_crc.is_some_and(|expected| expected != crc) {
            return Err(DecodeError::Integrity);
        }
        control.check().map_err(decode_error)
    }
}
impl CreationCodec for OpticalCodec {
    fn encode(
        &self,
        input: &dyn EncodeInput,
        output: &mut dyn EncodeOutput,
        settings: EncodeSettings<'_>,
        cancel: &Cancellation,
        progress: &mut dyn FnMut(EncodeProgress<'_>),
    ) -> Result<(), EncodeError> {
        match self.format {
            Format::Iso => writer::encode(input, output, settings, cancel, progress),
            Format::Udf => writer::udf::encode(input, output, settings, cancel, progress),
            _ => Err(EncodeError::Unsupported),
        }
    }
}
impl RewriteCodec for OpticalCodec {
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

#[cfg(test)]
mod robustness_tests {
    use super::*;
    use std::io::{self, Cursor, Read, Seek, SeekFrom};

    const SOURCE_BUDGET: u64 = 2 * 1024 * 1024;
    const SINK_BUDGET: u64 = 1024 * 1024;

    struct BoundedSource<'a> {
        cursor: Cursor<&'a [u8]>,
        bytes_read: u64,
    }
    impl Read for BoundedSource<'_> {
        fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
            let remaining = SOURCE_BUDGET - self.bytes_read;
            if remaining == 0 && !output.is_empty() {
                return Err(io::Error::other(ScanError::Limit));
            }
            let take = output.len().min(remaining as usize);
            let count = self.cursor.read(&mut output[..take])?;
            self.bytes_read += count as u64;
            Ok(count)
        }
    }
    impl Seek for BoundedSource<'_> {
        fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
            self.cursor.seek(position)
        }
    }
    impl ReadSource for BoundedSource<'_> {}

    #[derive(Default)]
    struct BoundedSink {
        written: u64,
    }
    impl DecodedSink for BoundedSink {
        fn write_chunk(&mut self, bytes: &[u8]) -> Result<(), DecodeError> {
            let next = self
                .written
                .checked_add(bytes.len() as u64)
                .ok_or(DecodeError::Limit)?;
            if next > SINK_BUDGET {
                return Err(DecodeError::Limit);
            }
            self.written = next;
            Ok(())
        }
    }

    fn fixture(compressed: &[u8], expected_length: usize) -> Vec<u8> {
        let mut image = Vec::new();
        xdzip_compression::GzipReader::new(Cursor::new(compressed))
            .take(SOURCE_BUDGET + 1)
            .read_to_end(&mut image)
            .expect("fixed independent fixture gzip must verify");
        assert_eq!(image.len(), expected_length);
        image
    }

    // These are complete independently authored images, not parser-generated
    // field vectors. All phases share one physically metered source and sink.
    fn exercise(image: &[u8], format: Format) -> (bool, u64) {
        let control = Cancellation::default();
        let codec = OpticalCodec { format };
        let mut source = BoundedSource {
            cursor: Cursor::new(image),
            bytes_read: 0,
        };
        let limits = ScanLimits {
            entries: 256,
            name_bytes: 4096,
            total_name_bytes: 64 * 1024,
            display_name_bytes: 256 * 1024,
            read_bytes: 1024 * 1024,
        };
        let mut sink = BoundedSink::default();
        let mut complete = false;
        if let Ok(rows) = codec.scan(&mut source, &control, limits)
            && let Ok(mut payload) = codec.open_payload(&mut source, &rows, &control)
        {
            complete = true;
            for row in rows
                .iter()
                .filter(|row| !row.directory && row.payload_supported())
            {
                if payload.decode(row, &mut sink, &control).is_err() {
                    complete = false;
                    break;
                }
            }
        }
        assert!(source.bytes_read <= SOURCE_BUDGET);
        assert!(sink.written <= SINK_BUDGET);
        (complete, sink.written)
    }

    fn random(seed: &mut u32) -> u32 {
        *seed ^= *seed << 13;
        *seed ^= *seed >> 17;
        *seed ^= *seed << 5;
        *seed
    }

    fn bounded_fixture_mutations(compressed: &[u8], length: usize, format: Format, mut seed: u32) {
        let original = fixture(compressed, length);
        let (valid, payload_bytes) = exercise(&original, format);
        assert!(
            valid && payload_bytes != 0,
            "unmodified independent image must reach decode"
        );
        // Bias flips toward blocks that actually contain recorded information,
        // while selecting bytes without knowing descriptor offsets or layouts.
        let recorded: Vec<_> = original
            .chunks(2048)
            .enumerate()
            .filter(|(_, block)| block.iter().any(|byte| *byte != 0))
            .map(|(index, _)| index)
            .collect();
        let mut successes = 0usize;
        let mut rejections = 0usize;
        for case in 0..192usize {
            let mut changed = original.clone();
            if case < 128 {
                for _ in 0..1 + (case % 4) {
                    let block = recorded[random(&mut seed) as usize % recorded.len()];
                    let position =
                        (block * 2048 + random(&mut seed) as usize % 2048).min(changed.len() - 1);
                    changed[position] ^= 1 << (random(&mut seed) % 8);
                }
            } else {
                let cut = match case - 128 {
                    0 => 0,
                    1 => 1,
                    2 => 2047,
                    3 => 2048,
                    4 => 32767,
                    5 => 32768,
                    6 => length - 1,
                    7 => length,
                    _ => {
                        let boundary = random(&mut seed) as usize % (length / 2048 + 1) * 2048;
                        match random(&mut seed) % 3 {
                            0 => boundary.saturating_sub(1),
                            1 => boundary,
                            _ => boundary.saturating_add(1),
                        }
                        .min(length)
                    }
                };
                changed.truncate(cut);
            }
            let result = std::panic::catch_unwind(|| exercise(&changed, format));
            assert!(
                result.is_ok(),
                "bounded {format:?} mutation case {case}, seed {seed:08x} panicked"
            );
            if result.unwrap().0 {
                successes += 1;
            } else {
                rejections += 1;
            }
        }
        // Payload-only changes are allowed, while broken/truncated metadata
        // must also exercise unsuccessful scan/open/decode paths.
        assert!(successes != 0 && rejections != 0);
    }

    #[test]
    fn bounded_fixture_mutations_pycdlib_iso() {
        bounded_fixture_mutations(
            include_bytes!("../../../tests/fixtures/cab-iso/iso9660.iso.gz"),
            57_344,
            Format::Iso,
            0x1190_25a1,
        );
    }

    #[test]
    fn bounded_fixture_mutations_imapi_250_metadata() {
        bounded_fixture_mutations(
            include_bytes!("../../../tests/fixtures/optical/imapi/imapi-250.iso.gz"),
            1_507_328,
            Format::Udf,
            0x1670_260b,
        );
    }
}
