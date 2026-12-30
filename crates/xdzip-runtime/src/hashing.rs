//! Streaming checksums over selected files or verified archive payloads.
mod discovery;
pub(crate) mod manifest;
use crate::{
    Archive,
    extraction::{MAX_FILE_BYTES, MAX_TASK_BYTES, auxiliary::AuxiliaryBudget},
    task_interaction::{decoding, entry_rejection},
};
use manifest::{Report, check};
use sha2::Digest;
use std::{
    io::Read,
    path::{Path, PathBuf},
};
use xdzip_codec_api::{
    Cancellation,
    payload::{DecodeError, DecodedSink},
};
use xdzip_io::{InputTree, ManifestRoot};
use zeroize::Zeroizing;
type Result<T> = std::result::Result<T, &'static str>;

/// A single algorithm per manifest. An empty check/output path means no such action.
#[derive(Default)]
pub struct Request {
    /// Existing archive session. Omit to read local files.
    pub session: Option<u64>,
    /// Archive file, directory or frozen query selectors. Empty means all files.
    pub selectors: Vec<String>,
    /// Local files and directories, or an explicit verification root.
    pub inputs: Vec<String>,
    /// Algorithm name, defaulting to SHA-256 or CRC32 for SFV.
    pub algorithm: String,
    /// Discover named candidates or verify one session-scoped candidate in check.
    pub discover: bool,
    /// Existing manifest to check.
    pub check: String,
    /// New manifest to create exclusively.
    pub output: String,
}
impl Request {
    pub(crate) fn bytes(&self) -> usize {
        self.inputs
            .iter()
            .chain(&self.selectors)
            .map(|s| s.capacity() + 24)
            .sum::<usize>()
            + self.algorithm.capacity()
            + self.output.capacity()
            + self.check.capacity()
    }
    pub(crate) fn bounded(&self) -> bool {
        let path = |s: &str| s.len() <= 4096 && !s.contains('\0') && Path::new(s).is_absolute();
        if self.discover {
            return self.session.is_some_and(|s| s != 0)
                && self.selectors.is_empty()
                && self.inputs.is_empty()
                && self.output.is_empty()
                && self.algorithm.len() <= 16
                && self.check.len() <= 4112;
        }
        self.algorithm.len() <= 16
            && (self.output.is_empty() || path(&self.output))
            && (self.check.is_empty()
                || (path(&self.check)
                    && self.output.is_empty()
                    && self.selectors.is_empty()
                    && self.inputs.len() <= 1))
            && if let Some(id) = self.session {
                id != 0
                    && self.inputs.is_empty()
                    && self.selectors.len() <= 100_000
                    && self
                        .selectors
                        .iter()
                        .all(|s| !s.is_empty() && s.len() <= 96)
            } else {
                self.selectors.is_empty()
                    && self.inputs.len() <= 20_000
                    && self.inputs.iter().all(|s| path(s))
                    && (!self.inputs.is_empty() || !self.check.is_empty())
            }
    }
    pub(crate) fn run(self, archive: Option<&Archive>, cancel: &Cancellation) -> Result<Vec<u8>> {
        check(cancel)?;
        if !self.bounded() || self.session.is_some() != archive.is_some() {
            return Err("invalid_options");
        }
        if self.discover {
            let a = archive.ok_or("stale_session")?;
            a.source.validate().map_err(|_| "source_changed")?;
            let result = discovery::run(a, &self.check, cancel)?;
            a.source.validate().map_err(|_| "source_changed")?;
            if let Some(bytes) = result {
                return Ok(bytes);
            }
        }
        let mut report = Report::new(&self, cancel)?;
        if let Some(archive) = archive {
            archive.source.validate().map_err(|_| "source_changed")?;
            let selected = archive.resolve_query_selectors(&self.selectors, cancel)?;
            let view;
            let (active, indices) = if archive.disk.is_some() {
                view = archive.task_view(&selected, self.selectors.is_empty(), "", cancel)?;
                (&view, (0..view.rows.len()).collect())
            } else {
                (
                    archive,
                    crate::extraction::plan::member_indices(
                        archive,
                        &selected,
                        self.selectors.is_empty(),
                        cancel,
                    )?,
                )
            };
            hash_archive(active, indices, &mut report, cancel)?;
            archive.source.validate().map_err(|_| "source_changed")?;
        } else if !self.check.is_empty() {
            let path = self
                .inputs
                .first()
                .map(Path::new)
                .or_else(|| Path::new(&self.check).parent())
                .ok_or("unsafe_input")?;
            let root = ManifestRoot::open(path).map_err(|e| e.code())?;
            for name in report.names() {
                check(cancel)?;
                if let Some(mut reader) =
                    root.member(&manifest::path(&name)?).map_err(|e| e.code())?
                {
                    report.read(&name, &mut reader, cancel)?;
                }
            }
        } else {
            let paths: Vec<_> = self.inputs.iter().map(PathBuf::from).collect();
            let stop = || cancel.check().is_err();
            let tree = InputTree::scan(&paths, vec![], &stop).map_err(|e| e.code())?;
            let one_dir = paths.len() == 1 && tree.entries().first().is_some_and(|e| e.directory);
            for (idx, entry) in tree.entries().iter().enumerate() {
                check(cancel)?;
                if entry.directory {
                    continue;
                }
                let name = if one_dir {
                    entry.name.split_once('/').ok_or("unsafe_name")?.1
                } else {
                    &entry.name
                };
                let mut reader = tree.open(idx).map_err(|e| e.code())?;
                report.read(name, &mut reader, cancel)?;
            }
            tree.validate(&stop).map_err(|e| e.code())?;
        }
        report.finish(cancel)
    }
}

enum Hash {
    Manifest(Vec<u8>),
    Crc(crc32fast::Hasher),
    Md5(md5::Md5),
    Sha1(sha1::Sha1),
    Sha256(sha2::Sha256),
    Sha512(sha2::Sha512),
    Blake(Box<blake3::Hasher>),
}
impl Hash {
    fn new(algorithm: &str) -> Result<Self> {
        Ok(match algorithm {
            "crc32" => Self::Crc(crc32fast::Hasher::new()),
            "md5" => Self::Md5(Default::default()),
            "sha1" => Self::Sha1(Default::default()),
            "sha256" => Self::Sha256(Default::default()),
            "sha512" => Self::Sha512(Default::default()),
            "blake3" => Self::Blake(Box::default()),
            _ => return Err("invalid_algorithm"),
        })
    }
    fn update(&mut self, data: &[u8]) {
        match self {
            Self::Manifest(v) => v.extend_from_slice(data),
            Self::Crc(v) => v.update(data),
            Self::Md5(v) => md5::Digest::update(v, data),
            Self::Sha1(v) => sha1::Digest::update(v, data),
            Self::Sha256(v) => v.update(data),
            Self::Sha512(v) => v.update(data),
            Self::Blake(v) => {
                v.update(data);
            }
        }
    }
    fn finish(self) -> String {
        fn hex(data: &[u8]) -> String {
            const HEX: &[u8] = b"0123456789abcdef";
            let mut out = String::with_capacity(data.len() * 2);
            for byte in data {
                out.push(HEX[(byte >> 4) as usize] as char);
                out.push(HEX[(byte & 15) as usize] as char);
            }
            out
        }
        match self {
            Self::Manifest(_) => unreachable!("manifest input has no digest"),
            Self::Crc(v) => format!("{:08x}", v.finalize()),
            Self::Md5(v) => hex(&md5::Digest::finalize(v)),
            Self::Sha1(v) => hex(&sha1::Digest::finalize(v)),
            Self::Sha256(v) => format!("{:x}", v.finalize()),
            Self::Sha512(v) => format!("{:x}", v.finalize()),
            Self::Blake(v) => v.finalize().to_hex().to_string(),
        }
    }
    fn read(
        mut self,
        reader: &mut impl Read,
        remaining: &mut u64,
        cancel: &Cancellation,
    ) -> Result<String> {
        let mut buf = Zeroizing::new(vec![0u8; 65536]);
        let mut size = 0u64;
        loop {
            check(cancel)?;
            let n = reader.read(&mut buf).map_err(|_| "source_io")?;
            if n == 0 {
                break;
            }
            size += n as u64;
            if size > MAX_FILE_BYTES {
                return Err("resource_limit");
            }
            *remaining = remaining.checked_sub(n as u64).ok_or("resource_limit")?;
            self.update(&buf[..n]);
        }
        check(cancel)?;
        Ok(self.finish())
    }
}

struct Sink<'a> {
    hash: Hash,
    left: Option<u64>,
    bytes: u64,
    work: &'a mut u64,
    auxiliary: &'a mut AuxiliaryBudget,
    cancel: &'a Cancellation,
}
impl DecodedSink for Sink<'_> {
    fn charge_skipped(&mut self, n: u64) -> std::result::Result<(), DecodeError> {
        self.cancel.check().map_err(|_| DecodeError::Cancelled)?;
        *self.work = self.work.checked_sub(n).ok_or(DecodeError::Limit)?;
        Ok(())
    }
    fn charge_auxiliary(&mut self, n: u64) -> std::result::Result<(), DecodeError> {
        self.cancel.check().map_err(|_| DecodeError::Cancelled)?;
        self.auxiliary.charge(n)
    }
    fn write_chunk(&mut self, data: &[u8]) -> std::result::Result<(), DecodeError> {
        let n = data.len() as u64;
        self.charge_skipped(n)?;
        self.bytes += n;
        if self.bytes > MAX_FILE_BYTES {
            return Err(DecodeError::Limit);
        }
        if let Some(left) = self.left.as_mut() {
            *left = left.checked_sub(n).ok_or(DecodeError::Integrity)?;
        }
        if matches!(self.hash, Hash::Manifest(_)) && self.bytes > manifest::LIMIT as u64 {
            return Err(DecodeError::Limit);
        }
        self.hash.update(data);
        Ok(())
    }
}

fn hash_archive(
    a: &Archive,
    indices: Vec<usize>,
    report: &mut Report,
    cancel: &Cancellation,
) -> Result<()> {
    let mut source = a.source.fork().map_err(|_| "source_changed")?;
    let mut decoder = if a.payload_subset && a.format == xdzip_codec_api::Format::Zip {
        xdzip_codec_zip::ZipCodec.open_selected_payload(source.file(), &a.rows, cancel)
    } else {
        crate::formats::open_payload(
            a.format,
            source.file(),
            &a.rows,
            cancel,
            a.password.as_ref(),
        )
    }
    .map_err(decoding)?;
    let mut work = MAX_TASK_BYTES;
    let mut auxiliary = AuxiliaryBudget::default();
    for idx in indices {
        check(cancel)?;
        let e = &a.rows[idx];
        let name = &e.display_name;
        if e.directory || !report.wanted(name) {
            continue;
        }
        if let Some(reason) = entry_rejection(e) {
            return Err(reason);
        }
        if e.link || e.warning || !e.payload_supported() {
            return Err("unsafe_input");
        }
        if e.size_known && e.size > MAX_FILE_BYTES {
            return Err("resource_limit");
        }
        report.admit(name)?;
        let mut sink = Sink {
            hash: Hash::new(&report.algorithm)?,
            left: e.size_known.then_some(e.size),
            bytes: 0,
            work: &mut work,
            auxiliary: &mut auxiliary,
            cancel,
        };
        decoder
            .decode_with_password(
                e,
                &mut sink,
                cancel,
                a.password.as_ref().map(|p| p.expose()),
            )
            .map_err(decoding)?;
        if sink.left.is_some_and(|n| n != 0) {
            return Err("integrity_error");
        }
        report.record(name, sink.hash.finish());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancelling_between_chunks_never_returns_a_partial_digest() {
        struct CancelOnRead<'a>(&'a Cancellation);
        impl Read for CancelOnRead<'_> {
            fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
                self.0.cancel();
                buffer[0] = 1;
                Ok(1)
            }
        }
        let cancel = Cancellation::default();
        let mut budget = MAX_TASK_BYTES;
        assert_eq!(
            Hash::new("sha256")
                .unwrap()
                .read(&mut CancelOnRead(&cancel), &mut budget, &cancel),
            Err("cancelled")
        );
        assert_eq!(budget, MAX_TASK_BYTES - 1);
        assert_eq!(Request::default().run(None, &cancel), Err("cancelled"));
    }

    #[test]
    fn cancelled_decoder_refuses_skipped_and_payload_bytes() {
        let cancel = Cancellation::default();
        let mut work = MAX_TASK_BYTES;
        let mut auxiliary = AuxiliaryBudget::default();
        let mut sink = Sink {
            hash: Hash::new("crc32").unwrap(),
            left: Some(4),
            bytes: 0,
            work: &mut work,
            auxiliary: &mut auxiliary,
            cancel: &cancel,
        };
        sink.write_chunk(b"ab").unwrap();
        cancel.cancel();
        assert_eq!(sink.write_chunk(b"cd"), Err(DecodeError::Cancelled));
        assert_eq!(sink.charge_skipped(1), Err(DecodeError::Cancelled));
        assert_eq!(sink.left, Some(2));
    }
}
