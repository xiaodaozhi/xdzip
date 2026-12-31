//! Authenticate the complete original before any protected rewrite.
use super::{Control, Job, Snapshot, Verify, codec, creation, emit, extraction};
use crate::task_interaction::{Interaction, decoding};
use std::time::Instant;
use xdzip_codec_api::{Entry, Format, ReadSource, ScanError};

pub(crate) fn protected_rewrite(format: Format, rows: &[Entry]) -> bool {
    match format {
        Format::Zip => xdzip_codec_zip::protected_rewrite(rows),
        // Streamless files and directories have no payload to protect in 7z.
        Format::SevenZip => {
            rows.iter().any(|row| row.size > 0)
                && rows.iter().all(|row| {
                    if row.encrypted {
                        row.password_supported
                            && row.details.encryption.as_deref() == Some("AES-256")
                    } else {
                        row.size == 0
                    }
                })
        }
        _ => false,
    }
}

pub(super) struct Protection {
    pub password: Option<extraction::Password>,
    pub encrypt_headers: bool,
    pub digests: Vec<blake3::Hash>,
}

// A supplied password alone says nothing about whether names were hidden.
// Check the reader's actual behavior before and after writing.
pub(super) fn headers(
    format: Format,
    source: &mut dyn ReadSource,
    control: &Control,
) -> Result<bool, &'static str> {
    if format != Format::SevenZip {
        return Ok(false);
    }
    match codec(format).scan(source, &control.cancel, crate::formats::limits(format)) {
        Ok(_) => Ok(false),
        Err(ScanError::PasswordRequired) => Ok(true),
        Err(ScanError::Cancelled) => Err("cancelled"),
        Err(_) => Err("integrity_error"),
    }
}

pub(super) fn verify_source(
    job: &mut Job,
    mut capture: Option<&mut xdzip_io::Stage>,
    control: &Control,
    stats: &mut Snapshot,
    start: Instant,
    publish: &mut dyn FnMut(Snapshot),
) -> Result<Option<Protection>, &'static str> {
    let encrypted = job.rows.iter().any(|row| row.encrypted);
    if !encrypted && capture.is_none() && job.volume_output.is_none() {
        return Ok(None);
    }
    if encrypted && !protected_rewrite(job.format, &job.rows) {
        return Err("unsupported_encryption");
    }
    if capture.is_some() && job.format == Format::Zip {
        xdzip_codec_zip::ZipCodec
            .validate_rebuild(&mut job.source, &job.rows, &control.cancel)
            .map_err(|error| match error {
                xdzip_codec_api::encode::EncodeError::Cancelled => "cancelled",
                xdzip_codec_api::encode::EncodeError::Limit => "resource_limit",
                xdzip_codec_api::encode::EncodeError::Unsupported => "unsupported_feature",
                _ => "integrity_error",
            })?;
    }
    let password = if encrypted {
        Some(match job.password.take() {
            Some(password) => password,
            None => {
                let name = job
                    .source
                    .display_path()
                    .file_name()
                    .ok_or("source_changed")?;
                Interaction::destination_password(
                    &name.to_string_lossy(),
                    control,
                    stats,
                    start,
                    publish,
                )?
            }
        })
    } else {
        None
    };
    if password
        .as_ref()
        .is_some_and(|p| !creation::Password::valid(p.expose()))
    {
        return Err("invalid_password");
    }
    let encrypt_headers = headers(job.format, &mut job.source, control)?;
    let secret = password.as_ref().map(|p| p.expose());
    let mut reader = codec(job.format)
        .open_payload_with_password(&mut job.source, &job.rows, &control.cancel, secret)
        .map_err(decoding)?;
    let work = std::cell::Cell::new(0);
    let mut digests = Vec::with_capacity(job.rows.len());
    // Include replaced and deleted entries. A different password on even one
    // of them must abort the entire transaction before any output is staged.
    for row in job.rows.iter() {
        control.cancel.check().map_err(|_| "cancelled")?;
        if row.size > 8 * 1024 * 1024 * 1024 {
            return Err("resource_limit");
        }
        if row.directory {
            digests.push(blake3::hash(&[]));
            continue;
        }
        stats.current.clone_from(&row.display_name);
        emit(stats, start, publish);
        let mut sink = Verify {
            capture: capture.as_deref_mut(),
            digest: Some(Box::new(blake3::Hasher::new())),
            original: None,
            work: &work,
            bytes: 0,
            limit: row.size,
            content: None,
        };
        reader
            .decode_with_password(row, &mut sink, &control.cancel, secret)
            .map_err(decoding)?;
        if sink.bytes != row.size {
            return Err("integrity_error");
        }
        digests.push(sink.digest.unwrap().finalize());
    }
    drop(reader);
    job.source.validate().map_err(|_| "source_changed")?;
    Ok(Some(Protection {
        password,
        encrypt_headers,
        digests,
    }))
}
