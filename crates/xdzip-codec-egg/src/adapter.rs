use crate::{Index, Reader, inspect};
use std::io::{ErrorKind, SeekFrom};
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
use xdzip_domain::identity::EntryId;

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
fn project(
    index: &Index,
    cancel: &Cancellation,
    limits: ScanLimits,
) -> Result<Vec<Entry>, ScanError> {
    cancel.check()?;
    let mut sample = NameSample::default();
    for record in &index.records {
        cancel.check()?;
        sample.observe_bytes(&record.raw_name);
    }
    let resolution = sample.finish(false);
    let mut rows = Vec::new();
    rows.try_reserve_exact(index.records.len())
        .map_err(|_| ScanError::Limit)?;
    let mut retained = 0usize;
    for (at, record) in index.records.iter().enumerate() {
        cancel.check()?;
        let (decoded_name, name_encoding, display_name, name_warning) =
            if let Some((text, encoding)) = resolution.decode_unmarked(&record.raw_name) {
                let text = text.replace('\\', "/");
                if text.len() > limits.name_bytes.min(4096) {
                    return Err(ScanError::Limit);
                }
                let warning = names::suspicious(&text, false);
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
                layout_digest: (record.blocks.len() > 1).then_some(index.metadata_digest),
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
