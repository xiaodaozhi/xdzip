//! Safe ZIP task contracts. Plans are frozen before granting any output authority.
pub(crate) mod auxiliary;
mod batch;
mod control;
mod execute;
mod links;
mod names;
pub(crate) use names::numbered;
#[cfg(test)]
mod opening_tests;
mod output_plan;
#[cfg(test)]
pub(crate) mod password_tests;
pub(crate) mod plan;
mod retry;
pub use output_plan::{OutputItem, OutputPlan, OutputRules, WriteMode};
pub(crate) use retry::Retry;
#[cfg(test)]
mod sevenzip_password_tests;
#[cfg(test)]
mod tests;
use crate::Archive;
pub use control::Control;
pub(crate) use execute::{conversion, initial, run};
pub(crate) use plan::Job;
use std::sync::Arc;
use xdzip_codec_api::Cancellation;

/// Default hard limits meter actual bytes independently of archive declarations.
pub const MAX_FILE_BYTES: u64 = 8 * 1024 * 1024 * 1024;
/// Per-task decompressed byte ceiling, including failed or repeated decoding.
pub const MAX_TASK_BYTES: u64 = 20 * 1024 * 1024 * 1024;
/// Explicitly confirmed ZIP extraction only. Other consumers keep the defaults.
pub const LARGE_FILE_BYTES: u64 = 32 << 30;
/// Hard ceiling on cumulative decode and output, including failed attempts.
pub const LARGE_TASK_BYTES: u64 = 64 << 30;

/// Maximum accepted tasks, including undelivered terminal snapshots.
pub const MAX_TASKS: usize = 32;
/// UTF-8 bytes accepted from a password response, independently of creation policy.
pub const MAX_PASSWORD_BYTES: usize = 1024;

/// A private opening or extraction credential. Events carry no credential data.
#[derive(Clone)]
pub struct Password {
    text: zeroize::Zeroizing<String>,
    pea_keyfile: Option<PeaKeyfile>,
}

/// Shared zeroizing contents of a PEA key file selected by the host.
#[derive(Clone)]
pub struct PeaKeyfile(std::sync::Arc<zeroize::Zeroizing<Vec<u8>>>);

impl PeaKeyfile {
    /// Read the fixed-length format prefix from an ordinary file without following links.
    pub fn open(path: &std::path::Path) -> Result<Self, &'static str> {
        use std::io::Read;
        let limit = xdzip_codec_pea::PeaCodec::MAX_KEYFILE;
        let mut contents = zeroize::Zeroizing::new(Vec::with_capacity(limit));
        xdzip_io::open_regular_nofollow(path)
            .and_then(|file| file.take(limit as u64).read_to_end(&mut contents))
            .map_err(|_| "keyfile_unreadable")?;
        if contents.is_empty() {
            return Err("keyfile_empty");
        }
        Ok(Self(std::sync::Arc::new(contents)))
    }
}

impl Password {
    /// Preserve all UTF-8 bytes, including empty values, whitespace and controls.
    pub fn new(value: String) -> Result<Self, &'static str> {
        let value = zeroize::Zeroizing::new(value);
        if value.len() > MAX_PASSWORD_BYTES || value.capacity() > 4 * MAX_PASSWORD_BYTES {
            return Err("invalid_password");
        }
        // Copy only the bounded contents, rather than retaining an oversized caller capacity.
        Ok(Self {
            text: zeroize::Zeroizing::new(value.as_str().to_owned()),
            pea_keyfile: None,
        })
    }
    /// Borrow only for the synchronous codec call.
    pub fn expose(&self) -> &str {
        &self.text
    }
    /// Preserve the previously opened key file across the session and its tasks.
    pub fn with_pea_keyfile(mut self, keyfile: PeaKeyfile) -> Self {
        self.pea_keyfile = Some(keyfile);
        self
    }
    pub(crate) fn pea_keyfile(&self) -> &[u8] {
        self.pea_keyfile
            .as_ref()
            .map_or(&[], |value| value.0.as_slice())
    }
    pub(crate) fn bytes(&self) -> usize {
        self.text.len() + self.pea_keyfile().len()
    }
}
impl std::fmt::Debug for Password {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("[REDACTED]")
    }
}

/// Existing regular-file policy. Links and source archives remain protected.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConflictPolicy {
    /// Ask with a fresh prompt identity and an inspected existing-file version.
    Ask,
    /// Leave the existing destination intact.
    Skip,
    /// Publish to a fresh portable suffixed name.
    Rename,
    /// Replace the inspected ordinary file by a whole-file rename.
    Overwrite,
}
impl ConflictPolicy {
    /// Stable UI codes; unknown values cannot become an overwrite decision.
    pub fn from_code(value: u8) -> Option<Self> {
        Some(match value {
            0 => Self::Ask,
            1 => Self::Skip,
            2 => Self::Rename,
            3 => Self::Overwrite,
            _ => return None,
        })
    }
}
/// Explicit host-selected extraction intent. Archive names never supply the target root.
#[derive(Clone, Debug)]
pub struct Options {
    /// Absolute existing destination directory selected in the host UI.
    pub target: String,
    /// Include every physical entry, independent of the current view.
    pub all: bool,
    /// Physical decimal IDs or d-prefixed navigation IDs, at most 100,000.
    pub selected: Vec<String>,
    /// Safe directory ID whose prefix is removed for selected-file output.
    pub directory: String,
    /// Derive one archive-named child grant under the selected directory.
    pub create_folder: bool,
    /// 0: legacy, 1: smart wrapper, 2: always add an archive-named wrapper.
    pub shell_layout: u8,
    /// Initial ordinary-file conflict policy.
    pub conflict: ConflictPolicy,
    /// Permit declared ratios above 1000:1, retaining all hard byte limits.
    pub allow_high_ratio: bool,
}
impl Options {
    pub(crate) fn bounded(&self) -> bool {
        self.shell_layout <= 2
            && (self.shell_layout == 0 || (self.all && self.directory.is_empty()))
            && !self.target.is_empty()
            && self.target.len() <= 4096
            && !self.target.contains('\0')
            && std::path::Path::new(&self.target).is_absolute()
            && self.directory.len() <= 21
            && self.selected.len() <= xdzip_codec_api::MAX_ENTRIES
            && self
                .selected
                .iter()
                .all(|id| !id.is_empty() && id.len() <= if id.starts_with('q') { 96 } else { 21 })
            && (self.all || !self.selected.is_empty())
    }
    pub(crate) fn bytes(&self) -> usize {
        self.target.capacity()
            + self.directory.capacity()
            + self.selected.capacity() * std::mem::size_of::<String>()
            + self.selected.iter().map(String::capacity).sum::<usize>()
    }
}
/// Execution state; terminal states are published only after staging cleanup.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Status {
    /// Accepted and waiting for the sole heavy worker.
    Queued,
    /// Acquiring target capabilities and format locators.
    Preparing,
    /// Decoding a verified admitted file.
    Running,
    /// A pause is requested but the worker has not reached a safe boundary yet.
    Pausing,
    /// The worker is parked at a progress checkpoint, retaining its serial slot.
    Paused,
    /// Re-reading a complete private archive before whole-file publication.
    Verifying,
    /// Awaiting an explicit conflict response.
    Waiting,
    /// Awaiting a one-use password response through the independent control lane.
    WaitingPassword,
    /// Publishing one complete file.
    Committing,
    /// Cancellation was requested; it has not yet finished.
    Cancelling,
    /// Closing and removing only known private staging objects.
    Cleaning,
    /// Every admitted file completed or was explicitly skipped.
    Succeeded,
    /// A stable error stopped execution; earlier committed files remain.
    Failed,
    /// Cancellation completed; earlier committed files remain.
    Cancelled,
}
impl Status {
    /// Stable bridge label, independent of translated UI text.
    pub fn code(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Preparing => "preparing",
            Self::Running => "running",
            Self::Pausing => "pausing",
            Self::Paused => "paused",
            Self::Verifying => "verifying",
            Self::Waiting => "waiting",
            Self::WaitingPassword => "waiting_password",
            Self::Committing => "committing",
            Self::Cancelling => "cancelling",
            Self::Cleaning => "cleaning",
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }
    /// Whether no more task work or prompts will be produced.
    pub fn terminal(self) -> bool {
        matches!(self, Self::Succeeded | Self::Failed | Self::Cancelled)
    }
}
/// Versioned conflict prompt. It grants no filesystem access to the GUI.
#[derive(Clone, Debug)]
pub struct Prompt {
    /// Fresh per-task response identity, never reused.
    pub id: u64,
    /// Safe escaped relative name.
    pub name: String,
    /// Existing ordinary-file bytes.
    pub existing_bytes: u64,
    /// Incoming declared bytes, not yet verified.
    pub incoming_bytes: u64,
    /// Existing filesystem modification time in Unix seconds, if representable.
    pub existing_modified: Option<u64>,
    /// Incoming ZIP local DOS date/time; no timezone is inferred.
    pub incoming_modified_dos: u32,
    /// Tentative safe output path, re-evaluated on confirmation.
    pub rename_path: String,
    /// False when replacing would overwrite the selected archive.
    pub overwrite_allowed: bool,
}
/// A password request contains display metadata only, never a secret or verifier.
#[derive(Clone, Debug)]
pub struct PasswordPrompt {
    /// Fresh per-task response identity, shared with conflict prompt numbering.
    pub id: u64,
    /// Escaped relative name requiring this password.
    pub name: String,
    /// A previous password failed the entry's password verifier.
    pub retry: bool,
}
/// Actual completed file observation, independent of UI strings and icons.
#[derive(Clone, Debug)]
pub struct Outcome {
    /// Escaped relative name, capped at 1024 bytes for ordinary outcomes or 4096 for mappings.
    pub name: String,
    /// Original relative path for an output published under a different name.
    pub original_name: Option<String>,
    /// Actual file's admitted byte size.
    pub size: u64,
    /// Stable status: completed, skipped or unfinished.
    pub status: &'static str,
    /// Fixed error code, never arbitrary OS text.
    pub error: &'static str,
}
/// Operation identity shared by task scheduling and display snapshots.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TaskKind {
    /// Move archive entries through a verified whole-container rewrite.
    Move,
    /// Rename one archive entry through a verified whole-container rewrite.
    Rename,
    /// Remove archive entries through a verified whole-container rewrite.
    Delete,
    /// Replace the verified text of one regular archive entry.
    ReplaceText,
    /// Replace only the archive-wide ZIP comment.
    Comment,
    /// Publish a prepared private item to a native file-promise destination.
    ExportCopy,
    /// Verified private copies offered to an external copy operation.
    Export,
    /// Publish selected archive entries.
    Extract,
    /// Verified additions from another reader.
    CopyEntries,
    /// Convert archive entries without replacing the source.
    Convert,
    /// Join or repartition a verified volume stream.
    Volumes,
    /// Publish a new complete archive.
    Create,
    /// Atomically replace an explicitly selected archive after full validation.
    Update,
    /// Read and validate an archive without filesystem output.
    Check,
}
impl TaskKind {
    /// Stable bridge label, independent of translated text.
    pub fn code(self) -> &'static str {
        match self {
            Self::ExportCopy => "export-copy",
            Self::Export => "export",
            Self::Extract => "extract",
            Self::CopyEntries => "copy-entries",
            Self::Convert => "convert",
            Self::Volumes => "volumes",
            Self::Create => "create",
            Self::Update => "update",
            Self::Move => "move",
            Self::Rename => "rename",
            Self::Delete => "delete",
            Self::ReplaceText => "replace-text",
            Self::Comment => "comment",
            Self::Check => "check",
        }
    }
}
/// Bounded replaceable display snapshot. Counters describe actual work, not a timer simulation.
#[derive(Clone, Debug)]
pub struct Snapshot {
    // Kept in the runtime only. No paths, selectors or handles cross the UI bridge for retry.
    pub(crate) retry: Option<Arc<Retry>>,
    /// Operation identity. Checking never grants output authority.
    pub kind: TaskKind,
    /// Original check input for display, never a destination or output authority.
    pub source: String,
    /// Validated check format, independent of a user-controlled extension.
    pub format: &'static str,
    /// True for whole-archive creation; false for per-file extraction.
    pub creating: bool,
    /// False while a creation input tree is still being scanned.
    pub total_known: bool,
    /// Opaque task identity across session changes.
    pub id: u64,
    /// Original archive session; source failures cannot invalidate a different session.
    pub session: u64,
    /// Current execution status.
    pub status: Status,
    /// Display-only output location.
    pub target: String,
    /// Local file produced by an explicit temporary-open intent, never an archive URL.
    pub open_path: String,
    /// Original volume paths kept for subsequent viewer exports, even after a session is stale.
    pub open_sources: Vec<String>,
    /// Opening-time file identities, protecting aliases of the original volumes.
    pub open_identities: Vec<String>,
    /// New physical member ID after a successful text replacement.
    pub replacement_entry: u64,
    /// Identity of the verified replacement archive, obtained before publication.
    pub replacement_identity: String,
    /// Escaped current relative filename.
    pub current: String,
    /// Declared admitted file count, excluding directories.
    pub files: u64,
    /// Declared admitted bytes, not a write authority.
    pub declared_bytes: u64,
    /// Actual decoded bytes accepted by the host meter.
    pub decoded_bytes: u64,
    /// Actual source reads during a read-only check, including header reads and retries.
    pub read_bytes: u64,
    /// Physical entries in a check or pending batched extraction, including directories.
    pub physical_records: u64,
    /// Current one-based extraction batch. Zero outside batched extraction.
    pub batch_index: u64,
    /// Total number of reviewed batches in this extraction.
    pub batch_count: u64,
    /// Finished batched records including directories and explicit skips.
    pub batch_processed: u64,
    /// Contiguous prefix of physical entries that finished all required checks.
    pub verified_records: u64,
    /// Non-directory files whose required checks completed, including empty files.
    pub verified_files: u64,
    /// Declared payload bytes in fully verified non-directory files, never written bytes.
    pub verified_bytes: u64,
    /// Actual bytes successfully written into private stages.
    pub written_bytes: u64,
    /// Actual bytes in successfully published complete files.
    pub committed_bytes: u64,
    /// Published regular files.
    pub committed_files: u64,
    /// Explicitly skipped existing regular files.
    pub skipped_files: u64,
    /// Directories actually created; cancellation does not roll them back.
    pub created_directories: u64,
    /// Monotonic wall-clock elapsed milliseconds.
    pub elapsed_ms: u64,
    /// Stable error code, without OS text or arbitrary archive strings.
    pub error: String,
    /// Cleanup could not remove all known staging objects.
    pub cleanup_warning: bool,
    /// A runtime panic prevents proving exact final publication counts.
    pub outcome_uncertain: bool,
    /// Possible previous private workspaces found at the target; never auto-deleted.
    pub leftovers: u64,
    /// Present only for the latest outstanding conflict.
    pub prompt: Option<Prompt>,
    /// Present only while waiting for the latest one-use password response.
    pub password_prompt: Option<PasswordPrompt>,
    /// Actual file outcomes and rename mappings, at most 128 records, shared by progress snapshots.
    pub details: std::sync::Arc<Vec<Outcome>>,
    /// Number of records omitted from this bounded display history, which prioritizes mappings.
    pub omitted_details: u64,
    /// True if the result needs an external reader: numbered split ZIP.
    pub external_reader: bool,
    /// Number of published archive parts; zero for extraction or failed creation.
    pub output_parts: u64,
}
impl Snapshot {
    /// Only in-process streams can park without violating worker timeouts.
    pub fn can_pause(&self) -> bool {
        self.status == Status::Running
            && matches!(
                self.kind,
                TaskKind::Extract | TaskKind::Create | TaskKind::Check
            )
            && xdzip_codec_api::registry::formats()
                .iter()
                .any(|f| f.label == self.format && f.worker_id.is_none())
    }

    /// Physical records still pending in this session, independent of display history.
    pub fn retry_count(&self) -> u64 {
        self.retry.as_ref().map_or(0, |r| r.remaining() as u64)
    }
    pub(crate) fn record(
        &mut self,
        name: &str,
        size: u64,
        status: &'static str,
        error: &'static str,
    ) {
        self.record_outcome(name, None, size, status, error);
    }

    pub(crate) fn record_mapping(&mut self, original: &str, output: &str, size: u64) {
        self.record_outcome(output, Some(original.into()), size, "completed", "");
    }

    fn record_outcome(
        &mut self,
        name: &str,
        original_name: Option<String>,
        size: u64,
        status: &'static str,
        error: &'static str,
    ) {
        let records = std::sync::Arc::make_mut(&mut self.details);
        if records.len() == 128 {
            self.omitted_details += 1;
            let ordinary = records.iter().position(|row| row.original_name.is_none());
            match ordinary {
                Some(index) => {
                    records.remove(index);
                }
                None if original_name.is_some() || status == "unfinished" => {
                    records.remove(0);
                }
                None => return,
            }
        }
        let limit = if original_name.is_some() { 4096 } else { 1024 };
        records.push(Outcome {
            name: name[..name.floor_char_boundary(name.len().min(limit))].into(),
            original_name,
            size,
            status,
            error,
        });
    }
}
/// Relative descriptor for an external copy, never a host pathname.
#[derive(Debug)]
pub struct ExportEntry {
    /// Validated relative path under the private payload directory.
    pub name: String,
    /// Directory, including implicit parent directories.
    pub directory: bool,
    /// Declared bytes; the export task verifies content before exposing it.
    pub size: u64,
}
impl Archive {
    pub(crate) fn export_manifest(
        &self,
        options: &Options,
        cancel: &Cancellation,
    ) -> Result<Vec<ExportEntry>, &'static str> {
        if self.disk.is_some() {
            let mut options = options.clone();
            options.selected = self.resolve_query_selectors(&options.selected, cancel)?;
            return self
                .task_view(&options.selected, options.all, &options.directory, cancel)?
                .export_manifest(&options, cancel);
        }
        self.source.validate().map_err(|_| "source_changed")?;
        let planned = plan::prepare(self, options, cancel, true)?;
        let mut entries = std::collections::BTreeMap::<String, ExportEntry>::new();
        let mut bytes = 0usize;
        for item in planned {
            let row = &self.rows[item.index];
            if row.link {
                return Err("unsupported_feature");
            }
            for end in 1..=item.path.parts().len() {
                let name = item.path.parts()[..end].join("/");
                let directory = end < item.path.parts().len() || row.directory;
                if let Some(old) = entries.get(&name) {
                    if old.directory != directory || !directory {
                        return Err("name_collision");
                    }
                } else {
                    bytes += name.len() + 32;
                    if bytes > 4 * 1024 * 1024 || entries.len() >= 100_000 {
                        return Err("resource_limit");
                    }
                    entries.insert(
                        name.clone(),
                        ExportEntry {
                            name,
                            directory,
                            size: if directory { 0 } else { row.size },
                        },
                    );
                }
            }
        }
        if entries.is_empty() {
            return Err("invalid_selection");
        }
        Ok(entries.into_values().collect())
    }
    pub(crate) fn export_job(
        &self,
        mut options: Options,
        cancel: &Cancellation,
    ) -> Result<Job, &'static str> {
        if self.disk.is_some() {
            options.selected = self.resolve_query_selectors(&options.selected, cancel)?;
            return self
                .task_view(&options.selected, options.all, &options.directory, cancel)?
                .export_job(options, cancel);
        }
        self.export_manifest(&options, cancel)?;
        let cache = std::path::PathBuf::from(&options.target);
        let mut job = self.extraction_job_with_names(options, cancel, true)?;
        let ids = self.source.identities().map_err(|_| "source_changed")?;
        let grant = xdzip_io::Grant::temporary(&cache, &ids).map_err(|e| match e {
            xdzip_io::OutputError::Limit => "resource_limit",
            xdzip_io::OutputError::UnsafeTarget => "unsafe_target",
            _ => "output_io",
        })?;
        job.options.target = grant.display_path().to_string_lossy().into_owned();
        job.temporary = Some(grant);
        Ok(job)
    }

    /// Freeze selectors and input identity without creating a destination object.
    pub(crate) fn extraction_job(
        &self,
        options: Options,
        cancel: &Cancellation,
    ) -> Result<Job, &'static str> {
        self.extraction_job_with_names(options, cancel, false)
    }

    pub(crate) fn extraction_job_with_names(
        &self,
        options: Options,
        cancel: &Cancellation,
        fixed_names: bool,
    ) -> Result<Job, &'static str> {
        self.extraction_with_rules(options, cancel, fixed_names, &OutputRules::default())
    }
    pub(crate) fn extraction_with_rules(
        &self,
        mut options: Options,
        cancel: &Cancellation,
        fixed_names: bool,
        rules: &OutputRules,
    ) -> Result<Job, &'static str> {
        rules.apply(&mut options)?;
        if options.selected.iter().any(|v| v.starts_with('q')) {
            options.selected = self.resolve_query_selectors(&options.selected, cancel)?;
        }

        if self.disk.is_some() && !rules.batches {
            options.selected = self.resolve_query_selectors(&options.selected, cancel)?;
            return self
                .task_view(&options.selected, options.all, &options.directory, cancel)?
                .extraction_with_rules(options, cancel, fixed_names, rules);
        }
        if self.payload_subset && self.rows.iter().any(|e| e.link) {
            return Err("unsupported_link");
        }
        self.source.validate().map_err(|_| "source_changed")?;
        let source = self.source.fork().map_err(|_| "source_changed")?;
        let (planned, batches) = if rules.batches {
            if fixed_names {
                return Err("invalid_options");
            }
            (
                Vec::new(),
                Some(batch::Batches::prepare(self, &options, rules, cancel)?),
            )
        } else {
            (
                plan::prepare_with(self, &options, cancel, fixed_names, rules)?,
                None,
            )
        };
        if rules.reconcile
            && (options.shell_layout != 0
                || options.conflict != ConflictPolicy::Ask
                || rules.mode != WriteMode::All
                || planned.iter().any(|p| self.rows[p.index].link))
        {
            return Err("invalid_options");
        }
        let links_pending = planned
            .iter()
            .any(|p| self.rows[p.index].link && self.rows[p.index].encrypted);
        Ok(Job {
            source,
            password: self.password.clone(),
            format: self.format,
            rows: Arc::clone(&self.rows),
            subset: self.payload_subset,
            planned,
            batches,
            rules: rules.clone(),
            resume: None,
            options,
            session: self.key.session.get(),
            links_pending,
            temporary: None,
            target_identity: None,
            open_path: String::new(),
        })
    }
    pub(crate) fn open_entry_job(
        &self,
        entry: u64,
        cache: &std::path::Path,
        cancel: &Cancellation,
    ) -> Result<Job, &'static str> {
        Some(self.entry(entry).map_err(|_| "invalid_selection")?)
            .filter(|r| {
                r.id.get() == entry
                    && !r.directory
                    && !r.link
                    && (r.unix_mode & 0o170000 == 0 || r.unix_mode & 0o170000 == 0o100000)
            })
            .ok_or("unsupported_feature")?;
        let options = Options {
            target: cache.to_string_lossy().into_owned(),
            all: false,
            selected: vec![entry.to_string()],
            directory: String::new(),
            create_folder: false,
            shell_layout: 0,
            conflict: ConflictPolicy::Ask,
            allow_high_ratio: false,
        };
        let mut job = self.extraction_job_with_names(options, cancel, true)?;
        if job.planned.len() != 1 {
            return Err("invalid_selection");
        }
        let filename = job.planned[0]
            .path
            .parts()
            .last()
            .ok_or("invalid_selection")?
            .clone();
        let path = xdzip_domain::path::PortablePath::parse(&filename).ok_or("invalid_selection")?;
        // Validate original names before flattening. Random private destinations
        // isolate duplicate archive names and separate open requests.
        let ids = self.source.identities().map_err(|_| "source_changed")?;
        let grant = xdzip_io::Grant::temporary(cache, &ids).map_err(|e| match e {
            xdzip_io::OutputError::Limit => "resource_limit",
            xdzip_io::OutputError::UnsafeTarget => "unsafe_target",
            _ => "output_io",
        })?;
        cancel.check().map_err(|_| "cancelled")?;
        job.options.target = grant.display_path().to_string_lossy().into_owned();
        job.open_path = grant
            .display_path()
            .join(&filename)
            .to_string_lossy()
            .into_owned();
        if job.options.target.len() > 4096 || job.open_path.len() > 4096 {
            return Err("invalid_options");
        }
        job.planned[0].path = path;
        job.temporary = Some(grant);
        Ok(job)
    }
}
