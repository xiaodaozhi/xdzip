//! Whole-archive creation: input capabilities, streaming codec, validation and one commit.
use crate::extraction::{self, ConflictPolicy, Control, Prompt, Snapshot, Status, conversion};
use crate::formats::{codec, creation_format};
pub mod plan;
mod volumes;
use sha2::{Digest, Sha256};
use std::cell::Cell;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Instant, UNIX_EPOCH};
pub use volumes::VolumeOutput;
use xdzip_codec_api::Format;
use xdzip_codec_api::encode::CreationCodec;
use xdzip_codec_api::{
    Cancellation,
    encode::{EncodeEntry, EncodeError, EncodeInput, EncodeOutput, EncodeSettings},
    payload::{DecodeError, DecodedSink},
};
use xdzip_codec_zip::ZipCodec;
use xdzip_domain::path::PortablePath;
use xdzip_io::{ExistingFile, Grant, InputTree, OutputError, Stage};
use zeroize::Zeroizing;

/// Validated UTF-8 creation secret, redacted in Debug and zeroed on drop.
#[derive(Clone)]
pub struct Password(Zeroizing<String>);
impl Password {
    /// Accept 1–128 UTF-8 bytes, excluding controls; never trim a password.
    pub fn new(value: String) -> Result<Self, &'static str> {
        let value = Zeroizing::new(value);
        if !Self::valid(&value) {
            return Err("invalid_password");
        }
        Ok(Self(value))
    }
    pub(crate) fn valid(value: &str) -> bool {
        !value.is_empty() && value.len() <= 128 && !value.chars().any(char::is_control)
    }
    /// Borrow for the codec; never copy into events or logs.
    pub fn expose(&self) -> &str {
        &self.0
    }
}
impl std::fmt::Debug for Password {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("[REDACTED]")
    }
}

/// Explicit creation intent. Directory paths are host selections, not codec authority.
#[derive(Clone, Debug)]
pub struct Options {
    /// Selected absolute files/directories, with bounded aggregate path bytes.
    pub inputs: Vec<String>,
    /// Validated exclusion globs for this creation only.
    pub exclusions: xdzip_domain::pattern::Exclusions,
    /// Existing, explicitly selected output directory.
    pub target: String,
    /// Portable basename with a registered creation suffix, never a subpath.
    pub name: String,
    /// Format-scoped method identifier from the creation registry.
    pub method: u16,
    /// A level admitted by the selected format.
    pub level: u8,
    /// Ask, rename, overwrite or decline the whole archive.
    pub conflict: ConflictPolicy,
    /// Publish a SHA-256 manifest alongside the final archive or volume set.
    pub sha256_manifest: bool,
    /// Zero means single ZIP; otherwise the byte ceiling for each numbered part.
    pub volume_bytes: u64,
    /// Enable 7z solid blocks; other formats require false.
    pub solid: bool,
    /// Encrypt 7z filenames, requiring a password.
    pub encrypt_headers: bool,
    /// Content encryption; ZIP filenames remain visible.
    pub password: Option<Password>,
}
impl Options {
    pub(crate) fn bounded(&self) -> bool {
        !self.inputs.is_empty()
            && self.inputs.len() <= 100_000
            && self.inputs.iter().all(|s| {
                !s.is_empty() && s.len() <= 4096 && !s.contains('\0') && Path::new(s).is_absolute()
            })
            && self.inputs.iter().map(String::len).sum::<usize>() <= 4 * 1024 * 1024
            && self.valid_output()
    }
    // Desktop policy ID, never serialized as a ZIP header method.
    fn encoding_method(&self, format: Format) -> Option<&'static str> {
        if self.method == 65534
            && format == Format::Zip
            && !xdzip_codec_api::registry::is_sfx_creation(&self.name)
        {
            Some("smart")
        } else {
            format.descriptor().creation_method(self.method)
        }
    }
    pub(crate) fn valid_output(&self) -> bool {
        self.target.len() <= 4096
            && self.target.len() + self.name.len() < 4096
            && Path::new(&self.target).is_absolute()
            && !self.target.contains('\0')
            && self.name.len() <= 255
            && creation_format(&self.name).is_some()
            && (!xdzip_codec_api::registry::is_sfx_creation(&self.name)
                || (matches!(self.method, 0 | 8)
                    && self.password.is_none()
                    && self.volume_bytes == 0
                    && !self.solid
                    && !self.encrypt_headers))
            && (matches!(
                creation_format(&self.name),
                Some(Format::Zip | Format::SevenZip)
            ) || (self.password.is_none() && self.volume_bytes == 0))
            && (creation_format(&self.name) == Some(Format::SevenZip)
                || (!self.solid && !self.encrypt_headers))
            && (!self.encrypt_headers || self.password.is_some())
            && PortablePath::parse(&self.name).is_some_and(|p| p.parts().len() == 1)
            && creation_format(&self.name)
                .and_then(|format| self.encoding_method(format))
                .is_some()
            && creation_format(&self.name)
                .is_some_and(|format| format.descriptor().creation_levels.contains(&self.level))
            && self.volume_bytes <= 24 * 1024 * 1024 * 1024
            && (self.volume_bytes == 0 || self.name.len() <= 250)
    }
    pub(crate) fn bytes(&self) -> usize {
        self.inputs
            .iter()
            .map(|s| s.capacity() + std::mem::size_of::<String>())
            .sum::<usize>()
            + self.exclusions.retained_bytes()
            + self.name.capacity()
            + self.target.capacity()
            + self.password.as_ref().map_or(0, |p| p.0.capacity())
    }
}
pub(crate) struct Job {
    pub options: Options,
    pub target_identity: Option<xdzip_io::FileIdentity>,
    pub input_selection: Option<Vec<xdzip_io::InputSelection>>,
}
impl Job {
    pub fn retained_bytes(&self) -> usize {
        self.options.bytes()
            + self.input_selection.as_ref().map_or(0, |s| {
                s.capacity() * std::mem::size_of::<xdzip_io::InputSelection>()
            })
    }
}
pub(crate) fn initial(job: &Job, id: u64) -> Snapshot {
    Snapshot {
        kind: crate::extraction::TaskKind::Create,
        source: String::new(),
        format: creation_format(&job.options.name).map_or("", Format::label),
        creating: true,
        total_known: false,
        id,
        session: 0,
        status: Status::Queued,
        target: Path::new(&job.options.target)
            .join(&job.options.name)
            .to_string_lossy()
            .into_owned(),
        current: String::new(),
        files: 0,
        declared_bytes: 0,
        decoded_bytes: 0,
        read_bytes: 0,
        batch_processed: 0,
        batch_index: 0,
        batch_count: 0,
        physical_records: 0,
        verified_records: 0,
        verified_files: 0,
        verified_bytes: 0,
        written_bytes: 0,
        committed_bytes: 0,
        committed_files: 0,
        skipped_files: 0,
        created_directories: 0,
        elapsed_ms: 0,
        error: String::new(),
        cleanup_warning: false,
        outcome_uncertain: false,
        leftovers: 0,
        prompt: None,
        password_prompt: None,
        details: Default::default(),
        omitted_details: 0,
        retry: None,
        external_reader: false,
        open_path: String::new(),
        open_sources: Vec::new(),
        open_identities: Vec::new(),
        replacement_entry: 0,
        replacement_identity: String::new(),
        output_parts: 0,
    }
}
pub(crate) fn initial_conversion(job: &Job, id: u64) -> Snapshot {
    let mut stats = initial(job, id);
    stats.kind = extraction::TaskKind::Convert;
    stats
}

enum Inputs {
    Disk(Box<InputTree>),
    Conversion(Box<conversion::Prepared>),
}
struct Sources {
    tree: Inputs,
    entries: Vec<EncodeEntry>,
    error: Cell<Option<&'static str>>,
}
struct CheckedRead<'a> {
    reader: Box<dyn Read + 'a>,
    error: &'a Cell<Option<&'static str>>,
}
impl Read for CheckedRead<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.reader.read(buf).inspect_err(|e| {
            self.error.set(Some(if e.to_string() == "source_changed" {
                "source_changed"
            } else {
                "source_io"
            }))
        })
    }
}
impl Sources {
    fn validate(&self, stopped: &dyn Fn() -> bool) -> Result<(), &'static str> {
        if stopped() {
            return Err("cancelled");
        }
        match &self.tree {
            Inputs::Disk(tree) => tree.validate(stopped).map_err(|e| e.code()),
            Inputs::Conversion(input) => input.source.validate().map_err(|_| "source_changed"),
        }
    }
    fn protected(&self, id: xdzip_io::FileIdentity) -> Result<bool, &'static str> {
        match &self.tree {
            Inputs::Disk(tree) => Ok(tree.contains_identity(id)),
            Inputs::Conversion(input) => Ok(input
                .source
                .identities()
                .map_err(|_| "source_changed")?
                .contains(&id)),
        }
    }
}
impl EncodeInput for Sources {
    fn entries(&self) -> &[EncodeEntry] {
        &self.entries
    }
    fn open(&self, index: usize) -> Result<Box<dyn Read + '_>, EncodeError> {
        let reader = match &self.tree {
            Inputs::Disk(tree) => tree
                .open(index)
                .map(|file| Box::new(file) as Box<dyn Read>)
                .map_err(|e| e.code()),
            Inputs::Conversion(input) => input.open(
                index,
                self.entries.get(index).ok_or(EncodeError::Invalid)?.size,
            ),
        }
        .map_err(|e| {
            self.error.set(Some(e));
            EncodeError::Source
        })?;
        Ok(Box::new(CheckedRead {
            reader,
            error: &self.error,
        }))
    }
}
#[cfg(test)]
thread_local! {
    pub(crate) static TEST_WRITE_LIMIT: Cell<Option<u64>> = const { Cell::new(None) };
}
pub(crate) struct Output<'a> {
    pub(crate) check_space: &'a mut dyn FnMut(u64) -> Result<(), &'static str>,
    pub(crate) stage: &'a mut Stage,
    pub(crate) bytes: &'a Cell<u64>,
    pub(crate) extent: &'a Cell<u64>,
    pub(crate) error: &'a Cell<Option<OutputError>>,
    pub(crate) cancel: &'a Cancellation,
}
impl EncodeOutput for Output<'_> {
    fn write_at(&mut self, offset: u64, bytes: &[u8]) -> Result<(), EncodeError> {
        self.cancel.check().map_err(|_| EncodeError::Cancelled)?;
        if offset
            .checked_add(bytes.len() as u64)
            .is_none_or(|end| end > 24 * 1024 * 1024 * 1024)
        {
            self.error.set(Some(OutputError::Limit));
            return Err(EncodeError::Limit);
        }
        std::io::Seek::seek(self.stage, std::io::SeekFrom::Start(offset)).map_err(|_| {
            self.error.set(Some(OutputError::Io));
            EncodeError::Output
        })?;
        self.write_all(bytes).map_err(|_| EncodeError::Output)
    }
}
impl std::io::Seek for Output<'_> {
    fn seek(&mut self, position: std::io::SeekFrom) -> io::Result<u64> {
        self.cancel.check().map_err(io::Error::other)?;
        std::io::Seek::seek(self.stage, position)
    }
}
impl Write for Output<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.cancel.check().is_err() {
            return Err(io::Error::other("cancelled"));
        }
        if self.bytes.get().saturating_add(buf.len() as u64) > 24 * 1024 * 1024 * 1024 {
            self.error.set(Some(OutputError::Limit));
            return Err(io::Error::other("output_limit"));
        }
        if let Err(reason) = (self.check_space)(buf.len() as u64) {
            if reason == "disk_full" {
                self.error.set(Some(OutputError::NoSpace));
            }
            return Err(io::Error::other(reason));
        }
        let position = std::io::Seek::stream_position(self.stage)?;
        #[cfg(not(test))]
        let result = self.stage.write(buf);
        #[cfg(test)]
        let result = match TEST_WRITE_LIMIT.get() {
            Some(limit) if self.bytes.get() >= limit => Err(io::ErrorKind::StorageFull.into()),
            Some(limit) => {
                let remaining = (limit - self.bytes.get()).min(buf.len() as u64);
                self.stage.write(&buf[..remaining as usize])
            }
            None => self.stage.write(buf),
        };
        match result {
            Ok(n) => {
                self.bytes.set(self.bytes.get() + n as u64);
                self.extent.set(self.extent.get().max(position + n as u64));
                Ok(n)
            }
            Err(e) => {
                self.error
                    .set(Some(if e.kind() == io::ErrorKind::StorageFull {
                        OutputError::NoSpace
                    } else {
                        OutputError::Io
                    }));
                Err(e)
            }
        }
    }
    fn flush(&mut self) -> io::Result<()> {
        self.stage.flush().inspect_err(|e| {
            self.error
                .set(Some(if e.kind() == io::ErrorKind::StorageFull {
                    OutputError::NoSpace
                } else {
                    OutputError::Io
                }))
        })
    }
}
struct VerifySink<'a> {
    work: &'a Cell<u64>,
    bytes: u64,
    limit: u64,
    cancel: &'a Cancellation,
    expected: Option<Box<dyn Read + 'a>>,
}
impl DecodedSink for VerifySink<'_> {
    fn charge_skipped(&mut self, bytes: u64) -> Result<(), DecodeError> {
        self.cancel.check().map_err(|_| DecodeError::Cancelled)?;
        self.work.set(
            self.work
                .get()
                .checked_add(bytes)
                .filter(|n| *n <= crate::extraction::MAX_TASK_BYTES)
                .ok_or(DecodeError::Limit)?,
        );
        Ok(())
    }
    fn write_chunk(&mut self, bytes: &[u8]) -> Result<(), DecodeError> {
        self.charge_skipped(bytes.len() as u64)?;
        self.bytes = self
            .bytes
            .checked_add(bytes.len() as u64)
            .ok_or(DecodeError::Limit)?;
        if self.bytes > self.limit {
            return Err(DecodeError::Limit);
        }
        if let Some(expected) = &mut self.expected {
            let mut original = vec![0; bytes.len()];
            expected
                .read_exact(&mut original)
                .map_err(|_| DecodeError::SourceIo)?;
            if original != bytes {
                return Err(DecodeError::Integrity);
            }
        }
        Ok(())
    }
}
fn emit(stats: &mut Snapshot, start: Instant, publish: &mut dyn FnMut(Snapshot)) {
    stats.elapsed_ms = start.elapsed().as_millis().min(u128::from(u64::MAX)) as u64;
    publish(stats.clone());
}
fn fresh_name(
    root: &Grant,
    name: &str,
    cancel: &Cancellation,
) -> Result<PortablePath, &'static str> {
    let format = creation_format(name).ok_or("unsafe_name")?;
    let extension = format
        .descriptor()
        .creation_suffixes
        .iter()
        .filter(|suffix| name.to_ascii_lowercase().ends_with(**suffix))
        .max_by_key(|suffix| suffix.len())
        .ok_or("unsupported_feature")?;
    let stem = name
        .get(..name.len() - extension.len())
        .ok_or("unsafe_name")?;
    for suffix in 2..=10_000 {
        cancel.check().map_err(|_| "cancelled")?;
        let path =
            PortablePath::parse(&format!("{stem} ({suffix}){extension}")).ok_or("unsafe_name")?;
        if root.existing(&path).map_err(OutputError::code)?.is_none() {
            return Ok(path);
        }
    }
    Err("resource_limit")
}
pub(crate) fn run(job: Job, id: u64, control: &Control, publish: &mut dyn FnMut(Snapshot)) {
    run_with_input(job, None, id, control, publish);
}

pub(crate) fn run_with_input(
    job: Job,
    conversion: Option<extraction::Job>,
    id: u64,
    control: &Control,
    publish: &mut dyn FnMut(Snapshot),
) {
    let start = Instant::now();
    let mut stats = if conversion.is_some() {
        initial_conversion(&job, id)
    } else {
        initial(&job, id)
    };
    let mut workspace = None;
    let result = (|| -> Result<(), &'static str> {
        control.cancel.check().map_err(|_| "cancelled")?;
        stats.status = Status::Preparing;
        emit(&mut stats, start, publish);
        let root = Grant::for_selected_creation(Path::new(&job.options.target))
            .map_err(OutputError::code)?;
        root.require_identity(job.target_identity)
            .map_err(OutputError::code)?;
        stats.leftovers = root.leftover_count() as u64;
        workspace = Some(root.workspace(id).map_err(OutputError::code)?);
        let w = workspace.as_mut().expect("workspace created");
        let stopped = || control.cancel.check().is_err();
        let format = creation_format(&job.options.name).ok_or("unsupported_feature")?;
        let (tree, entries) = if let Some(input) = conversion {
            let (prepared, entries) = conversion::prepare(
                input,
                w.stage().map_err(OutputError::code)?,
                format.descriptor().container == "single-file",
                control,
                &mut stats,
                start,
                publish,
            )?;
            (Inputs::Conversion(Box::new(prepared)), entries)
        } else {
            let (excluded, identity) = w.input_exclusion();
            let paths: Vec<_> = job.options.inputs.iter().map(PathBuf::from).collect();
            let excluded = vec![(excluded, identity)];
            let tree = InputTree::scan_selected_for_archive(
                &paths,
                job.input_selection.as_deref(),
                excluded,
                &stopped,
                format.descriptor().container != "single-file",
                job.options.exclusions.clone(),
            )
            .map_err(|e| e.code())?;
            if !job.options.exclusions.expected.is_empty()
                && plan::fingerprint(&tree, &stopped)? != job.options.exclusions.expected
            {
                return Err("source_changed");
            }
            let entries = tree
                .entries()
                .iter()
                .map(|e| EncodeEntry {
                    name: e.name.clone(),
                    directory: e.directory,
                    size: e.size,
                    modified_unix: e
                        .modified
                        .duration_since(UNIX_EPOCH)
                        .map(|d| d.as_secs().min(i64::MAX as u64) as i64)
                        .unwrap_or(0),
                })
                .collect();
            (Inputs::Disk(Box::new(tree)), entries)
        };
        let tree = Sources {
            tree,
            entries,
            error: Cell::new(None),
        };
        stats.files = tree.entries().iter().filter(|e| !e.directory).count() as u64;
        stats.declared_bytes = tree.entries().iter().map(|e| e.size).sum();
        stats.total_known = true;
        // Store cannot make the data smaller. Reject a provably impossible
        // volume budget before reading potentially many gigabytes of inputs.
        if job.options.method == 0
            && job.options.volume_bytes != 0
            && stats.declared_bytes > job.options.volume_bytes * 1024
        {
            return Err("resource_limit");
        }
        let mut stage = w.stage().map_err(OutputError::code)?;
        let written = Cell::new(0);
        let extent = Cell::new(0);
        let output_error = Cell::new(None);
        let mut last = Instant::now();
        stats.status = Status::Running;
        emit(&mut stats, start, publish);
        let mut space = crate::space_guard::SpaceGuard::default();
        let sfx = xdzip_codec_api::registry::is_sfx_creation(&job.options.name);
        let prefix = if sfx {
            let stub = crate::sfx::load_stub(&control.cancel)?;
            space.before(
                stub.len() as u64,
                || root.available_bytes(),
                control,
                &mut stats,
                publish,
            )?;
            stage.write_all(&stub).map_err(|_| "output_io")?;
            written.set(stub.len() as u64);
            extent.set(stub.len() as u64);
            stub.len() as u64
        } else {
            0
        };
        let optical = xdzip_codec_optical::OpticalCodec { format };
        let encoder: &dyn CreationCodec = if matches!(format, Format::Iso | Format::Udf) {
            &optical
        } else {
            codec(format)
        };
        // Encoder output and progress are synchronous, alternating callbacks.
        let context = std::cell::RefCell::new((&mut stats, &mut *publish));
        encoder
            .encode(
                &tree,
                &mut Output {
                    check_space: &mut |n| {
                        let (stats, publish) = &mut *context.borrow_mut();
                        stats.written_bytes = written.get();
                        space.before(n, || root.available_bytes(), control, stats, *publish)
                    },
                    stage: &mut stage,
                    bytes: &written,
                    extent: &extent,
                    error: &output_error,
                    cancel: &control.cancel,
                } as &mut dyn EncodeOutput,
                EncodeSettings {
                    solid: job.options.solid,
                    encrypt_headers: job.options.encrypt_headers,
                    method: job
                        .options
                        .encoding_method(format)
                        .ok_or("unsupported_feature")?,
                    level: job.options.level,
                    password: job.options.password.as_ref().map(Password::expose),
                },
                &control.cancel,
                &mut |p| {
                    let (stats, publish) = &mut *context.borrow_mut();
                    stats.current = p.name.into();
                    stats.decoded_bytes = p.input_bytes;
                    stats.written_bytes = written.get();
                    if last.elapsed().as_millis() >= 100 {
                        emit(stats, start, *publish);
                        last = Instant::now();
                    }
                },
            )
            .map_err(|e| match e {
                EncodeError::Cancelled => "cancelled",
                EncodeError::Source => tree.error.get().unwrap_or("source_changed"),
                EncodeError::Output => output_error
                    .get()
                    .map(OutputError::code)
                    .unwrap_or(if stopped() { "cancelled" } else { "output_io" }),
                EncodeError::Invalid => "integrity_error",
                EncodeError::Name => "entry_name_unrepresentable",
                EncodeError::Unsupported => "unsupported_feature",
                EncodeError::Limit => "resource_limit",
            })?;
        if sfx {
            let size = crate::sfx::finish(&mut stage, prefix, &control.cancel)?;
            written.set(size);
            extent.set(size);
        }
        // Encoders may seek back to finalize headers. The archive length counts
        // overwritten bytes only once and equals the sum of any output parts.
        stats.written_bytes = extent.get();
        stats.decoded_bytes = stats.declared_bytes;
        tree.validate(&stopped)?;
        stats.status = Status::Verifying;
        emit(&mut stats, start, publish);
        let verify_work = Cell::new(0u64);
        let mut reader = stage.verification_reader().map_err(OutputError::code)?;
        if sfx {
            crate::sfx::validate_reader(&mut reader, &control.cancel)?;
        }
        if let Some(password) = &job.options.password
            && format == Format::Zip
        {
            if matches!(tree.tree, Inputs::Conversion(_)) {
                ZipCodec.verify_encrypted_input(
                    &mut reader,
                    &tree,
                    password.expose(),
                    &control.cancel,
                )
            } else {
                ZipCodec.verify_encrypted(
                    &mut reader,
                    &tree.entries,
                    password.expose(),
                    &control.cancel,
                )
            }
            .map_err(|e| {
                if e == EncodeError::Cancelled {
                    "cancelled"
                } else {
                    "integrity_error"
                }
            })?;
        } else {
            {
                let (rows, mut decoder) = codec(format)
                    .open_staged_payload(
                        &mut reader,
                        &control.cancel,
                        crate::formats::limits(format),
                        job.options.password.as_ref().map(Password::expose),
                        tree.entries().len(),
                    )
                    .map_err(|_| {
                        if stopped() {
                            "cancelled"
                        } else {
                            "integrity_error"
                        }
                    })?;
                let mut native_expected: std::collections::BTreeMap<Vec<u8>, _> =
                    if matches!(format, Format::SevenZip | Format::Iso | Format::Udf) {
                        tree.entries()
                            .iter()
                            .enumerate()
                            .map(|(index, input)| {
                                let name = if input.directory {
                                    format!("{}/", input.name)
                                } else {
                                    input.name.clone()
                                };
                                (name.into_bytes(), (index, input))
                            })
                            .collect()
                    } else {
                        Default::default()
                    };
                for (ordered_index, (row, ordered_input)) in
                    rows.iter().zip(tree.entries()).enumerate()
                {
                    let (input_index, input) =
                        if matches!(format, Format::SevenZip | Format::Iso | Format::Udf) {
                            native_expected
                                .remove(row.name_bytes())
                                .ok_or("integrity_error")?
                        } else {
                            (ordered_index, ordered_input)
                        };
                    control.cancel.check().map_err(|_| "cancelled")?;
                    let expected = if input.directory {
                        format!("{}/", input.name)
                    } else {
                        input.name.clone()
                    };
                    let matches_name = if matches!(format, Format::Lha | Format::Iso | Format::Udf)
                    {
                        !row.warning && row.name_bytes() == expected.as_bytes()
                    } else {
                        row.raw_name == expected.as_bytes()
                    };
                    if (format.descriptor().container != "single-file" && !matches_name)
                        || row.directory != input.directory
                        || row.size != input.size
                    {
                        return Err("integrity_error");
                    }
                    stats.current = input.name.clone();
                    if last.elapsed().as_millis() >= 100 {
                        emit(&mut stats, start, publish);
                        last = Instant::now();
                    }
                    let mut sink = VerifySink {
                        work: &verify_work,
                        bytes: 0,
                        limit: input.size,
                        cancel: &control.cancel,
                        expected: if !input.directory
                            && (matches!(format, Format::Iso | Format::Udf)
                                || matches!(tree.tree, Inputs::Conversion(_)))
                        {
                            Some(
                                tree.open(input_index)
                                    .map_err(|_| tree.error.get().unwrap_or("source_io"))?,
                            )
                        } else {
                            None
                        },
                    };
                    decoder
                        .decode_with_password(
                            row,
                            &mut sink,
                            &control.cancel,
                            job.options.password.as_ref().map(Password::expose),
                        )
                        .map_err(|_| {
                            if stopped() {
                                "cancelled"
                            } else {
                                tree.error.get().unwrap_or("integrity_error")
                            }
                        })?;
                    if sink.bytes != input.size {
                        return Err("integrity_error");
                    }
                    if !input.directory {
                        stats.verified_files += 1;
                        stats.verified_bytes += input.size;
                    }
                }
                if !native_expected.is_empty() {
                    return Err("integrity_error");
                }
            }
        }
        if format == Format::Zip && job.options.password.is_some() {
            stats.verified_files = stats.files;
            stats.verified_bytes = stats.declared_bytes;
        }
        drop(reader);
        tree.validate(&stopped)?;
        if job.options.volume_bytes != 0 {
            publish_volumes(
                VolumePlan {
                    name: &job.options.name,
                    limit: job.options.volume_bytes,
                    conflict: job.options.conflict,
                    manifest: job.options.sha256_manifest,
                    input: VolumeInput::Created(&tree),
                },
                &root,
                w,
                &mut stage,
                &mut stats,
                extent.get(),
                start,
                control,
                publish,
            )?;
            return Ok(());
        }
        let mut path = PortablePath::parse(&job.options.name).ok_or("unsafe_name")?;
        let mut overwrite: Option<ExistingFile> = None;
        if let Some(existing) = root.existing(&path).map_err(OutputError::code)? {
            let protected = tree.protected(existing.version.identity)?;
            let policy = if job.options.conflict == ConflictPolicy::Ask {
                control.arm(1);
                stats.status = Status::Waiting;
                stats.prompt = Some(Prompt {
                    id: 1,
                    name: path.display(),
                    existing_bytes: existing.version.length,
                    incoming_bytes: stats.written_bytes,
                    existing_modified: existing
                        .version
                        .modified
                        .duration_since(UNIX_EPOCH)
                        .ok()
                        .map(|d| d.as_secs()),
                    incoming_modified_dos: 0,
                    rename_path: String::new(),
                    overwrite_allowed: !job.options.sha256_manifest
                        && !protected
                        && root.allows_replacement(),
                });
                emit(&mut stats, start, publish);
                control.wait()?.0
            } else {
                job.options.conflict
            };
            stats.prompt = None;
            match policy {
                ConflictPolicy::Skip => return skipped_output(&mut stats, control),
                ConflictPolicy::Rename => {
                    path = fresh_name(&root, &job.options.name, &control.cancel)?
                }
                ConflictPolicy::Overwrite if job.options.sha256_manifest => {
                    return Err("output_conflict");
                }
                ConflictPolicy::Overwrite if protected => return Err("protected_source"),
                ConflictPolicy::Overwrite if !root.allows_replacement() => {
                    return Err("output_conflict");
                }
                ConflictPolicy::Overwrite => overwrite = Some(existing),
                ConflictPolicy::Ask => return Err("invalid_decision"),
            }
        }
        let manifest = if job.options.sha256_manifest {
            // Hash the final stream after the codec has patched headers and trailers.
            let mut reader = stage.verification_reader().map_err(OutputError::code)?;
            let mut hash = Sha256::new();
            let mut buf = [0u8; 65536];
            loop {
                control.cancel.check().map_err(|_| "cancelled")?;
                let n = reader.read(&mut buf).map_err(|_| "source_io")?;
                if n == 0 {
                    break;
                }
                hash.update(&buf[..n]);
            }
            Some(stage_manifest(
                w,
                &path.display(),
                &format!("{:x}  {}\n", hash.finalize(), path.display()),
            )?)
        } else {
            None
        };
        tree.validate(&stopped)?;
        stats.target = root
            .display_path()
            .join(path.display())
            .to_string_lossy()
            .into_owned();
        control.begin_commit()?;
        stats.status = Status::Committing;
        emit(&mut stats, start, publish);
        // Whole-archive publication is the single commit point. A concurrent late
        // cancel cannot turn a successfully published archive into cancellation.
        let receipt = if let Some((sidecar, name)) = manifest {
            w.commit_set(vec![stage, sidecar], &[path.clone(), name])
                .map_err(|e| set_failure(&mut stats, e))?
        } else {
            w.commit(stage, &path, overwrite.as_ref())
                .map_err(OutputError::code)?
        };
        control.mark_terminal();
        stats.cleanup_warning |= receipt.cleanup_warning;
        stats.committed_files = stats.files;
        stats.committed_bytes = stats.declared_bytes;
        stats.output_parts = 1;
        stats.record(&path.display(), stats.written_bytes, "completed", "");
        stats.created_directories = tree.entries().iter().filter(|e| e.directory).count() as u64;
        Ok(())
    })();
    stats.prompt = None;
    stats.status = Status::Cleaning;
    emit(&mut stats, start, publish);
    if let Some(w) = workspace {
        stats.cleanup_warning |= w.cleanup().is_err();
    }
    stats.status = match result {
        Ok(()) => Status::Succeeded,
        Err("cancelled") => Status::Cancelled,
        Err(_) => Status::Failed,
    };
    stats.error = result.err().unwrap_or_default().into();
    if result.is_err() {
        stats.record(
            &job.options.name,
            stats.written_bytes,
            "unfinished",
            result.err().unwrap_or("internal_error"),
        );
    }
    control.mark_terminal();
    emit(&mut stats, start, publish);
}

fn stage_manifest(
    work: &mut xdzip_io::Workspace,
    name: &str,
    contents: &str,
) -> Result<(Stage, PortablePath), &'static str> {
    let path = PortablePath::parse(&format!("{name}.sha256")).ok_or("unsafe_name")?;
    let mut stage = work.stage().map_err(OutputError::code)?;
    stage
        .write_all(contents.as_bytes())
        .map_err(|e| xdzip_io_failure(e).code())?;
    Ok((stage, path))
}

fn set_failure(stats: &mut Snapshot, failure: xdzip_io::SetCommitError) -> &'static str {
    stats.cleanup_warning |= failure.rollback_failed;
    stats.outcome_uncertain |= failure.rollback_failed;
    failure.error.code()
}

fn skipped_output(stats: &mut Snapshot, control: &Control) -> Result<(), &'static str> {
    control.complete()?;
    stats.skipped_files = 1;
    let target = std::mem::take(&mut stats.target);
    stats.record(&target, 0, "skipped", "");
    Ok(())
}

fn volume_paths(name: &str, count: usize) -> Result<Vec<PortablePath>, &'static str> {
    (1..=count)
        .map(|index| PortablePath::parse(&format!("{name}.{index:03}")).ok_or("unsafe_name"))
        .collect()
}

enum VolumeInput<'a> {
    Created(&'a Sources),
    Checked(&'a crate::source::Source),
    Edited(&'a crate::source::Source),
}
struct VolumePlan<'a> {
    name: &'a str,
    limit: u64,
    conflict: ConflictPolicy,
    manifest: bool,
    input: VolumeInput<'a>,
}

// This private helper receives the same transaction context as single-file publication.
#[allow(clippy::too_many_arguments)]
fn publish_volumes(
    plan: VolumePlan,
    root: &Grant,
    workspace: &mut xdzip_io::Workspace,
    stage: &mut Stage,
    stats: &mut Snapshot,
    archive_bytes: u64,
    start: Instant,
    control: &Control,
    publish: &mut dyn FnMut(Snapshot),
) -> Result<(), &'static str> {
    let mut space = crate::space_guard::SpaceGuard::default();
    let limit = plan.limit;
    let count = archive_bytes.div_ceil(limit);
    if count == 0 || count > 1024 {
        return Err("resource_limit");
    }
    let mut group = plan.name.to_owned();
    let mut occupied = std::collections::BTreeMap::new();
    for (index, name) in root.names().map_err(OutputError::code)?.enumerate() {
        control.cancel.check().map_err(|_| "cancelled")?;
        if index >= 100_000 {
            return Err("resource_limit");
        }
        let name = name.map_err(OutputError::code)?;
        if let Some((base, _)) = name.to_str().and_then(crate::source::numbered_volume_name) {
            occupied.entry(base.to_ascii_lowercase()).or_insert(name);
        }
    }
    if let Some(member) = occupied.get(&group.to_ascii_lowercase()) {
        let policy = if plan.conflict == ConflictPolicy::Ask {
            let name = member.to_str().ok_or("unsafe_name")?;
            let path = PortablePath::parse(name).ok_or("unsafe_name")?;
            let existing = root
                .existing(&path)
                .map_err(OutputError::code)?
                .ok_or("target_changed")?;
            control.arm(1);
            stats.status = Status::Waiting;
            stats.prompt = Some(Prompt {
                id: 1,
                name: name.to_owned(),
                existing_bytes: existing.version.length,
                incoming_bytes: limit.min(stats.written_bytes),
                existing_modified: None,
                incoming_modified_dos: 0,
                rename_path: String::new(),
                overwrite_allowed: false,
            });
            emit(stats, start, publish);
            control.wait()?.0
        } else {
            plan.conflict
        };
        stats.prompt = None;
        match policy {
            ConflictPolicy::Skip => return skipped_output(stats, control),
            ConflictPolicy::Rename => {
                let (stem, ext) = plan.name.rsplit_once('.').ok_or("unsafe_name")?;
                group = (2..=10_000)
                    .map(|suffix| format!("{stem} ({suffix}).{ext}"))
                    .find(|candidate| !occupied.contains_key(&candidate.to_ascii_lowercase()))
                    .ok_or("output_conflict")?;
            }
            // A flat set has no atomic replacement primitive; never truncate old parts.
            ConflictPolicy::Overwrite => return Err("split_overwrite_not_supported"),
            ConflictPolicy::Ask => return Err("invalid_decision"),
        }
    }
    let mut paths = volume_paths(&group, count as usize)?;
    let mut manifest = String::new();
    stats.status = Status::Verifying;
    emit(stats, start, publish);
    let mut reader = stage.verification_reader().map_err(OutputError::code)?;
    let mut parts = Vec::with_capacity(count as usize);
    let mut remaining = archive_bytes;
    let mut buffer = [0u8; 64 * 1024];
    #[cfg(windows)]
    let origin = match plan.input {
        VolumeInput::Checked(source) | VolumeInput::Edited(source) => {
            source.origin_zone().map_err(|_| "source_changed")?
        }
        VolumeInput::Created(_) => None,
    };
    for path in &paths {
        let mut hash = plan.manifest.then(Sha256::new);
        let mut check =
            matches!(plan.input, VolumeInput::Edited(_)).then(|| Box::new(blake3::Hasher::new()));
        control.cancel.check().map_err(|_| "cancelled")?;
        let mut part = workspace.stage().map_err(OutputError::code)?;
        let mut bytes = remaining.min(limit);
        remaining -= bytes;
        while bytes > 0 {
            control.cancel.check().map_err(|_| "cancelled")?;
            let amount = bytes.min(buffer.len() as u64) as usize;
            reader
                .read_exact(&mut buffer[..amount])
                .map_err(|_| "integrity_error")?;
            if let Some(check) = &mut check {
                check.update(&buffer[..amount]);
            }
            if let Some(hash) = &mut hash {
                hash.update(&buffer[..amount]);
            }
            space.before(
                amount as u64,
                || root.available_bytes(),
                control,
                stats,
                publish,
            )?;
            part.write_all(&buffer[..amount])
                .map_err(|e| xdzip_io_failure(e).code())?;
            bytes -= amount as u64;
        }
        #[cfg(windows)]
        if let Some(zone) = origin {
            part.preserve_origin(zone).map_err(OutputError::code)?;
        }
        if let Some(check) = check {
            // Compare the actual staged part, including its exact length, to the
            // corresponding slice of the independently decoded logical output.
            let mut file = part.verification_reader().map_err(OutputError::code)?;
            let mut readback = Box::new(blake3::Hasher::new());
            loop {
                control.cancel.check().map_err(|_| "cancelled")?;
                let n = file.read(&mut buffer).map_err(|_| "output_io")?;
                if n == 0 {
                    break;
                }
                readback.update(&buffer[..n]);
            }
            if readback.finalize() != check.finalize() {
                return Err("integrity_error");
            }
        }
        // Close each file after sync so 1024 parts do not require 1024 open files.
        part.finish().map_err(OutputError::code)?;
        parts.push(part);
        if let Some(hash) = hash {
            manifest.push_str(&format!("{:x}  {}\n", hash.finalize(), path.display()));
        }
    }
    if remaining != 0
        || reader
            .read(&mut buffer[..1])
            .map_err(|_| "integrity_error")?
            != 0
    {
        return Err("integrity_error");
    }
    drop(reader);
    if plan.manifest {
        if count >= 1024 {
            return Err("resource_limit");
        }
        let (stage, name) = stage_manifest(workspace, &group, &manifest)?;
        parts.push(stage);
        paths.push(name);
    }
    match plan.input {
        VolumeInput::Created(tree) => tree.validate(&|| control.cancel.check().is_err())?,
        VolumeInput::Checked(source) => source.validate().map_err(|_| "source_changed")?,
        VolumeInput::Edited(source) => {
            source.edit_volume_limit(&control.cancel)?;
            // A process interruption before the last link leaves no readable prefix.
            paths.reverse();
            parts.reverse();
        }
    }
    let first_part = if matches!(plan.input, VolumeInput::Edited(_)) {
        paths.len() - 1
    } else {
        0
    };
    stats.target = root
        .display_path()
        .join(paths[first_part].display())
        .to_string_lossy()
        .into_owned();
    control.begin_commit()?;
    stats.status = Status::Committing;
    emit(stats, start, publish);
    let receipt = workspace
        .commit_set_checked(parts, &paths, || {
            if let VolumeInput::Edited(source) = plan.input {
                source
                    .edit_volume_limit(&control.cancel)
                    .map_err(|_| OutputError::TargetChanged)?;
            }
            // A sibling may have appeared while the payload was being staged. A foreign
            // suffix makes the published set unreadable even when no new leaf collided.
            let mut expected: std::collections::BTreeSet<_> = paths[..count as usize]
                .iter()
                .map(PortablePath::display)
                .collect();
            for (index, leaf) in root.names()?.enumerate() {
                if index >= 100_000 {
                    return Err(OutputError::Limit);
                }
                let leaf = leaf?;
                let Some(name) = leaf.to_str() else { continue };
                if let Some((base, _)) = crate::source::numbered_volume_name(name)
                    && base.eq_ignore_ascii_case(&group)
                    && !expected.remove(name)
                {
                    return Err(OutputError::Conflict);
                }
            }
            if !expected.is_empty() {
                return Err(OutputError::Conflict);
            }
            Ok(())
        })
        .map_err(|failure| set_failure(stats, failure))?;
    stats.cleanup_warning |= receipt.cleanup_warning;
    stats.committed_files = stats.files;
    stats.committed_bytes = stats.declared_bytes;
    stats.output_parts = count;
    if matches!(plan.input, VolumeInput::Edited(_)) {
        paths.reverse();
    }
    for (index, path) in paths[..count as usize].iter().enumerate() {
        stats.record(
            &path.display(),
            (archive_bytes - index as u64 * limit).min(limit),
            "completed",
            "",
        );
    }
    if let VolumeInput::Created(tree) = plan.input {
        stats.created_directories = tree.entries().iter().filter(|e| e.directory).count() as u64;
    }
    control.mark_terminal();
    Ok(())
}

fn xdzip_io_failure(error: io::Error) -> OutputError {
    if error.kind() == io::ErrorKind::StorageFull {
        OutputError::NoSpace
    } else {
        OutputError::Io
    }
}
#[cfg(test)]
mod tests;
