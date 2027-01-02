//! Shared authority-free image I/O, namespace budgets and physical extents.
use std::io::{self, SeekFrom};
use xdzip_codec_api::names::{NameEncoding, display, escaped_bytes};
use xdzip_codec_api::{Cancellation, Entry, Format, ReadSource, ScanError, ScanLimits};
use xdzip_domain::identity::EntryId;

/// Parsers return exact physical payload spans; only the host can publish output.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Extent {
    Data { offset: u64, length: u64 },
    Zero { length: u64 },
    Inline(Vec<u8>),
    Resource(crate::wim::Resource),
    Ntfs(crate::disk::lznt::Unit),
    Ghost(crate::disk::ghost::Piece),
    GhostRun(crate::disk::ghost::Run),
}

pub(crate) struct Node {
    pub name: Vec<u8>,
    pub directory: bool,
    pub link: bool,
    pub special: bool,
    pub size: u64,
    pub modified_dos: u32,
    pub extents: Vec<Extent>,
}

pub(crate) struct Record {
    pub entry: Entry,
    pub ghost_crc: Option<u32>,
    pub extents: Vec<Extent>,
    unlabelled_name: bool,
}
pub(crate) struct Index {
    pub records: Vec<Record>,
}

pub(crate) struct ImageReader<'a> {
    source: &'a mut dyn ReadSource,
    control: &'a Cancellation,
    remaining: u64,
    pub(crate) ghost: Option<crate::disk::ghost::Session>,
    solid_budget: u64,
    pub(crate) solid: Option<(u64, Vec<u8>)>,
    length: u64,
    // Logical gap start -> (gap end, cumulative growth). A replayed child
    // must never alias the following parent's physical bytes.
    gaps: std::collections::BTreeMap<u64, (u64, u64)>,
    pub(crate) base: u64,
    pub(crate) patches: std::collections::BTreeMap<u64, Vec<u8>>,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Window {
    pub roots: bool,
    pub selected: u32,
    pub depth: Option<u32>,
    pub ordinal: u32,
    paging: bool,
    skip: usize,
    visited: usize,
    omitted: bool,
    pub hide_files: bool,
}
pub(crate) type PageSink<'a> = &'a mut dyn FnMut(Index) -> Result<(), ScanError>;
pub(crate) struct IndexBuilder<'a> {
    pub(crate) sink: Option<PageSink<'a>>,
    pub window: Window,
    format: Format,
    limits: ScanLimits,
    records: Vec<Record>,
    names: usize,
    display: usize,
    extents: usize,
    inline: usize,
}

pub(crate) fn source_error(error: io::Error) -> ScanError {
    if let Some(error) = error
        .get_ref()
        .and_then(|error| error.downcast_ref::<ScanError>())
    {
        return *error;
    }
    if error.kind() == io::ErrorKind::UnexpectedEof {
        ScanError::Invalid
    } else {
        ScanError::Io
    }
}

impl<'a> ImageReader<'a> {
    pub(crate) fn new(
        source: &'a mut dyn ReadSource,
        control: &'a Cancellation,
        read_budget: u64,
    ) -> Result<Self, ScanError> {
        control.check()?;
        let length = source.seek(SeekFrom::End(0)).map_err(source_error)?;
        Ok(Self {
            source,
            control,
            remaining: read_budget,
            solid_budget: crate::INPUT_LIMIT,
            solid: None,
            length,
            base: 0,
            gaps: Default::default(),
            patches: Default::default(),
            ghost: None,
        })
    }
    pub(crate) fn window(&mut self, base: u64, size: u64) {
        self.base = base;
        self.length = size;
    }
    pub(crate) fn expand_window(&mut self, length: u64) -> Result<(), ScanError> {
        if length > self.length {
            let end = self.base.checked_add(length).ok_or(ScanError::Limit)?;
            let shift = self.gaps.last_key_value().map_or(0, |(_, v)| v.1);
            self.gaps.insert(
                self.base + self.length,
                (end, shift + (length - self.length)),
            );
            self.length = length;
        }
        Ok(())
    }
    pub(crate) fn wim_images(&self) -> Option<&[u32]> {
        self.source.wim_images()
    }
    pub(crate) fn parts(&self) -> Vec<u64> {
        self.source
            .volume_lengths()
            .map_or_else(|| vec![self.length], |v| v.to_vec())
    }
    pub(crate) fn len(&self) -> u64 {
        self.length
    }
    pub(crate) fn charge_solid(&mut self, n: u64) -> Result<(), ScanError> {
        self.solid_budget = self.solid_budget.checked_sub(n).ok_or(ScanError::Limit)?;
        Ok(())
    }
    pub(crate) fn set_budget(&mut self, remaining: u64) {
        self.remaining = remaining;
    }
    pub(crate) fn check(&self) -> Result<(), ScanError> {
        self.control.check()
    }
    pub(crate) fn resolve_names(
        &self,
        index: Index,
        limits: ScanLimits,
    ) -> Result<Index, ScanError> {
        let mut rows = Vec::with_capacity(index.records.len());
        let mut spans = Vec::with_capacity(index.records.len());
        let mut legacy = Vec::with_capacity(index.records.len());
        for record in index.records {
            rows.push(record.entry);
            spans.push((record.extents, record.ghost_crc));
            legacy.push(record.unlabelled_name);
        }
        xdzip_codec_api::names::resolve(&mut rows, &legacy, false, self.control, limits)?;
        // Decoding precedes portable-path admission. In particular, a Shift-JIS
        // trail byte 0x5c must not become an irreversible raw-path warning.
        for row in &mut rows {
            self.control.check()?;
            row.warning |=
                xdzip_domain::path::extraction_components(row.name_bytes(), row.directory)
                    .is_none();
        }
        Ok(Index {
            records: rows
                .into_iter()
                .zip(spans)
                .zip(legacy)
                .map(|((entry, (extents, ghost_crc)), unlabelled_name)| Record {
                    ghost_crc,
                    entry,
                    extents,
                    unlabelled_name,
                })
                .collect(),
        })
    }
    pub(crate) fn read_at(&mut self, offset: u64, size: usize) -> Result<Vec<u8>, ScanError> {
        self.admit(offset, size)?;
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(size)
            .map_err(|_| ScanError::Limit)?;
        bytes.resize(size, 0);
        self.read_exact_at(offset, &mut bytes)?;
        Ok(bytes)
    }
    fn admit(&self, offset: u64, size: usize) -> Result<(), ScanError> {
        self.check()?;
        if offset
            .checked_add(size as u64)
            .is_none_or(|end| end > self.length)
        {
            return Err(ScanError::Invalid);
        }
        if size as u64 > self.remaining {
            return Err(ScanError::Limit);
        }
        Ok(())
    }
    pub(crate) fn read_exact_at(&mut self, offset: u64, bytes: &mut [u8]) -> Result<(), ScanError> {
        self.admit(offset, bytes.len())?;
        let pos = self.base.checked_add(offset).ok_or(ScanError::Invalid)?;
        let end = pos
            .checked_add(bytes.len() as u64)
            .ok_or(ScanError::Invalid)?;
        let mut filled = 0;
        while filled < bytes.len() {
            self.check()?;
            let cursor = pos + filled as u64;
            let (until, shift) = self
                .gaps
                .range(..=cursor)
                .next_back()
                .map_or((0, 0), |(_, v)| *v);
            if cursor < until {
                let count = (end.min(until) - cursor) as usize;
                bytes[filled..filled + count].fill(0);
                self.remaining -= count as u64;
                filled += count;
                continue;
            }
            let next = self
                .gaps
                .range(cursor..end)
                .next()
                .map_or(end, |(&key, _)| key);
            self.source
                .seek(SeekFrom::Start(cursor - shift))
                .map_err(source_error)?;
            let count = match self.source.read(&mut bytes[filled..(next - pos) as usize]) {
                Err(error) if error.get_ref().is_some_and(|error| error.is::<ScanError>()) => {
                    return Err(source_error(error));
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                result => result.map_err(source_error)?,
            };
            if count == 0 {
                return Err(ScanError::Invalid);
            }
            self.remaining -= count as u64;
            filled += count;
        }
        if !self.patches.is_empty() && !bytes.is_empty() {
            for (&start, block) in self.patches.range((pos & !4095)..end) {
                let a = start.max(pos);
                let b = (start + 4096).min(end);
                bytes[(a - pos) as usize..(b - pos) as usize]
                    .copy_from_slice(&block[(a - start) as usize..(b - start) as usize]);
            }
        }
        Ok(())
    }
}

impl IndexBuilder<'_> {
    pub(crate) fn new(format: Format, limits: ScanLimits) -> Self {
        Self {
            format,
            limits,
            sink: None,
            window: Window::default(),
            records: Vec::new(),
            names: 0,
            display: 0,
            extents: 0,
            inline: 0,
        }
    }
    pub(crate) fn disk_window(&mut self, request: Option<&[u32]>) -> Result<(), ScanError> {
        match request {
            None => {}
            Some([]) => self.window.roots = true,
            Some(&[0, id, skip, mode])
                if id <= 128
                    && mode <= 257
                    && skip as usize <= xdzip_codec_api::MAX_IMAGE_ENTRIES =>
            {
                self.window.paging = true;
                self.window.skip = skip as usize;
                self.window.selected = id;
                self.window.depth = mode.checked_sub(1).filter(|&n| n > 0);
            }
            _ => return Err(ScanError::Invalid),
        }
        Ok(())
    }
    pub(crate) fn descend(&self, depth: u32) -> bool {
        self.window.depth.is_none_or(|limit| depth < limit)
    }
    pub(crate) fn checkpoint(&self) -> (usize, Window) {
        (self.records.len(), self.window)
    }
    pub(crate) fn damaged(&mut self, checkpoint: (usize, Window)) -> Result<(), ScanError> {
        self.records.truncate(checkpoint.0);
        self.window = checkpoint.1;
        if !self.window.omitted {
            let entry = &mut self.records.last_mut().ok_or(ScanError::Invalid)?.entry;
            entry.warning = true;
            if let Some(text) = &mut entry.details.attributes {
                if text.len() > 118 {
                    text.clear();
                }
                text.push_str(" / Damaged");
            }
        }
        Ok(())
    }
    pub(crate) fn push(&mut self, node: Node) -> Result<(), ScanError> {
        self.push_with_origin(node, false)
    }
    pub(crate) fn describe(&mut self, text: String) -> Result<(), ScanError> {
        if self.window.omitted || self.window.hide_files {
            return Ok(());
        }
        if text.len() > 128 {
            return Err(ScanError::Limit);
        }
        self.records
            .last_mut()
            .ok_or(ScanError::Invalid)?
            .entry
            .details
            .attributes = Some(text);
        Ok(())
    }
    pub(crate) fn push_unlabelled(&mut self, node: Node) -> Result<(), ScanError> {
        self.push_with_origin(node, true)
    }
    fn push_with_origin(&mut self, node: Node, unlabelled_name: bool) -> Result<(), ScanError> {
        if self.window.paging {
            // Defer the flush until the next row so the last entry has its
            // attributes and checksum. Pages remain provisional until DONE.
            if self.records.len() == xdzip_codec_api::MAX_ENTRIES
                && let Some(sink) = &mut self.sink
            {
                sink(Index {
                    records: std::mem::take(&mut self.records),
                })?;
                self.names = 0;
                self.display = 0;
                self.extents = 0;
                self.inline = 0;
            }
            self.window.visited += 1;
            self.window.omitted = self.window.visited <= self.window.skip
                || self.records.len() >= xdzip_codec_api::MAX_ENTRIES;
            if self.window.omitted {
                return Ok(());
            }
        }
        if self.records.len()
            >= self
                .limits
                .entries
                .min(ScanLimits::for_catalog(self.format).entries)
            || node.name.len() > self.limits.name_bytes.min(4096)
        {
            return Err(ScanError::Limit);
        }
        self.names = self
            .names
            .checked_add(node.name.len())
            .ok_or(ScanError::Limit)?;
        self.extents = self
            .extents
            .checked_add(node.extents.len())
            .ok_or(ScanError::Limit)?;
        if self.names > self.limits.total_name_bytes || self.extents > 1_000_000 {
            return Err(ScanError::Limit);
        }
        let mut total = 0u64;
        for extent in &node.extents {
            let length = match extent {
                Extent::Ntfs(u) => u.len as u64,
                Extent::Ghost(g) => g.len as u64,
                Extent::GhostRun(run) => run.len,
                Extent::Resource(r) => r.size,
                Extent::Data { length, .. } | Extent::Zero { length } => *length,
                Extent::Inline(bytes) => {
                    self.inline = self
                        .inline
                        .checked_add(bytes.len())
                        .ok_or(ScanError::Limit)?;
                    bytes.len() as u64
                }
            };
            total = total.checked_add(length).ok_or(ScanError::Invalid)?;
        }
        if self.inline > 64 * 1024 * 1024 {
            return Err(ScanError::Limit);
        }
        if !node.link && !node.special && total != node.size {
            return Err(ScanError::Invalid);
        }
        if node.directory && node.size != 0 {
            return Err(ScanError::Invalid);
        }
        let text = std::str::from_utf8(&node.name);
        let valid_utf8 = text.is_ok();
        let display_name = if unlabelled_name {
            String::new()
        } else {
            text.map(display)
                .unwrap_or_else(|_| escaped_bytes(&node.name))
        };
        self.display = self
            .display
            .checked_add(display_name.len())
            .ok_or(ScanError::Limit)?;
        if self.display > self.limits.display_name_bytes {
            return Err(ScanError::Limit);
        }
        let warning = node.special
            || (!unlabelled_name
                && xdzip_domain::path::extraction_components(&node.name, node.directory).is_none());
        let entry = Entry {
            details: Default::default(),
            format: self.format,
            id: EntryId::try_from(self.records.len() as u64 + 1).map_err(|_| ScanError::Limit)?,
            raw_name: node.name,
            decoded_name: None,
            name_encoding: if valid_utf8 || unlabelled_name {
                NameEncoding::Utf8
            } else {
                NameEncoding::Unresolved
            },
            display_name,
            directory: node.directory,
            link: node.link,
            unix_mode: 0,
            size: node.size,
            size_known: true,
            packed_size: node.size,
            method: 0,
            modified_dos: node.modified_dos,
            encrypted: false,
            password_supported: false,
            warning,
        };
        self.records.push(Record {
            entry,
            extents: node.extents,
            ghost_crc: None,
            unlabelled_name,
        });
        Ok(())
    }
    pub(crate) fn push_ghost(&mut self, node: Node, crc: Option<u32>) -> Result<(), ScanError> {
        if self.window.hide_files {
            return Ok(());
        }
        self.push(node)?;
        if !self.window.omitted {
            self.records.last_mut().ok_or(ScanError::Invalid)?.ghost_crc = crc;
        }
        Ok(())
    }
    pub(crate) fn finish(self) -> Index {
        Index {
            records: self.records,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::OpticalCodec;
    use std::io::{Cursor, Read, Seek};
    use xdzip_codec_api::MetadataCodec;

    struct FaultOnce<'a> {
        source: Cursor<&'a [u8]>,
        before_error: usize,
        failure: Option<io::Error>,
        cancel_on_error: Option<&'a Cancellation>,
        calls: usize,
        read: usize,
    }
    impl Read for FaultOnce<'_> {
        fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
            self.calls += 1;
            if self.before_error == 0
                && let Some(error) = self.failure.take()
            {
                if let Some(control) = self.cancel_on_error {
                    control.cancel();
                }
                return Err(error);
            }
            let mut count = output.len().min(3);
            if self.failure.is_some() {
                count = count.min(self.before_error);
            }
            let read = self.source.read(&mut output[..count])?;
            self.before_error = self.before_error.saturating_sub(read);
            self.read += read;
            Ok(read)
        }
    }
    impl Seek for FaultOnce<'_> {
        fn seek(&mut self, offset: SeekFrom) -> io::Result<u64> {
            self.source.seek(offset)
        }
    }
    impl ReadSource for FaultOnce<'_> {}

    fn iso_fixture() -> Vec<u8> {
        let mut image = Vec::new();
        xdzip_compression::GzipReader::new(Cursor::new(include_bytes!(
            "../../../tests/fixtures/cab-iso/iso9660.iso.gz"
        )))
        .take(57_345)
        .read_to_end(&mut image)
        .unwrap();
        assert_eq!(image.len(), 57_344);
        image
    }

    #[test]
    fn typed_source_errors_survive_interrupted_io_before_index_publication() {
        let image = iso_fixture();
        let codec = OpticalCodec {
            format: Format::Iso,
        };
        let control = Cancellation::default();
        for error in [
            ScanError::Cancelled,
            ScanError::Limit,
            ScanError::SourceChanged,
            ScanError::Io,
        ] {
            for kind in [io::ErrorKind::Other, io::ErrorKind::Interrupted] {
                for prefix in [0, 3] {
                    let mut source = FaultOnce {
                        source: Cursor::new(image.as_slice()),
                        before_error: prefix,
                        failure: Some(io::Error::new(kind, error)),
                        cancel_on_error: None,
                        calls: 0,
                        read: 0,
                    };
                    assert_eq!(
                        codec.scan(&mut source, &control, ScanLimits::default()),
                        Err(error)
                    );
                    assert_eq!(source.read, prefix);
                    assert_eq!(source.calls, if prefix == 0 { 1 } else { 2 });
                }
            }
        }
    }

    #[test]
    fn bare_interruption_preserves_complete_iso_index_and_partial_read_budget() {
        let image = iso_fixture();
        let codec = OpticalCodec {
            format: Format::Iso,
        };
        let control = Cancellation::default();
        let expected = codec
            .scan(&mut Cursor::new(&image), &control, ScanLimits::default())
            .unwrap();
        assert!(!expected.is_empty());
        for prefix in [0, 3] {
            let mut source = FaultOnce {
                source: Cursor::new(image.as_slice()),
                before_error: prefix,
                failure: Some(io::ErrorKind::Interrupted.into()),
                cancel_on_error: None,
                calls: 0,
                read: 0,
            };
            assert_eq!(
                codec
                    .scan(&mut source, &control, ScanLimits::default())
                    .unwrap(),
                expected
            );
        }
        let mut source = FaultOnce {
            source: Cursor::new(image.as_slice()),
            before_error: 3,
            failure: Some(io::ErrorKind::Interrupted.into()),
            cancel_on_error: None,
            calls: 0,
            read: 0,
        };
        {
            let mut reader = ImageReader::new(&mut source, &control, 6).unwrap();
            assert_eq!(reader.read_at(0, 6).unwrap(), image[..6]);
            assert_eq!(reader.read_at(6, 1), Err(ScanError::Limit));
        }
        assert_eq!((source.calls, source.read), (3, 6));
    }

    #[test]
    fn cancellation_during_bare_interruption_stops_before_another_source_read() {
        let control = Cancellation::default();
        let mut source = FaultOnce {
            source: Cursor::new(b"partial-read-data".as_slice()),
            before_error: 3,
            failure: Some(io::ErrorKind::Interrupted.into()),
            cancel_on_error: Some(&control),
            calls: 0,
            read: 0,
        };
        let mut output = [0; 6];
        {
            let mut reader = ImageReader::new(&mut source, &control, 6).unwrap();
            assert_eq!(
                reader.read_exact_at(0, &mut output),
                Err(ScanError::Cancelled)
            );
        }
        assert_eq!(&output[..3], b"par");
        assert_eq!((source.calls, source.read), (2, 3));
    }
}
