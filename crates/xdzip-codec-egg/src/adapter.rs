use crate::header::FilenameEncoding;
use crate::{Index, Reader, inspect};
use std::collections::{HashMap, VecDeque};
use std::io::{ErrorKind, SeekFrom};
use std::sync::Arc;
use xdzip_codec_api::{
    Cancellation, Entry, Format, MetadataCodec, ReadSource, ScanError, ScanLimits,
    encode::{
        CreationCodec, EncodeError, EncodeInput, EncodeOutput, EncodeProgress, EncodeSettings,
        RewriteCodec, RewriteInput, RewriteOutput,
    },
    names::{self, NameEncoding, NameSample},
    payload::{DecodeError, DecodedSink, PayloadCodec, PayloadReader},
};
use xdzip_codec_deflate_member::source_error;
use xdzip_domain::{identity::EntryId, path::archive_components};

/// Independent read-only EGG profiles for ordinary non-solid files.
pub struct EggCodec;
impl EggCodec {
    /// Propose an EGG stream from its strong prefix, then require complete framing.
    pub fn candidate(
        source: &mut dyn ReadSource,
        cancel: &Cancellation,
    ) -> Result<bool, ScanError> {
        cancel.check()?;
        source
            .seek(SeekFrom::Start(0))
            .map_err(|e| source_error(&e))?;
        let mut magic = [0u8; 4];
        let mut used = 0usize;
        while used < magic.len() {
            cancel.check()?;
            match source.read(&mut magic[used..]) {
                Err(e) if e.kind() == ErrorKind::Interrupted && e.get_ref().is_none() => continue,
                Err(e) => return Err(source_error(&e)),
                Ok(0) => break,
                Ok(n) if n <= magic.len() - used => used += n,
                Ok(_) => return Err(ScanError::Io),
            }
        }
        source
            .seek(SeekFrom::Start(0))
            .map_err(|e| source_error(&e))?;
        Ok(used == 4 && magic == [0x45, 0x47, 0x47, 0x41])
    }
}

fn resolve_names(
    index: &Index,
    cancel: &Cancellation,
    limits: ScanLimits,
) -> Result<Vec<Option<(String, NameEncoding)>>, ScanError> {
    let mut sample = NameSample::default();
    let mut by_id = HashMap::new();
    by_id
        .try_reserve(index.records.len())
        .map_err(|_| ScanError::Limit)?;
    for (at, record) in index.records.iter().enumerate() {
        cancel.check()?;
        by_id
            .entry(record.file_id)
            .and_modify(|slot| *slot = None)
            .or_insert(Some(at));
        if record.filename_encoding == FilenameEncoding::Area(0) {
            sample.observe_bytes(&record.raw_name);
        }
    }
    let resolution = sample.finish(false);
    let mut retained = 0usize;
    let mut local = Vec::with_capacity(index.records.len());
    let mut resolved = vec![None; index.records.len()];
    let mut children = vec![Vec::<usize>::new(); index.records.len()];
    let mut parents = VecDeque::new();
    for (at, record) in index.records.iter().enumerate() {
        cancel.check()?;
        let decoded = match record.filename_encoding {
            FilenameEncoding::Utf8 => std::str::from_utf8(&record.raw_name)
                .ok()
                .map(|text| (text.to_owned(), NameEncoding::Utf8)),
            FilenameEncoding::Area(0) => resolution.decode_unmarked(&record.raw_name),
            FilenameEncoding::Area(932) => names::decode_legacy(&record.raw_name, "Shift_JIS")
                .map(|text| (text, NameEncoding::Legacy("Shift_JIS"))),
            FilenameEncoding::Area(949) => names::decode_legacy(&record.raw_name, "EUC-KR")
                .map(|text| (text, NameEncoding::Legacy("EUC-KR"))),
            FilenameEncoding::Area(_) | FilenameEncoding::Unavailable => None,
        }
        .map(|(text, encoding)| (text.replace('\\', "/"), encoding));
        let Some((mut text, encoding)) = decoded else {
            local.push(None);
            continue;
        };
        if record.directory && !text.ends_with('/') {
            text.push('/');
        }
        retained += text.capacity();
        if text.len() > limits.name_bytes.min(4096)
            || retained > limits.display_name_bytes.min(16 * 1024 * 1024)
        {
            return Err(ScanError::Limit);
        }
        if let Some(parent_id) = record.parent_id {
            if let Some(Some(parent)) = by_id.get(&parent_id)
                && index.records[*parent].directory
                && archive_components(text.as_bytes(), record.directory).is_some()
            {
                children[*parent].push(at);
                local.push(Some((text, encoding)));
            } else {
                local.push(None);
            }
        } else {
            parents.push_back(at);
            resolved[at] = Some((text, encoding));
            local.push(None);
        }
    }

    // Traverse from resolved roots. Cycles, missing IDs and duplicate IDs leave
    // dependent names unresolved without falling back to the extraction root.
    while let Some(parent) = parents.pop_front() {
        cancel.check()?;
        for &child in &children[parent] {
            cancel.check()?;
            let (directory, _) = resolved[parent]
                .as_ref()
                .expect("queued parent is resolved");
            if archive_components(directory.as_bytes(), true).is_none() {
                break;
            }
            let directory = directory
                .strip_suffix('/')
                .expect("decoded directory ends with a slash");
            let (name, encoding) = local[child].take().expect("linked child has a local name");
            let full_length = directory.len() + 1 + name.len();
            retained += full_length;
            if full_length > limits.name_bytes.min(4096)
                || retained > limits.display_name_bytes.min(16 * 1024 * 1024)
            {
                return Err(ScanError::Limit);
            }
            resolved[child] = Some((format!("{directory}/{name}"), encoding));
            parents.push_back(child);
        }
    }
    Ok(resolved)
}

fn project(
    index: &Index,
    cancel: &Cancellation,
    limits: ScanLimits,
) -> Result<Vec<Entry>, ScanError> {
    cancel.check()?;
    let resolved = resolve_names(index, cancel, limits)?;
    let mut rows = Vec::new();
    rows.try_reserve_exact(index.records.len())
        .map_err(|_| ScanError::Limit)?;
    let mut retained = 0usize;
    let mut layout_digest = None;
    for (at, (record, name)) in index.records.iter().zip(resolved).enumerate() {
        cancel.check()?;
        let (decoded_name, name_encoding, display_name, name_warning) =
            if let Some((text, encoding)) = name {
                let warning = archive_components(text.as_bytes(), record.directory).is_none();
                let display = names::display(&text);
                let decoded = (text.as_bytes() != record.raw_name).then_some(text);
                (decoded, encoding, display, warning)
            } else {
                (
                    None,
                    NameEncoding::Unresolved,
                    names::escaped_bytes(&record.raw_name),
                    true,
                )
            };
        retained = retained
            .checked_add(display_name.capacity())
            .and_then(|n| n.checked_add(decoded_name.as_ref().map_or(0, String::capacity)))
            .ok_or(ScanError::Limit)?;
        if retained > limits.display_name_bytes.min(16 * 1024 * 1024) {
            return Err(ScanError::Limit);
        }
        rows.push(Entry {
            details: xdzip_codec_api::EntryDetails {
                layout_digest: (record.solid || record.blocks.len() > 1).then(|| {
                    Arc::clone(layout_digest.get_or_insert_with(|| Arc::new(index.metadata_digest)))
                }),
                shared_packed_data: record.solid && !record.directory,
                encryption: record
                    .encryption
                    .as_ref()
                    .map(|profile| profile.name().to_owned()),
                rejection: if record.link || record.special_object {
                    Some(xdzip_codec_api::EntryRejection::Object)
                } else if !record.methods_supported() {
                    Some(xdzip_codec_api::EntryRejection::Method)
                } else {
                    None
                },
                crc: match record.blocks.as_slice() {
                    [block] => Some((block.crc32, 32)),
                    _ => None,
                },
                attributes: record.attributes.map(|value| {
                    xdzip_codec_api::display_dos_attributes(
                        record.directory || value & 0x80 != 0,
                        u32::from(value & 7),
                    )
                }),
                comment_region: record.comment_region,
                ..Default::default()
            },
            format: Format::Egg,
            id: EntryId::try_from(at as u64 + 1).map_err(|_| ScanError::Limit)?,
            raw_name: record.raw_name.clone(),
            decoded_name,
            name_encoding,
            display_name,
            directory: record.directory,
            link: record.link,
            unix_mode: 0,
            size: record.size,
            size_known: true,
            packed_size: record.packed_size,
            method: record.method,
            modified_dos: 0,
            encrypted: record.encrypted,
            password_supported: record.encryption.is_some() && record.payload_supported(),
            warning: name_warning || !record.payload_supported(),
        });
    }
    Ok(rows)
}
impl MetadataCodec for EggCodec {
    fn scan(
        &self,
        source: &mut dyn ReadSource,
        cancel: &Cancellation,
        limits: ScanLimits,
    ) -> Result<Vec<Entry>, ScanError> {
        project(&inspect(source, cancel, limits)?, cancel, limits)
    }
}
struct Payload<'a> {
    reader: Reader<'a>,
    rows: Vec<Entry>,
    failure: Option<DecodeError>,
}
impl PayloadCodec for EggCodec {
    fn open_payload<'a>(
        &self,
        source: &'a mut dyn ReadSource,
        snapshot: &[Entry],
        cancel: &'a Cancellation,
    ) -> Result<Box<dyn PayloadReader + 'a>, DecodeError> {
        let reader = Reader::fresh(source, cancel)?;
        let rows = project(reader.index(), cancel, ScanLimits::default()).map_err(|e| match e {
            ScanError::Cancelled => DecodeError::Cancelled,
            ScanError::Limit => DecodeError::Limit,
            _ => DecodeError::Integrity,
        })?;
        if rows != snapshot {
            return Err(DecodeError::Integrity);
        }
        Ok(Box::new(Payload {
            reader,
            rows,
            failure: None,
        }))
    }
}
impl PayloadReader for Payload<'_> {
    fn decode(
        &mut self,
        entry: &Entry,
        sink: &mut dyn DecodedSink,
        cancel: &Cancellation,
    ) -> Result<(), DecodeError> {
        self.decode_with_password(entry, sink, cancel, None)
    }
    fn decode_with_password(
        &mut self,
        entry: &Entry,
        sink: &mut dyn DecodedSink,
        cancel: &Cancellation,
        password: Option<&str>,
    ) -> Result<(), DecodeError> {
        if let Some(error) = self.failure {
            return Err(error);
        }
        let result = (|| {
            let at = usize::try_from(entry.id.get() - 1).map_err(|_| DecodeError::Integrity)?;
            if self.rows.get(at) != Some(entry) {
                return Err(DecodeError::Integrity);
            }
            if !entry.payload_supported() {
                return Err(DecodeError::Unsupported);
            }
            self.reader.decode_with_password(at, sink, cancel, password)
        })();
        if let Err(error) = result
            && !error.allows_password_retry()
        {
            self.failure = Some(error);
        }
        result
    }
}
impl CreationCodec for EggCodec {
    fn encode(
        &self,
        _: &dyn EncodeInput,
        _: &mut dyn EncodeOutput,
        _: EncodeSettings<'_>,
        _: &Cancellation,
        _: &mut dyn FnMut(EncodeProgress<'_>),
    ) -> Result<(), EncodeError> {
        Err(EncodeError::Unsupported)
    }
}
impl RewriteCodec for EggCodec {
    fn rewrite(
        &self,
        _: &mut dyn ReadSource,
        _: RewriteInput<'_>,
        _: &mut dyn RewriteOutput,
        _: &Cancellation,
        _: &mut dyn FnMut(EncodeProgress<'_>),
    ) -> Result<(), EncodeError> {
        Err(EncodeError::Unsupported)
    }
}
