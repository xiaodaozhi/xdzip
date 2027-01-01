// crates/xdzip-runtime/src/updating.rs

//! Whole-archive edit with frozen source, input tree, full verification and one commit.
use crate::extraction::{ConflictPolicy, Control, Prompt, Snapshot, Status, TaskKind};
use crate::{Archive, creation, extraction, formats::codec, source::Source};
use std::{
    collections::BTreeMap,
    io::Read,
    path::PathBuf,
    sync::Arc,
    time::{Instant, UNIX_EPOCH},
};
use xdzip_codec_api::{
    Cancellation, Entry,
    encode::*,
    payload::{DecodeError, DecodedSink},
};
use xdzip_domain::path::archive_components;
use xdzip_io::{ArchiveUpdate, InputTree};

pub(crate) mod comment;
mod entries;
pub(crate) mod history;
pub(crate) mod maintenance;
mod moving;
mod protection;
mod volumes;
use entries::Selection;
pub use entries::{EntryEdit, EntryEditOptions, valid_entry_name};
pub use moving::MoveOptions;
pub(super) use protection::protected_rewrite;
pub use volumes::VolumeEdit;

/// Explicit host edit intent; the runtime resolves the opaque directory identity.
#[derive(Clone, Debug)]
pub struct Options {
    /// Absolute local input paths, reauthorized through a frozen no-follow tree.
    pub inputs: Vec<String>,
    /// Current archive directory ID; empty denotes the archive root.
    pub directory: String,
    /// Legacy addition option and internal move policy. Additions reject exact duplicates.
    pub conflict: ConflictPolicy,
}
impl Options {
    pub(crate) fn bounded(&self) -> bool {
        !self.inputs.is_empty()
            && self.inputs.len() <= 100_000
            && self.directory.len() <= 21
            && self.inputs.iter().all(|p| {
                !p.contains('\0') && p.len() <= 4096 && std::path::Path::new(p).is_absolute()
            })
            && self.inputs.iter().map(String::len).sum::<usize>() <= 4 * 1024 * 1024
    }
    pub(crate) fn bytes(&self) -> usize {
        self.inputs.iter().map(|p| p.capacity() + 24).sum::<usize>() + self.directory.capacity()
    }
}
/// Fingerprint a bounded ordinary copy without following a substituted symlink.
pub fn external_digest(path: &std::path::Path) -> Option<String> {
    let mut file = xdzip_io::open_regular_readonly(path).ok()?;
    let length = file.metadata().ok()?.len();
    if length > NESTED_LIMIT as u64 {
        return None;
    }
    let mut digest = blake3::Hasher::new();
    if std::io::copy(&mut file.by_ref().take(length + 1), &mut digest).ok()? != length {
        return None;
    }
    Some(digest.finalize().to_hex().to_string())
}

pub(crate) const NESTED_LIMIT: usize = 64 * 1024 * 1024;

pub(crate) struct Job {
    parent: Option<Box<Job>>,
    history: Option<history::Shared>,
    volume_output: Option<Box<creation::VolumeOutput>>,
    source: Source,
    rows: Arc<Vec<Entry>>,
    format: xdzip_codec_api::Format,
    password: Option<extraction::Password>,
    options: Options,
    prefix: String,
    session: u64,
    operation: Operation,
}
enum Operation {
    Protection(Option<creation::Password>, bool),
    Restore(bool),
    Sync(Box<maintenance::Sync>),
    Add(Option<Vec<xdzip_io::InputSelection>>),
    CopyEntries(Option<Box<extraction::Job>>),
    Move(moving::Moves),
    Edit(entries::Edit),
    Replace { index: usize, content: Vec<u8> },
}
impl Job {
    pub(crate) fn record(mut self, history: &history::Shared) -> Self {
        let mut outer = &mut self;
        while let Some(ref mut parent) = outer.parent {
            outer = parent;
        }
        outer.history = Some(history.clone());
        self
    }

    // Bind each private copy to the exact original member, not just its filename or size.
    pub(crate) fn with_parents(
        mut self,
        parents: &[Option<Archive>],
        cancel: &Cancellation,
    ) -> Result<Self, &'static str> {
        let mut layer = &mut self;
        for ancestor in parents.iter().rev() {
            let parent = ancestor.as_ref().ok_or("stale_session")?;
            let entry = layer.source.parent_entry;
            if !parent.can_update() || entry == 0 || !layer.source.nested() {
                return Err("unsupported_feature");
            }
            let bytes = parent.comparison_bytes(entry, cancel, NESTED_LIMIT)?;
            let mut source = layer.source.fork().map_err(|_| "source_changed")?;
            if source.length() != bytes.len() as u64 {
                return Err("source_changed");
            }
            let mut buf = [0u8; 16384];
            for chunk in bytes.chunks(buf.len()) {
                cancel.check().map_err(|_| "cancelled")?;
                source
                    .read_exact(&mut buf[..chunk.len()])
                    .map_err(|_| "source_changed")?;
                if &buf[..chunk.len()] != chunk {
                    return Err("source_changed");
                }
            }
            let index = usize::try_from(entry - 1).map_err(|_| "invalid_selection")?;
            if !parent
                .rows
                .get(index)
                .is_some_and(|row| row.id.get() == entry && !row.directory && !row.link)
            {
                return Err("invalid_selection");
            }
            layer = layer.parent.insert(Box::new(Job {
                source: parent.source.fork().map_err(|_| "source_changed")?,
                rows: Arc::clone(&parent.rows),
                format: parent.format,
                password: parent.password.clone(),
                options: Options {
                    inputs: vec![],
                    directory: String::new(),
                    conflict: ConflictPolicy::Ask,
                },
                session: parent.key.session.get(),
                prefix: String::new(),
                parent: None,
                history: None,
                volume_output: None,
                operation: Operation::Replace {
                    index,
                    content: vec![],
                },
            }));
        }
        if layer.source.nested() {
            return Err("stale_session");
        }
        Ok(self)
    }
    pub fn retained_bytes(&self) -> usize {
        self.options.bytes()
            + self.volume_output.as_ref().map_or(0, |o| o.bytes())
            + self.parent.as_ref().map_or(0, |p| p.retained_bytes())
            + self
                .password
                .as_ref()
                .map_or(0, extraction::Password::bytes)
            + self.source.retained_bytes()
            + self
                .rows
                .iter()
                .map(|row| std::mem::size_of::<Entry>() + row.metadata_capacity())
                .sum::<usize>()
            + match &self.operation {
                Operation::Protection(password, _) => {
                    password.as_ref().map_or(0, |p| p.expose().len())
                }
                Operation::Restore(_) => 0,
                Operation::Sync(sync) => sync.bytes(),
                Operation::Add(selection) => selection.as_ref().map_or(0, |s| {
                    s.capacity() * std::mem::size_of::<xdzip_io::InputSelection>()
                }),
                Operation::CopyEntries(input) => input.as_ref().map_or(0, |j| j.retained_bytes()),
                Operation::Move(moves) => moves.bytes(),
                Operation::Edit(edit) => edit.bytes(),
                Operation::Replace { content, .. } => content.capacity(),
            }
    }
}
impl Archive {
    pub(crate) fn can_update(&self) -> bool {
        self.update_allowed
    }

    #[cfg(test)]
    pub(crate) fn replace_text_job(
        &self,
        entry: u64,
        draft: &std::path::Path,
        expected: Option<xdzip_io::FileIdentity>,
        cancel: &Cancellation,
    ) -> Result<Job, &'static str> {
        self.replace_file_job(entry, draft, expected, None, cancel)
    }
    pub(crate) fn replace_file_job(
        &self,
        entry: u64,
        draft: &std::path::Path,
        expected: Option<xdzip_io::FileIdentity>,
        external_digest: Option<&str>,
        cancel: &Cancellation,
    ) -> Result<Job, &'static str> {
        let limit = if external_digest.is_some() {
            NESTED_LIMIT
        } else {
            16 * 1024 * 1024
        };
        if !self.can_update() {
            return Err("unsupported_feature");
        }
        if let Some(identity) = expected
            && self
                .source
                .identities()
                .map_err(|_| "source_changed")?
                .first()
                != Some(&identity)
        {
            return Err("source_changed");
        }
        let index = entry
            .checked_sub(1)
            .and_then(|index| usize::try_from(index).ok())
            .ok_or("invalid_selection")?;
        let row = self.rows.get(index).ok_or("invalid_selection")?;
        if row.id.get() != entry
            || row.directory
            || row.link
            || !matches!(row.unix_mode & 0o170000, 0 | 0o100000)
            || row.size > limit as u64
        {
            return Err("unsupported_feature");
        }
        let metadata = std::fs::symlink_metadata(draft).map_err(|_| "source_io")?;
        if !metadata.is_file() || metadata.len() > limit as u64 {
            return Err("invalid_options");
        }
        let stopped = || cancel.check().is_err();
        let tree = InputTree::scan(&[draft.to_owned()], vec![], &stopped).map_err(|e| e.code())?;
        if tree.entries().len() != 1
            || tree.entries()[0].directory
            || tree.entries()[0].size > limit as u64
        {
            return Err("invalid_options");
        }
        let mut content = Vec::with_capacity(tree.entries()[0].size as usize);
        let mut reader = tree.open(0).map_err(|e| e.code())?;
        let mut buffer = [0; 64 * 1024];
        loop {
            cancel.check().map_err(|_| "cancelled")?;
            let size = reader.read(&mut buffer).map_err(|_| "source_changed")?;
            if size == 0 {
                break;
            }
            if content.len() + size > limit {
                return Err("resource_limit");
            }
            content.extend_from_slice(&buffer[..size]);
        }
        tree.validate(&stopped).map_err(|e| e.code())?;
        if let Some(expected) = external_digest {
            if blake3::hash(&content).to_hex().as_str() != expected {
                return Err("source_changed");
            }
        } else {
            crate::preview::text_with_limit(&content, limit * 2)?;
        }
        Ok(Job {
            parent: None,
            history: None,
            volume_output: None,
            source: self.source.fork().map_err(|_| "source_changed")?,
            rows: Arc::clone(&self.rows),
            format: self.format,
            password: self.password.clone(),
            options: Options {
                inputs: vec![],
                directory: String::new(),
                conflict: ConflictPolicy::Ask,
            },
            prefix: String::new(),
            session: self.key.session.get(),
            operation: Operation::Replace { index, content },
        })
    }
    #[cfg(test)]
    pub(crate) fn update_job(
        &self,
        options: Options,
        cancel: &Cancellation,
    ) -> Result<Job, &'static str> {
        self.update_selected_job(options, None, cancel)
    }
    pub(crate) fn copy_entries_job(
        &self,
        from: &Archive,
        options: MoveOptions,
        cancel: &Cancellation,
    ) -> Result<Job, &'static str> {
        if !options.bounded() || !self.can_update() {
            return Err("unsupported_feature");
        }
        let prefix = std::str::from_utf8(
            self.directory_prefix(&options.target)
                .map_err(|_| "invalid_selection")?,
        )
        .map_err(|_| "unsafe_name")?
        .to_owned();
        let source = self.source.fork().map_err(|_| "source_changed")?;
        let protected = from
            .source
            .identities()
            .map_err(|_| "copy_source_changed")?;
        if source
            .identities()
            .map_err(|_| "source_changed")?
            .iter()
            .any(|id| protected.contains(id))
        {
            return Err("protected_source");
        }
        let input = from
            .extraction_job_with_names(
                extraction::Options {
                    selected: options.selected,
                    directory: options.directory,
                    all: false,
                    target: source.display_path().to_string_lossy().into_owned(),
                    create_folder: false,
                    shell_layout: 0,
                    conflict: options.conflict,
                    allow_high_ratio: false,
                },
                cancel,
                true,
            )
            .map_err(copy_input_error)?;
        Ok(Job {
            parent: None,
            history: None,
            volume_output: None,
            source,
            rows: Arc::clone(&self.rows),
            format: self.format,
            password: self.password.clone(),
            options: Options {
                inputs: vec![],
                directory: options.target,
                conflict: options.conflict,
            },
            prefix,
            session: self.key.session.get(),
            operation: Operation::CopyEntries(Some(Box::new(input))),
        })
    }
    fn addition_prefix(
        &self,
        options: &Options,
        cancel: &Cancellation,
    ) -> Result<String, &'static str> {
        if !options.bounded() {
            return Err("invalid_options");
        }
        if !self.can_update() {
            return Err("unsupported_feature");
        }
        self.checked_prefix(options, cancel)
    }
    fn checked_prefix(
        &self,
        options: &Options,
        cancel: &Cancellation,
    ) -> Result<String, &'static str> {
        let prefix = std::str::from_utf8(
            self.directory_prefix(&options.directory)
                .map_err(|_| "invalid_selection")?,
        )
        .map_err(|_| "unsafe_name")?
        .to_string();
        cancel.check().map_err(|_| "cancelled")?;
        Ok(prefix)
    }

    pub(crate) fn inspect_addition(
        &self,
        options: &Options,
        cancel: &Cancellation,
    ) -> Result<Vec<crate::service::InputInfo>, &'static str> {
        use crate::service::InputInfo;
        use std::collections::BTreeSet;
        let prefix = self.addition_prefix(options, cancel)?;
        self.source.validate().map_err(|_| "source_changed")?;
        let protected = self.source.identities().map_err(|_| "source_changed")?;
        let (names, _) = existing_names(&self.rows, cancel)?;
        let mut rows = Vec::with_capacity(options.inputs.len());
        let mut roots = Vec::new();
        let mut directories = BTreeSet::new();
        for (i, path) in options.inputs.iter().enumerate() {
            cancel.check().map_err(|_| "cancelled")?;
            let Ok(input) = xdzip_io::InputSelection::inspect(std::path::Path::new(path)) else {
                rows.push(InputInfo {
                    unavailable: true,
                    ..InputInfo::default()
                });
                continue;
            };
            let identity = input.selection.identity();
            rows.push(InputInfo {
                known: !input.directory,
                directory: input.directory,
                bytes: input.bytes,
                selection: Some(input.selection),
                unavailable: identity.is_some_and(|id| protected.contains(&id)),
                ..InputInfo::default()
            });
            if input.directory {
                directories.insert(input.path.clone());
            }
            if identity.is_some() {
                roots.push((i, input.path));
            }
        }

        // Each selected directory reserves its entire subtree. An occupied
        // descendant already reserves the root via existing_names, so no disk
        // recursion or lossy name normalization is needed here.
        let mut groups = BTreeMap::<String, Vec<usize>>::new();
        for (i, path) in roots {
            cancel.check().map_err(|_| "cancelled")?;
            if path.ancestors().skip(1).any(|p| directories.contains(p)) {
                continue;
            }
            let leaf = path
                .file_name()
                .and_then(|v| v.to_str())
                .ok_or("unsafe_name")?;
            let name = format!("{prefix}{leaf}");
            if archive_components(name.as_bytes(), false).is_none() {
                rows[i].unavailable = true;
                continue;
            }
            groups.entry(leaf.to_owned()).or_default().push(i);
        }
        if groups.is_empty() && !rows.iter().any(|row| row.unavailable) {
            return Err("empty_input");
        }
        for (leaf, group) in groups {
            cancel.check().map_err(|_| "cancelled")?;
            let existing = names.get(&format!("{prefix}{leaf}"));
            let duplicate = group.len() > 1;
            if existing.is_none() && !duplicate {
                continue;
            }
            let directory =
                existing.is_some_and(|e| e.0) || group.iter().any(|&i| rows[i].directory);
            for i in group {
                rows[i].existing = existing.is_some();
                rows[i].duplicate = duplicate;
                rows[i].directory_conflict = directory;
            }
        }
        self.source.validate().map_err(|_| "source_changed")?;
        Ok(rows)
    }

    pub(crate) fn protection_job(
        &self,
        password: Option<creation::Password>,
        headers: bool,
        confirmed: bool,
        cancel: &Cancellation,
    ) -> Result<Job, &'static str> {
        use xdzip_codec_api::Format;
        if !self.can_update()
            || self.source.nested()
            || !matches!(self.format, Format::SevenZip | Format::Zip)
            || (headers && (password.is_none() || self.format != Format::SevenZip))
            || !self.rows.iter().any(|row| !row.directory && row.size > 0)
            || self
                .rows
                .iter()
                .any(|row| row.link || (row.directory && row.size != 0))
            || (password.is_none() && !self.rows.iter().any(|row| row.encrypted))
            || (!confirmed && (password.is_none() || (self.format == Format::SevenZip && !headers)))
        {
            return Err("unsupported_feature");
        }
        existing_names(&self.rows, cancel)?;
        Ok(Job {
            parent: None,
            history: None,
            volume_output: None,
            source: self.source.fork().map_err(|_| "source_changed")?,
            rows: Arc::clone(&self.rows),
            format: self.format,
            password: self.password.clone(),
            options: Options {
                inputs: vec![],
                directory: String::new(),
                conflict: ConflictPolicy::Ask,
            },
            prefix: String::new(),
            session: self.key.session.get(),
            operation: Operation::Protection(password, headers),
        })
    }

    pub(crate) fn update_selected_job(
        &self,
        options: Options,
        selection: Option<Vec<xdzip_io::InputSelection>>,
        cancel: &Cancellation,
    ) -> Result<Job, &'static str> {
        let prefix = self.addition_prefix(&options, cancel)?;
        self.add_job(options, selection, prefix)
    }
    fn add_job(
        &self,
        options: Options,
        selection: Option<Vec<xdzip_io::InputSelection>>,
        prefix: String,
    ) -> Result<Job, &'static str> {
        Ok(Job {
            parent: None,
            history: None,
            volume_output: None,
            source: self.source.fork().map_err(|_| "source_changed")?,
            rows: Arc::clone(&self.rows),
            format: self.format,
            password: self.password.clone(),
            options,
            prefix,
            session: self.key.session.get(),
            operation: Operation::Add(selection),
        })
    }
}
pub(crate) fn initial(job: &Job, id: u64) -> Snapshot {
    let kind = match &job.operation {
        Operation::Protection(..)
        | Operation::Add(_)
        | Operation::Restore(_)
        | Operation::Sync(_) => TaskKind::Update,
        Operation::CopyEntries(_) => TaskKind::CopyEntries,
        Operation::Move(_) => TaskKind::Move,
        Operation::Edit(edit) => edit.kind(),
        Operation::Replace { .. } => TaskKind::ReplaceText,
    };
    if let Some(output) = &job.volume_output {
        let mut s = initial_for(
            job.source.display_path(),
            job.format,
            job.session,
            TaskKind::Volumes,
            id,
        );
        s.target = PathBuf::from(&output.target)
            .join(&output.name)
            .to_string_lossy()
            .into();
        return s;
    }
    let mut outer = job;
    while let Some(parent) = &outer.parent {
        outer = parent;
    }
    initial_for(
        outer.source.display_path(),
        outer.format,
        job.session,
        kind,
        id,
    )
}

fn initial_for(
    path: &std::path::Path,
    format: xdzip_codec_api::Format,
    session: u64,
    kind: TaskKind,
    id: u64,
) -> Snapshot {
    let mut snapshot = creation::initial(
        &creation::Job {
            target_identity: None,
            input_selection: None,
            options: creation::Options {
                exclusions: Default::default(),
                inputs: vec![],
                target: path.parent().unwrap_or(path).to_string_lossy().into(),
                name: path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into(),
                method: 8,
                level: 6,
                conflict: ConflictPolicy::Ask,
                sha256_manifest: false,
                volume_bytes: 0,
                solid: false,
                encrypt_headers: false,
                password: None,
            },
        },
        id,
    );
    snapshot.kind = kind;
    snapshot.source = path.to_string_lossy().into();
    snapshot.session = session;
    snapshot.format = format.label();
    snapshot
}
struct Additions<'a> {
    tree: Option<&'a InputTree>,
    copied: Option<&'a extraction::conversion::Prepared>,
    content: Option<&'a [u8]>,
    entries: Vec<EncodeEntry>,
    indices: Vec<usize>,
}
impl EncodeInput for Additions<'_> {
    fn entries(&self) -> &[EncodeEntry] {
        &self.entries
    }
    fn open(&self, index: usize) -> Result<Box<dyn Read + '_>, EncodeError> {
        if let Some(copied) = self.copied {
            return copied
                .open(self.indices[index], self.entries[index].size)
                .map_err(|_| EncodeError::Source);
        }
        if let Some(content) = self.content {
            return Ok(Box::new(std::io::Cursor::new(content)));
        }
        Ok(Box::new(
            self.tree
                .ok_or(EncodeError::Source)?
                .open(self.indices[index])
                .map_err(|_| EncodeError::Source)?,
        ))
    }
}
struct Verify<'a> {
    capture: Option<&'a mut xdzip_io::Stage>,
    digest: Option<Box<blake3::Hasher>>,
    original: Option<Box<dyn Read + 'a>>,
    work: &'a std::cell::Cell<u64>,
    bytes: u64,
    limit: u64,
    content: Option<&'a [u8]>,
}
impl DecodedSink for Verify<'_> {
    fn charge_skipped(&mut self, bytes: u64) -> Result<(), DecodeError> {
        self.work.set(
            self.work
                .get()
                .checked_add(bytes)
                .filter(|n| *n <= crate::extraction::MAX_TASK_BYTES)
                .ok_or(DecodeError::Limit)?,
        );
        Ok(())
    }
    fn write_chunk(&mut self, data: &[u8]) -> Result<(), DecodeError> {
        self.charge_skipped(data.len() as u64)?;
        if let Some(digest) = &mut self.digest {
            digest.update(data);
        }
        let offset = self.bytes;
        self.bytes = self
            .bytes
            .checked_add(data.len() as u64)
            .ok_or(DecodeError::Limit)?;
        if self.bytes > self.limit {
            return Err(DecodeError::Limit);
        }
        if let Some(stage) = &mut self.capture {
            std::io::Write::write_all(*stage, data).map_err(|_| DecodeError::SourceIo)?;
        }
        if let Some(original) = &mut self.original {
            let mut buffer = [0; 8192];
            for chunk in data.chunks(buffer.len()) {
                let part = &mut buffer[..chunk.len()];
                original
                    .read_exact(part)
                    .map_err(|_| DecodeError::SourceIo)?;
                if part != chunk {
                    return Err(DecodeError::Integrity);
                }
            }
        }
        if let Some(content) = self.content
            && content.get(offset as usize..self.bytes as usize) != Some(data)
        {
            return Err(DecodeError::Integrity);
        }
        Ok(())
    }
}
// A changed input invalidates the copy, not the destination reader's session.
// Only changes to the archive itself invalidate the browser's session.
// A replaced local input must leave that archive available for reopening.
fn addition_input_error(error: xdzip_io::InputError) -> &'static str {
    match error {
        xdzip_io::InputError::Changed => "input_changed",
        other => other.code(),
    }
}

fn copy_input_error(error: &'static str) -> &'static str {
    match error {
        "source_changed" | "stale_session" => "copy_source_changed",
        other => other,
    }
}
fn output(e: xdzip_io::OutputError) -> &'static str {
    match e {
        xdzip_io::OutputError::NoSpace => "disk_full",
        xdzip_io::OutputError::UnsafeTarget => "unsafe_target",
        xdzip_io::OutputError::TargetChanged => "source_changed",
        xdzip_io::OutputError::Limit => "resource_limit",
        xdzip_io::OutputError::Unsupported => "unsupported_filesystem",
        xdzip_io::OutputError::AccessDenied => "destination_access_denied",
        xdzip_io::OutputError::TargetMissing => "destination_missing",
        xdzip_io::OutputError::TargetType => "destination_type",
        _ => "output_io",
    }
}
fn emit(s: &mut Snapshot, start: Instant, publish: &mut dyn FnMut(Snapshot)) {
    s.elapsed_ms = start.elapsed().as_millis() as u64;
    publish(s.clone());
}
// Each exact path has one kind and at most one physical record. Implicit
// ancestors also occupy paths, so a file cannot hide existing descendants.
type Names = BTreeMap<String, (bool, Option<usize>)>;

fn existing_names(rows: &[Entry], cancel: &Cancellation) -> Result<(Names, usize), &'static str> {
    let mut names = BTreeMap::new();
    let mut budget = 0;
    for (index, row) in rows.iter().enumerate() {
        cancel.check().map_err(|_| "cancelled")?;
        let name = std::str::from_utf8(row.name_bytes())
            .map_err(|_| "unsafe_name")?
            .trim_end_matches('/');
        archive_components(name.as_bytes(), false).ok_or("unsafe_name")?;
        insert_name(&mut names, &mut budget, name, row.directory, Some(index))?;
    }
    Ok((names, budget))
}

fn insert_name(
    map: &mut Names,
    budget: &mut usize,
    name: &str,
    directory: bool,
    index: Option<usize>,
) -> Result<(), &'static str> {
    for end in name
        .match_indices('/')
        .map(|(end, _)| end)
        .chain([name.len()])
    {
        let path = &name[..end];
        let is_dir = end < name.len() || directory;
        let incoming = if end == name.len() { index } else { None };
        if let Some((kind, record)) = map.get_mut(path) {
            if *kind != is_dir || (record.is_some() && incoming.is_some()) {
                return Err("name_collision");
            }
            if incoming.is_some() {
                *record = incoming;
            }
        } else {
            *budget = budget.checked_add(path.len()).ok_or("resource_limit")?;
            if map.len() >= 100_000 || *budget > 16 * 1024 * 1024 {
                return Err("resource_limit");
            }
            map.insert(path.to_owned(), (is_dir, incoming));
        }
    }
    Ok(())
}
struct Resolved {
    name: String,
    directory_record: bool,
}
struct Planner<'a> {
    rows: &'a [Entry],
    names: Names,
    namespace_bytes: usize,
    keep: Vec<bool>,
    renames: Vec<Option<String>>,
    policy: ConflictPolicy,
    prompt: u64,
    control: &'a Control,
    snapshot: &'a mut Snapshot,
    start: Instant,
    publish: &'a mut dyn FnMut(Snapshot),
}
impl Planner<'_> {
    fn resolve(
        &mut self,
        mut name: String,
        directory: bool,
        size: u64,
    ) -> Result<Option<Resolved>, &'static str> {
        if let Some(&(existing_directory, original)) = self.names.get(&name) {
            if existing_directory != directory {
                return Err("name_collision");
            }
            if directory {
                return Ok(Some(Resolved {
                    name,
                    directory_record: original.is_some(),
                }));
            }
            let mut decision = self.policy;
            if decision == ConflictPolicy::Ask {
                self.prompt += 1;
                self.control.arm(self.prompt);
                self.snapshot.status = Status::Waiting;
                self.snapshot.prompt = Some(Prompt {
                    id: self.prompt,
                    name: name.clone(),
                    existing_bytes: original.map_or(0, |i| self.rows[i].size),
                    incoming_bytes: size,
                    existing_modified: None,
                    incoming_modified_dos: 0,
                    rename_path: String::new(),
                    overwrite_allowed: original.is_some(),
                });
                emit(self.snapshot, self.start, self.publish);
                let (answer, all) = self.control.wait()?;
                decision = answer;
                if all {
                    self.policy = answer;
                }
                self.snapshot.prompt = None;
            }
            match decision {
                ConflictPolicy::Skip => {
                    self.snapshot.skipped_files += 1;
                    return Ok(None);
                }
                ConflictPolicy::Overwrite => {
                    let i = original.ok_or("name_collision")?;
                    self.keep[i] = false;
                }
                ConflictPolicy::Rename => {
                    let stem = name.clone();
                    let mut fresh = None;
                    for number in 2..=10_000 {
                        let (parent, leaf) = stem
                            .rsplit_once('/')
                            .map_or((String::new(), stem.as_str()), |(p, n)| {
                                (format!("{p}/"), n)
                            });
                        let (base, ext) = leaf
                            .rsplit_once('.')
                            .filter(|(a, _)| !a.ends_with('/') && !a.is_empty())
                            .map_or((leaf, String::new()), |(a, b)| (a, format!(".{b}")));
                        let candidate = format!("{parent}{base} ({number}){ext}");
                        if !self.names.contains_key(&candidate) {
                            fresh = Some(candidate);
                            break;
                        }
                    }
                    name = fresh.ok_or("resource_limit")?;
                }
                ConflictPolicy::Ask => return Err("invalid_decision"),
            }
        }
        archive_components(name.as_bytes(), false).ok_or("unsafe_name")?;
        if !self.names.contains_key(&name) {
            insert_name(
                &mut self.names,
                &mut self.namespace_bytes,
                &name,
                directory,
                None,
            )?;
        }

        Ok(Some(Resolved {
            name,
            directory_record: false,
        }))
    }
}

pub(crate) fn run(mut job: Job, id: u64, control: &Control, publish: &mut dyn FnMut(Snapshot)) {
    let start = Instant::now();
    let mut s = initial(&job, id);
    let nested = job.parent.is_some();
    let result = loop {
        match run_layer(&mut job, id, control, &mut s, start, publish) {
            Err(error) => {
                if nested {
                    s.current = job
                        .source
                        .display_path()
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned();
                }
                break Err(error);
            }
            Ok(LayerResult::Finished) => break Ok(()),
            Ok(LayerResult::Rebuilt) => job = *job.parent.take().expect("verified parent"),
        }
        s.verified_files = 0;
        s.verified_bytes = 0;
        s.written_bytes = 0;
    };
    s.status = if result.is_ok() {
        Status::Succeeded
    } else if control.cancel.check().is_err() {
        Status::Cancelled
    } else {
        Status::Failed
    };
    s.error = result.err().unwrap_or_default().into();
    control.mark_terminal();
    emit(&mut s, start, publish);
}
enum LayerResult {
    Finished,
    Rebuilt,
}

fn run_layer(
    job: &mut Job,
    id: u64,
    control: &Control,
    s: &mut Snapshot,
    start: Instant,
    publish: &mut dyn FnMut(Snapshot),
) -> Result<LayerResult, &'static str> {
    let mut workspace = None;
    let result = (|| -> Result<LayerResult, &'static str> {
        s.status = Status::Preparing;
        emit(s, start, publish);
        let stopped = || control.cancel.check().is_err();
        control.cancel.check().map_err(|_| "cancelled")?;
        job.source.validate().map_err(|_| "source_changed")?;
        let ids = job.source.identities().map_err(|_| "source_changed")?;
        if job.source.nested() != job.parent.is_some()
            || ids.is_empty()
            || job.source.is_split() != job.volume_output.is_some()
        {
            return Err("unsupported_feature");
        }
        let mut authority = None;
        let mut destination = None;
        workspace = Some(if let Some(out) = &job.volume_output {
            let root = xdzip_io::Grant::for_selected_creation_with_sources(
                std::path::Path::new(&out.target),
                &ids,
            )
            .map_err(output)?;
            root.require_identity(out.target_identity).map_err(output)?;
            s.leftovers = root.leftover_count() as u64;
            destination.insert(root).workspace(id).map_err(output)?
        } else {
            authority
                .insert(ArchiveUpdate::open(job.source.display_path(), ids[0]).map_err(output)?)
                .workspace(id)
                .map_err(output)?
        });
        job.source.validate().map_err(|_| "source_changed")?;
        let w = workspace.as_mut().expect("created workspace");
        // Only the encoded and verified output stage is eligible for publication.
        let mut capture = matches!(job.operation, Operation::Protection(..))
            .then(|| w.stage().map_err(output))
            .transpose()?;
        let protection =
            protection::verify_source(job, capture.as_mut(), control, s, start, publish)?;
        if let Operation::Restore(redo) = job.operation {
            return history::restore(
                job,
                redo,
                control,
                w,
                authority.ok_or("unsupported_feature")?,
                s,
                &mut |s| emit(s, start, publish),
            );
        }
        let tree = if let Operation::Add(selection) = &job.operation {
            let tree = InputTree::scan_selected_for_archive(
                &job.options
                    .inputs
                    .iter()
                    .map(PathBuf::from)
                    .collect::<Vec<_>>(),
                selection.as_deref(),
                vec![w.input_exclusion()],
                &stopped,
                true,
                Default::default(),
            )
            .map_err(addition_input_error)?;
            if ids.iter().any(|id| tree.contains_identity(*id)) {
                return Err("protected_source");
            }
            Some(tree)
        } else {
            None
        };
        let copied = if let Operation::CopyEntries(input) = &mut job.operation {
            let input = *input.take().ok_or("invalid_selection")?;
            if input
                .source
                .identities()
                .map_err(|_| "copy_source_changed")?
                .contains(&ids[0])
            {
                return Err("protected_source");
            }
            Some(
                extraction::conversion::prepare(
                    input,
                    w.stage().map_err(output)?,
                    false,
                    control,
                    s,
                    start,
                    publish,
                )
                .map_err(copy_input_error)?,
            )
        } else {
            None
        };
        let (names, namespace_bytes) = existing_names(&job.rows, &control.cancel)?;
        let mut planner = Planner {
            rows: &job.rows,
            names,
            namespace_bytes,
            keep: vec![true; job.rows.len()],
            renames: vec![None; job.rows.len()],
            policy: job.options.conflict,
            prompt: 0,
            control,
            snapshot: s,
            start,
            publish,
        };
        let mut additions = Additions {
            tree: if let Operation::Sync(sync) = &job.operation {
                Some(&sync.tree)
            } else {
                tree.as_ref()
            },
            copied: copied.as_ref().map(|(input, _)| input),
            content: None,
            entries: vec![],
            indices: vec![],
        };
        if let Some((_, entries)) = &copied {
            for (index, entry) in entries.iter().enumerate() {
                control.cancel.check().map_err(|_| "cancelled")?;
                let name = format!("{}{}", job.prefix, entry.name);
                let Some(resolved) = planner.resolve(name, entry.directory, entry.size)? else {
                    continue;
                };
                if resolved.directory_record {
                    continue;
                }
                additions.entries.push(EncodeEntry {
                    name: resolved.name,
                    directory: entry.directory,
                    size: entry.size,
                    modified_unix: entry.modified_unix,
                });
                additions.indices.push(index);
            }
            if additions.entries.is_empty() {
                control.cancel.check().map_err(|_| "cancelled")?;
                return Ok(LayerResult::Finished);
            }
        } else if let Operation::Sync(sync) = &job.operation {
            sync.plan(&mut planner, &mut additions)?;
        } else if let Operation::Edit(edit) = &job.operation {
            edit.plan(&mut planner, &mut additions)?;
        } else if let Operation::Move(moves) = &job.operation {
            moving::plan(job, moves, &mut planner, &mut additions)?;
        } else if let Operation::Replace { index, content } = &job.operation {
            let row = &job.rows[*index];
            planner.keep[*index] = false;
            additions.content = Some(content);
            additions.entries.push(EncodeEntry {
                name: std::str::from_utf8(row.name_bytes())
                    .map_err(|_| "unsafe_name")?
                    .into(),
                directory: false,
                size: content.len() as u64,
                modified_unix: std::time::SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_or(0, |value| value.as_secs() as i64),
            });
        } else if let Some(tree) = &tree {
            for (index, entry) in tree.entries().iter().enumerate() {
                control.cancel.check().map_err(|_| "cancelled")?;
                let name = format!("{}{}", job.prefix, entry.name);
                archive_components(name.as_bytes(), false).ok_or("unsafe_name")?;
                if job.volume_output.is_some() && planner.policy == ConflictPolicy::Overwrite {
                    // Replacing a regular member is explicit. Never grant permission to replace directories.
                    if let Some(&(false, Some(original))) = planner.names.get(&name)
                        && !entry.directory
                        && planner.keep[original]
                    {
                        planner.keep[original] = false;
                        planner.names.remove(&name);
                    }
                }
                if planner.names.contains_key(&name) {
                    return Err("name_collision");
                }
                insert_name(
                    &mut planner.names,
                    &mut planner.namespace_bytes,
                    &name,
                    entry.directory,
                    None,
                )?;
                additions.entries.push(EncodeEntry {
                    name,
                    directory: entry.directory,
                    size: entry.size,
                    modified_unix: entry
                        .modified
                        .duration_since(UNIX_EPOCH)
                        .map_or(0, |d| d.as_secs() as i64),
                });
                additions.indices.push(index);
            }
        }
        let Planner { keep, renames, .. } = planner;
        // Re-emit decoded legacy/Unicode-extra names as explicit UTF-8 only after
        // logical move planning. Its None markers still mean a retained source.
        let rewrite_names: Vec<_> = job
            .rows
            .iter()
            .zip(&renames)
            .map(|(row, rename)| rename.clone().or_else(|| row.decoded_name.clone()))
            .collect();
        let mut expected: Vec<(Vec<u8>, bool, u64)> = job
            .rows
            .iter()
            .zip(&keep)
            .filter(|(_, k)| **k)
            .map(|(r, _)| {
                (
                    renames[r.id.get() as usize - 1]
                        .as_ref()
                        .map_or_else(|| r.name_bytes().to_vec(), |n| n.as_bytes().to_vec()),
                    r.directory,
                    r.size,
                )
            })
            .collect();
        expected.extend(additions.entries.iter().map(|e| {
            (
                format!("{}{}", e.name, if e.directory { "/" } else { "" }).into_bytes(),
                e.directory,
                e.size,
            )
        }));
        if expected.is_empty() && crate::formats::ambiguous_empty_tar(job.format, &job.source) {
            return Err("empty_tar_suffix");
        }
        if expected.len() > 100_000
            || expected.iter().map(|e| e.0.len()).sum::<usize>() > 16 * 1024 * 1024
        {
            return Err("resource_limit");
        }
        let mut final_names = BTreeMap::new();
        let mut final_budget = 0usize;
        for (index, (name, directory, _)) in expected.iter().enumerate() {
            let name = std::str::from_utf8(name)
                .map_err(|_| "unsafe_name")?
                .trim_end_matches('/');
            insert_name(
                &mut final_names,
                &mut final_budget,
                name,
                *directory,
                Some(index),
            )?;
        }
        let mut total = 0u64;
        for (_, _, size) in &expected {
            if *size > 8 * 1024 * 1024 * 1024 {
                return Err("resource_limit");
            }
            total = total.checked_add(*size).ok_or("resource_limit")?;
        }
        if total > 20 * 1024 * 1024 * 1024 {
            return Err("resource_limit");
        }
        s.files = expected.iter().filter(|e| !e.1).count() as u64;
        s.declared_bytes = total;
        s.total_known = true;
        s.status = Status::Running;
        emit(s, start, publish);
        let mut stage = w.stage().map_err(output)?;
        let written = std::cell::Cell::new(0);
        let extent = std::cell::Cell::new(0);
        let output_error = std::cell::Cell::new(None);
        let mut space = crate::space_guard::SpaceGuard::default();
        let context = std::cell::RefCell::new((&mut *s, &mut *publish));
        let mut out = creation::Output {
            check_space: &mut |n| {
                let (stats, publish) = &mut *context.borrow_mut();
                space.before(
                    n,
                    || match &destination {
                        Some(root) => root.available_bytes(),
                        None => authority.as_ref().and_then(ArchiveUpdate::available_bytes),
                    },
                    control,
                    stats,
                    *publish,
                )
            },
            stage: &mut stage,
            bytes: &written,
            extent: &extent,
            error: &output_error,
            cancel: &control.cancel,
        };
        // A readable image alone never grants edit authority. Revalidate on
        // the pinned source just before writing, independent of the UI state.
        let iso = if job.format == xdzip_codec_api::Format::Iso {
            Some(
                xdzip_codec_optical::IsoLayout::inspect(
                    &mut job.source,
                    &job.rows,
                    &control.cancel,
                )
                .map_err(|_| {
                    if stopped() {
                        "cancelled"
                    } else {
                        "source_changed"
                    }
                })?
                .ok_or("unsupported_feature")?,
            )
        } else {
            None
        };
        let writer: &dyn RewriteCodec = match &iso {
            Some(layout) => layout,
            None => codec(job.format),
        };
        let (password, encrypt_headers) = match &job.operation {
            Operation::Protection(next, headers) => {
                (next.as_ref().map(creation::Password::expose), *headers)
            }
            _ => (
                protection
                    .as_ref()
                    .and_then(|p| p.password.as_ref())
                    .map(|p| p.expose()),
                protection.as_ref().is_some_and(|p| p.encrypt_headers),
            ),
        };
        let settings = EncodeSettings {
            solid: false,
            encrypt_headers,
            method: match job.format {
                xdzip_codec_api::Format::SevenZip => "lzma2",
                xdzip_codec_api::Format::Lha => "lh5",
                xdzip_codec_api::Format::Iso => "iso9660",
                _ => "deflate",
            },
            level: if iso.is_some() { 0 } else { 6 },
            password,
        };
        let mut progress = |p: EncodeProgress<'_>| {
            let (s, publish) = &mut *context.borrow_mut();
            s.current = p.name.into();
            s.decoded_bytes = p.input_bytes;
            emit(s, start, *publish);
        };
        if let Some(data) = capture {
            let mut offset = 0;
            let mut offsets = Vec::with_capacity(expected.len());
            let mut entries = Vec::with_capacity(expected.len());
            for row in job.rows.iter() {
                offsets.push(offset);
                offset += row.size;
                entries.push(EncodeEntry {
                    name: std::str::from_utf8(row.name_bytes())
                        .map_err(|_| "unsafe_name")?
                        .trim_end_matches('/')
                        .into(),
                    directory: row.directory,
                    size: row.size,
                    modified_unix: extraction::conversion::modified(row.modified_dos),
                });
            }
            let prepared = extraction::conversion::Prepared::from_stage(
                job.source.fork().map_err(|_| "source_changed")?,
                data,
                offsets,
            );
            let input = Additions {
                tree: None,
                copied: Some(&prepared),
                content: None,
                indices: (0..entries.len()).collect(),
                entries,
            };
            codec(job.format).encode(&input, &mut out, settings, &control.cancel, &mut progress)
        } else {
            let mut joined;
            let original: &mut dyn xdzip_codec_api::ReadSource = if job.volume_output.is_some() {
                joined = volumes::Joined(&mut job.source);
                &mut joined
            } else {
                &mut job.source
            };
            writer.rewrite(
                original,
                RewriteInput {
                    keep: &keep,
                    renames: &rewrite_names,
                    additions: &additions,
                    settings,
                },
                &mut out,
                &control.cancel,
                &mut progress,
            )
        }
        .map_err(|e| {
            if stopped() {
                "cancelled"
            } else if let Some(failure) = output_error.get() {
                output(failure)
            } else {
                match e {
                    EncodeError::Source => "source_changed",
                    EncodeError::Output => output_error.get().map(output).unwrap_or("output_io"),
                    EncodeError::Name => "entry_name_unrepresentable",
                    EncodeError::Unsupported => "unsupported_feature",
                    EncodeError::Limit => "resource_limit",
                    _ => "integrity_error",
                }
            }
        })?;
        s.written_bytes = written.get();
        s.status = Status::Verifying;
        emit(s, start, publish);
        let mut reader = stage.verification_reader().map_err(output)?;
        let replacement_identity = if matches!(job.operation, Operation::Replace { .. }) {
            xdzip_io::FileIdentity::read(&reader)
                .map_err(|_| "output_io")?
                .encode()
        } else {
            String::new()
        };
        if protection.is_some()
            && protection::headers(job.format, &mut reader, control)? != encrypt_headers
        {
            return Err("integrity_error");
        }
        let (rows, mut decoder) = codec(job.format)
            .open_staged_payload(
                &mut reader,
                &control.cancel,
                crate::formats::limits(job.format),
                password,
                expected.len(),
            )
            .map_err(|_| "integrity_error")?;
        if protection.is_some()
            && (if password.is_some() {
                !protected_rewrite(job.format, &rows)
            } else {
                rows.iter().any(|row| row.encrypted)
            })
        {
            return Err("integrity_error");
        }
        let verify_work = std::cell::Cell::new(0u64);
        let retained = keep
            .iter()
            .enumerate()
            .filter_map(|(index, kept)| kept.then_some(index))
            .collect::<Vec<_>>();
        let mut native_expected: BTreeMap<Vec<u8>, _> =
            if job.format == xdzip_codec_api::Format::SevenZip || iso.is_some() {
                expected
                    .iter()
                    .enumerate()
                    .map(|(i, record)| (record.0.clone(), (i, record)))
                    .collect()
            } else {
                Default::default()
            };
        // Native codecs may change record order. Compare by the resolved name,
        // including any suffix selected in the collision prompt.
        let mut incoming = BTreeMap::new();
        if copied.is_some() || protection.is_some() || iso.is_some() {
            for (index, entry) in additions.entries.iter().enumerate() {
                if !entry.directory {
                    incoming.insert(entry.name.as_bytes(), index);
                }
            }
        }
        let mut replacement_entry = 0;
        for (order, (row, ordered_record)) in rows.iter().zip(&expected).enumerate() {
            let (ordinal, (name, directory, size)) =
                if job.format == xdzip_codec_api::Format::SevenZip || iso.is_some() {
                    native_expected
                        .remove(row.name_bytes())
                        .ok_or("integrity_error")?
                } else {
                    (order, ordered_record)
                };
            control.cancel.check().map_err(|_| "cancelled")?;
            if row.name_bytes() != name || row.directory != *directory || row.size != *size {
                return Err("integrity_error");
            }
            if !directory {
                let digest = protection
                    .as_ref()
                    .and_then(|p| retained.get(ordinal).map(|index| p.digests[*index]));
                let mut sink = Verify {
                    capture: None,
                    digest: digest.map(|_| Box::new(blake3::Hasher::new())),
                    original: if let (Some(layout), Some(&index)) = (&iso, retained.get(ordinal)) {
                        Some(
                            layout
                                .original(&mut job.source, index)
                                .map_err(|_| "source_changed")?,
                        )
                    } else {
                        incoming
                            .remove(name.as_slice())
                            .map(|index| additions.open(index))
                            .transpose()
                            .map_err(|_| "source_io")?
                    },
                    work: &verify_work,
                    bytes: 0,
                    limit: *size,
                    content: additions.content.filter(|_| {
                        additions
                            .entries
                            .first()
                            .is_some_and(|entry| entry.name.as_bytes() == name)
                    }),
                };
                decoder
                    .decode_with_password(row, &mut sink, &control.cancel, password)
                    .map_err(|_| "integrity_error")?;
                if sink.bytes != *size || sink.digest.as_ref().map(|h| h.finalize()) != digest {
                    return Err("integrity_error");
                }
                if sink.content.is_some() {
                    replacement_entry = row.id.get();
                }
                s.verified_files += 1;
                s.verified_bytes += sink.bytes;
            }
        }
        if !native_expected.is_empty() || !incoming.is_empty() {
            return Err("integrity_error");
        }
        drop(decoder);
        if iso.is_some()
            && xdzip_codec_optical::IsoLayout::inspect(&mut reader, &rows, &control.cancel)
                .map_err(|_| {
                    if stopped() {
                        "cancelled"
                    } else {
                        "integrity_error"
                    }
                })?
                .is_none()
        {
            return Err("integrity_error");
        }
        drop(reader);
        if let Some(tree) = &tree {
            tree.validate(&stopped).map_err(addition_input_error)?;
        }
        if let Some((input, _)) = &copied {
            input.source.validate().map_err(|_| "copy_source_changed")?;
        }
        job.source.validate().map_err(|_| "source_changed")?;
        #[cfg(windows)]
        if let Some(zone) = job.source.origin_zone().map_err(|error| match error {
            xdzip_codec_api::ScanError::SourceChanged => "source_changed",
            _ => "source_io",
        })? {
            stage.preserve_origin(zone).map_err(output)?;
        }
        if let Some(parent) = &mut job.parent {
            // The private child is never committed. Only verified bytes enter the next rewrite.
            let Operation::Replace { content, .. } = &mut parent.operation else {
                return Err("invalid_options");
            };
            let mut reader = stage.verification_reader().map_err(output)?;
            let size = reader.metadata().map_err(|_| "output_io")?.len();
            if size > NESTED_LIMIT as u64 {
                return Err("resource_limit");
            }
            content.resize(size as usize, 0);
            for chunk in content.chunks_mut(65536) {
                control.cancel.check().map_err(|_| "cancelled")?;
                reader.read_exact(chunk).map_err(|_| "output_io")?;
            }
            return Ok(LayerResult::Rebuilt);
        }
        if let Operation::Sync(sync) = &job.operation {
            sync.validate(&control.cancel)?;
        }
        if let Some(out) = &job.volume_output {
            out.publish_edit(
                &job.source,
                destination.as_deref().ok_or("invalid_options")?,
                w,
                &mut stage,
                s,
                start,
                control,
                publish,
            )?;
            return Ok(LayerResult::Finished);
        }
        let authority = authority.ok_or("unsupported_feature")?;
        let history = history::prepare(job, &mut stage, control, s.kind)?;
        job.source.validate().map_err(|_| "source_changed")?;
        control.begin_commit()?;
        s.status = Status::Committing;
        emit(s, start, publish);
        let receipt = authority.commit(w, stage).map_err(output)?;
        if let Some(history) = history {
            history.publish();
        }
        s.replacement_entry = replacement_entry;
        s.replacement_identity = replacement_identity;
        control.mark_terminal();
        s.cleanup_warning |= receipt.cleanup_warning;
        s.committed_files = s.files;
        s.committed_bytes = total;
        s.output_parts = 1;
        Ok(LayerResult::Finished)
    })();
    s.prompt = None;
    s.password_prompt = None;
    if job.parent.is_none() {
        s.status = Status::Cleaning;
        emit(s, start, publish);
    }
    if let Some(w) = workspace {
        s.cleanup_warning |= w.cleanup().is_err();
    }
    result
}

#[cfg(test)]
mod tests;
