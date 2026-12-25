//! Bounded ordinary-container rewrite, preserving physical identity and raw properties.
use crate::encode::{self, Emit, FileProperties, FileSource, TASK_LIMIT};
use crate::{DecodeLimits, SevenZipCodec, payload::Payload, read_index};
use xdzip_codec_api::encode::{
    EncodeEntry, EncodeError, EncodeInput, EncodeProgress, RewriteCodec, RewriteInput,
    RewriteOutput,
};
use xdzip_codec_api::payload::{DecodeError, DecodedSink};
use xdzip_codec_api::{Cancellation, Entry, ReadSource, ScanLimits};

struct Retained {
    physical: usize,
    more_in_folder: bool,
}
// Only reproduce the writer's protection profile. Fresh IVs are generated on encode.
pub(super) fn compatible_folder(folder: &crate::Folder) -> bool {
    let mut aes = folder
        .coders
        .iter()
        .filter(|coder| coder.method.as_bytes() == [0x06, 0xf1, 0x07, 0x01]);
    aes.next().is_some_and(|coder| {
        crate::crypto::AesProperties::parse(&coder.properties)
            .is_ok_and(|profile| profile.matches_writer())
    }) && aes.next().is_none()
}

struct Rebuild<'a> {
    password: Option<&'a str>,
    reader: Payload<'a>,
    rows: &'a [Entry],
    kept: Vec<Retained>,
    additions: &'a dyn EncodeInput,
    remaining: u64,
}
impl FileSource for Rebuild<'_> {
    fn stream(
        &mut self,
        index: usize,
        size: u64,
        control: &Cancellation,
        emit: &mut Emit<'_>,
    ) -> Result<(), EncodeError> {
        let Some(kept) = self.kept.get(index) else {
            return self
                .additions
                .stream(index - self.kept.len(), size, control, emit);
        };
        let mut sink = Forward {
            remaining: &mut self.remaining,
            credit: 0,
            emit,
            failure: None,
        };
        self.reader
            .decode_retained(
                &self.rows[kept.physical],
                &mut sink,
                kept.more_in_folder,
                self.password,
            )
            .map_err(|error| sink.failure.unwrap_or_else(|| encode::decode_error(error)))
    }
}

struct Forward<'a, 'b> {
    remaining: &'a mut u64,
    credit: u64,
    emit: &'a mut Emit<'b>,
    failure: Option<EncodeError>,
}
impl Forward<'_, '_> {
    fn charge(&mut self, count: u64) -> Result<(), DecodeError> {
        *self.remaining = self
            .remaining
            .checked_sub(count)
            .ok_or(DecodeError::Limit)?;
        Ok(())
    }
    fn append(&mut self, bytes: &[u8]) -> Result<(), DecodeError> {
        (self.emit)(bytes).map_err(|error| {
            self.failure = Some(error);
            DecodeError::Output
        })
    }
}
impl DecodedSink for Forward<'_, '_> {
    fn write_chunk(&mut self, bytes: &[u8]) -> Result<(), DecodeError> {
        self.charge(bytes.len() as u64)?;
        self.append(bytes)
    }
    fn charge_skipped(&mut self, bytes: u64) -> Result<(), DecodeError> {
        self.charge(bytes)?;
        // Only the latest terminal chunk can be delivered. Skipped solid
        // bytes consume the shared work budget but confer no later credit.
        self.credit = bytes;
        Ok(())
    }
    fn write_precharged_chunk(&mut self, bytes: &[u8]) -> Result<(), DecodeError> {
        self.credit = self
            .credit
            .checked_sub(bytes.len() as u64)
            .ok_or(DecodeError::Integrity)?;
        self.append(bytes)
    }
}
impl RewriteCodec for SevenZipCodec {
    fn rewrite(
        &self,
        original: &mut dyn ReadSource,
        input: RewriteInput<'_>,
        output: &mut dyn RewriteOutput,
        cancel: &Cancellation,
        progress: &mut dyn FnMut(EncodeProgress<'_>),
    ) -> Result<(), EncodeError> {
        cancel.check().map_err(encode::scan_error)?;
        if original
            .volume_lengths()
            .is_some_and(|volumes| volumes.len() > 1)
        {
            return Err(EncodeError::Unsupported);
        }
        let password = input.settings.password;
        let protected = password.is_some();
        let index = read_index(original, cancel, ScanLimits::default(), password)
            .map_err(encode::scan_error)?;
        if index.rows.len() != input.keep.len()
            || !input.renames.is_empty() && index.rows.len() != input.renames.len()
            || index.has_archive_properties
            || index.rewrite_headers != Some(input.settings.encrypt_headers)
            || (protected
                && (!index.rows.iter().any(|row| row.size > 0)
                    || !(index
                        .rows
                        .iter()
                        .zip(input.keep)
                        .any(|(row, keep)| *keep && row.size > 0)
                        || input.additions.entries().iter().any(|entry| entry.size > 0))))
            || index
                .rows
                .iter()
                .any(|row| (row.size > 0 && row.encrypted != protected) || row.link || row.warning)
            || index.files.iter().any(|file| {
                file.anti
                    || file
                        .attributes
                        .is_some_and(|attributes| attributes & 0x400 != 0)
            })
            || index.streams.folders.iter().any(|folder| {
                if protected {
                    !compatible_folder(folder)
                } else {
                    folder.encrypted()
                }
            })
        {
            return Err(EncodeError::Unsupported);
        }
        let kept = input.keep.iter().filter(|keep| **keep).count();
        let count = kept
            .checked_add(input.additions.entries().len())
            .ok_or(EncodeError::Limit)?;
        if count > xdzip_codec_api::MAX_ENTRIES {
            return Err(EncodeError::Limit);
        }
        let mut entries = Vec::new();
        entries
            .try_reserve_exact(count)
            .map_err(|_| EncodeError::Limit)?;
        let mut retained: Vec<Retained> = Vec::new();
        retained
            .try_reserve_exact(kept)
            .map_err(|_| EncodeError::Limit)?;
        let mut previous: Option<(usize, usize)> = None;
        let mut properties = Vec::new();
        properties
            .try_reserve_exact(count)
            .map_err(|_| EncodeError::Limit)?;
        for (physical, row) in index.rows.iter().enumerate() {
            cancel.check().map_err(encode::scan_error)?;
            if !input.keep[physical] {
                continue;
            }
            let rename = input.renames.get(physical).and_then(Option::as_deref);
            let name = rename.map_or_else(
                || std::str::from_utf8(row.name_bytes()).map_err(|_| EncodeError::Invalid),
                Ok,
            )?;
            let name = if row.directory {
                name.strip_suffix('/').unwrap_or(name)
            } else {
                name
            };
            entries.push(EncodeEntry {
                name: name.to_owned(),
                directory: row.directory,
                size: row.size,
                modified_unix: 0,
            });
            let file = &index.files[physical];
            if let Some(data) = &file.data {
                if let Some((ordinal, folder)) = previous {
                    retained[ordinal].more_in_folder = folder == data.folder;
                }
                previous = Some((retained.len(), data.folder));
            }
            retained.push(Retained {
                physical,
                more_in_folder: false,
            });
            properties.push(FileProperties {
                attributes: file.attributes,
                creation_time: file.creation_time,
                access_time: file.access_time,
                modified_time: file.modified_time,
            });
        }
        // Reserve additions once so skipped solid bytes and retained data
        // cannot consume their share of the cumulative task allowance.
        let mut remaining = TASK_LIMIT;
        for entry in input.additions.entries() {
            cancel.check().map_err(encode::scan_error)?;
            remaining = remaining
                .checked_sub(entry.size)
                .ok_or(EncodeError::Limit)?;
            entries.push(entry.clone());
            properties.push(FileProperties::new(entry));
        }
        let plan = encode::admit(&entries, input.settings)?;
        // Decoder dictionaries coexist with the live encoder. Keep both
        // within the worker budget, independently of the logical file sizes.
        let limits = DecodeLimits {
            memory_bytes: plan.decoder_memory,
            ..DecodeLimits::default()
        };
        let rows = index.rows;
        drop(index.streams);
        drop(index.files);
        let reader = Payload::open_with_limits(original, &rows, cancel, password, limits)
            .map_err(encode::decode_error)?;
        let mut rebuild = Rebuild {
            password,
            reader,
            rows: &rows,
            kept: retained,
            additions: input.additions,
            remaining,
        };
        encode::encode_internal(
            plan,
            &mut rebuild,
            &mut { output },
            cancel,
            progress,
            Some(&properties),
        )
    }
}
#[cfg(test)]
#[path = "rewrite_tests.rs"]
mod tests;
