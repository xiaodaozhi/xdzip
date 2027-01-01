//! Product command/event service. GUI admission is bounded; all archive work is worker-owned.
use crate::Archive;
mod tasks;
pub use crate::updating::comment::{MAX_ARCHIVE_COMMENT_BYTES, valid_archive_comment};
use std::collections::{BTreeMap, VecDeque};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, TryLockError, Weak};
use std::thread::{self, JoinHandle};
use xdzip_codec_api::Cancellation;
use xdzip_domain::identity::{EntryId, QueryGeneration, QueryId, SnapshotRevision};
use xdzip_domain::query::QueryKey;
pub use xdzip_io::FileIdentity as TargetIdentity;

/// Maximum accepted normal requests not yet delivered to the receiver as finished.
pub const MAX_OUTSTANDING: usize = 128;
/// Maximum owned event payload bytes, including one complete bounded image.
pub const MAX_EVENT_BYTES: usize = 32 * 1024 * 1024;
/// Command admission retains its original independent memory budget.
const MAX_COMMAND_BYTES: usize = 8 * 1024 * 1024;

/// Owned bounded commands. Source paths are user-selected inputs, never output authority.
pub enum Command {
    /// Bounded search or inventory over a frozen session and optional additional sources.
    Discover(crate::discovery::Request),
    /// Compute or verify checksums on the cancellable reader lane.
    Hash(crate::hashing::Request),
    /// Scan a single archive independently of any open archive.
    Recover {
        /// Absolute selected input.
        path: String,
        /// Empty for scan only, otherwise the existing parent for a new folder.
        directory: String,
        /// Optional content fingerprint from a previous scan.
        expected: String,
    },
    /// Inspect or apply a session-bound archive maintenance operation.
    Maintain {
        /// Current reader identity.
        session: u64,
        /// History, undo, redo, clear, duplicates, sync, or mirror.
        mode: u8,
        /// User-selected local comparison directory.
        path: String,
        /// Fingerprint of the confirmed plan, empty for preview.
        proof: String,
        /// Explicit verified duplicate member IDs to remove.
        selected: Vec<String>,
    },
    /// Compare two independent pane locations. Directory IDs are resolved by
    /// the owning snapshot. Local roots never contain archive member names.
    CompareLocations {
        /// Session keeping this operation alive.
        session: u64,
        /// Right archive if the baseline is not local.
        source: Option<CopySource>,
        /// Local roots or archive directory IDs, baseline first.
        roots: [String; 2],
        /// Both locations are on disk.
        local: bool,
        /// Compare file contents.
        exact: bool,
    },
    /// Copy a local selection without replacing existing files.
    CopyLocal {
        /// Explicit absolute inputs.
        paths: Vec<String>,
        /// User-selected output directory.
        target: String,
    },
    /// Compare the open archive with a second, independently opened source.
    Compare {
        /// Current immutable snapshot.
        session: u64,
        /// User-selected archive or directory.
        path: String,
        /// Verify paired payloads before declaring equality.
        exact: bool,
        /// Include bounded text changes for verified differences.
        text: bool,
        /// CLI comparison with the local directory as the newer side.
        reverse: bool,
    },
    /// Inspect bounded member prefixes on explicit request.
    Inspect {
        /// Immutable archive session.
        session: u64,
        /// Physical ID or zero for an archive report.
        entry: u64,
    },
    /// Accept the exact extension suggestion for this immutable session.
    CorrectName {
        /// Immutable archive session.
        session: u64,
    },
    /// Aggregate physical metadata without opening member content.
    Analyze {
        /// Snapshot to inspect.
        session: u64,
    },
    /// Read the archive-wide comment for the current snapshot.
    ArchiveComment {
        /// Immutable source session.
        session: u64,
    },
    /// Replace the ZIP tail comment through the archive task lane.
    SaveArchiveComment {
        /// Immutable source session.
        session: u64,
        /// Complete replacement text, including empty text to remove the comment.
        text: String,
    },
    /// Replace one regular entry from a frozen private text draft.
    ReplaceEntryText {
        /// Immutable archive session that supplied the text.
        session: u64,
        /// Physical entry in that session.
        entry: u64,
        /// Host-created local draft, opened without following links.
        draft: String,
        /// Digest of a confirmed external copy. None for a built-in text draft.
        external_digest: Option<String>,
        /// Verified replacement identity when the editor has already committed once.
        expected_source: Option<TargetIdentity>,
    },
    /// Publish a viewer's verified input or draft under the exact chosen filename.
    ExportEntryContent {
        /// Immutable source session used to protect its volumes.
        session: u64,
        /// Verified local copy or private draft.
        source: String,
        /// The verified extracted copy whose Windows trust zone applies to the export.
        original: String,
        /// Volume paths and identities from the frozen copy's source.
        protected_paths: Vec<String>,
        /// Previously verified identities protect renamed or hard-linked volumes.
        protected_ids: Vec<TargetIdentity>,
        /// Exact host-selected destination.
        target: String,
        /// Host confirmation for an existing destination.
        overwrite: bool,
    },
    /// Freeze a bounded logical query selection before presenting an output decision.
    FreezeSelection {
        /// Current immutable source session.
        session: u64,
        /// Complete query identities and inclusive logical ranges.
        selectors: Vec<String>,
        /// Do not turn a matching directory into an implicit recursive selection.
        files_only: bool,
    },
    /// Decode a user-requested bounded content preview without writing files.
    Preview {
        /// Current source session.
        session: u64,
        /// Physical record identity.
        entry: u64,
        /// Optional one-operation content secret.
        password: Option<crate::extraction::Password>,
        /// Use a separate, bounded budget after a user explicitly continues.
        mode: crate::preview::Mode,
        /// The desktop editor considers the name a text candidate. Verify the content before display.
        text_fallback: bool,
    },
    /// Enumerate physical metadata independently of GUI directory listings.
    Catalog {
        /// Immutable archive session.
        session: u64,
        /// Physical offset.
        offset: u64,
    },
    /// Resolve exact paths and IDs inside the current immutable source.
    SelectMembers {
        /// Immutable archive session.
        session: u64,
        /// Effective archive-relative paths.
        members: Vec<String>,
        /// Physical IDs used to disambiguate duplicates.
        entry_ids: Vec<u64>,
        /// Existing archive directory for an add operation, empty for root.
        directory: String,
    },
    /// Copy a frozen selection from another live reader into this archive.
    CopyEntries {
        /// Immutable destination session.
        session: u64,
        /// Read-only source capability, never a pathname from the clipboard.
        source: CopySource,
        /// Relative directory identities and the collision policy.
        options: crate::updating::MoveOptions,
    },
    /// Move frozen selected entries to an archive directory.
    Move {
        /// Immutable source session.
        session: u64,
        /// Archive-only identities, revalidated by the worker.
        options: crate::updating::MoveOptions,
    },
    /// Rebuild one non-nested ZIP or 7z with explicit protection settings.
    ChangePassword {
        /// Frozen source session.
        session: u64,
        /// None explicitly removes encryption.
        password: Option<crate::creation::Password>,
        /// Encrypt the 7z index.
        headers: bool,
        /// Acknowledge clear content or exposed 7z names.
        confirmed: bool,
    },
    /// Rename or remove entries in one archive directory.
    EditEntries {
        /// Immutable source session.
        session: u64,
        /// Bounded archive-only intent, revalidated by the worker.
        options: crate::updating::EntryEditOptions,
    },
    /// Fulfil a native file promise from a verified private export copy.
    PublishExport {
        /// Absolute application-owned payload root item.
        source: String,
        /// Absolute file promise URL received from the native destination.
        target: String,
    },
    /// Replace a bound ordinary single-file archive after full verification.
    Update {
        /// Immutable source session.
        session: u64,
        /// Explicit bounded intent, revalidated by the worker.
        options: crate::updating::Options,
    },
    /// Freeze relative file-manager drag descriptors without writing outputs.
    ExportManifest {
        /// Immutable source session.
        session: u64,
        /// Explicit bounded intent, revalidated by the worker.
        options: crate::extraction::Options,
    },
    /// Prepare verified private copies for an external copy operation.
    Export {
        /// Immutable source session.
        session: u64,
        /// Explicit bounded intent, revalidated by the worker.
        options: crate::extraction::Options,
    },
    /// Extract one regular physical entry into a host-selected private cache.
    OpenEntry {
        /// Immutable archive session identity.
        session: u64,
        /// Physical record identity, never a display row.
        entry: u64,
        /// Absolute application-private cache root selected by the host.
        cache: String,
        /// On first image open, request sibling pages or a recursive comic sequence.
        image_sequence: Option<bool>,
        /// Verified replacement identity for a reopened edited entry.
        expected_source: Option<TargetIdentity>,
    },
    /// Inspect one verified private copy while retaining its parent.
    OpenNested {
        /// Current parent session.
        session: u64,
        /// Physical entry in the named parent. Zero keeps an unbound copy read-only.
        entry: u64,
        /// Host-created private temporary file.
        path: String,
        /// Header secret supplied only after an explicit prompt.
        password: Option<crate::extraction::Password>,
    },
    /// Restore the requested ancestor and its directory.
    ReturnNested {
        /// Source level, distinct from the destination even when names repeat.
        from: u64,
        /// Destination ancestor.
        session: u64,
        /// Destination navigation identity.
        directory: String,
        /// Restored sort order.
        sort: u8,
        /// New query generation for this ancestor.
        generation: u64,
    },
    /// Replace the single development-stage session and return its first page.
    Open(String),
    /// Inventory related volumes without opening an archive session.
    DiagnoseVolumes(String),
    /// Like Open, but report damaged_zip for a failed ZIP index eligible for a recovery offer.
    OpenWithRecoveryHint(String),
    /// User-selected absolute parent. Image locators never populate this field.
    OpenWithParent {
        /// Child disk selected by the user.
        path: String,
        /// Explicitly authorized parent. Identity checks still apply.
        parent: String,
    },
    /// Open a private, single-volume update package using the publisher-bound digest.
    OpenVerifiedArchive {
        /// Absolute pathname in the installer cache.
        path: String,
        /// Expected package length from the authenticated manifest.
        size: u64,
        /// Expected lowercase hexadecimal SHA-256.
        sha256: String,
    },
    /// Reopen encrypted metadata with a zeroizing, session-scoped secret.
    OpenWithPassword {
        /// Original user-selected source, with the same admission as Open.
        path: String,
        /// Header secret retained only by the private session and its admitted tasks.
        password: crate::extraction::Password,
        /// Optional filename encoding retained when reopening encrypted metadata.
        encoding: Option<String>,
    },
    /// Open a ZIP, TAR or PEA session with a charset for unlabelled names.
    OpenWithFilenameEncoding {
        /// Original user-selected source.
        path: String,
        /// Canonical or aliased charset label.
        encoding: String,
    },
    /// Query an immutable session; session mismatch fails before reading metadata.
    Browse {
        /// Logical ranges or IDs to preserve when leaving the current query.
        remember: Vec<String>,
        /// Session identity checked before acting.
        session: u64,
        /// Physical directory EntryId or virtual d-prefixed node ID; empty means all records.
        directory: String,
        /// Physical entry to locate after sorting, or zero.
        focus_entry: u64,
        /// Bounded name or metadata search.
        text: String,
        /// Offset within the immutable result.
        offset: u64,
        /// Query ID of an immutable continuation; zero starts a new query.
        query: u64,
        /// UI intent generation; zero asks the internal client to allocate one.
        generation: u64,
        /// Immutable scan version for a continuation.
        revision: u64,
        /// Full-result sort code: 0 physical; pairs 1..12 select name/size/packed/method/type/date.
        sort: u8,
    },
    /// Inspect selected physical records without writing.
    Preflight {
        /// Session identity checked before acting.
        session: u64,
        /// Bounded physical record selection.
        selected: Vec<EntryId>,
    },
    /// Preview or execute the same bounded extraction request.
    Output {
        /// Current reader identity.
        session: u64,
        /// Scope, destination and conflict decisions.
        options: crate::extraction::Options,
        /// Additional output rules.
        rules: crate::extraction::OutputRules,
        /// Checked directory when the host already bound one.
        target_identity: Option<TargetIdentity>,
        /// Return only a read-only report.
        preview: bool,
    },
    /// Release the session only if its identity still matches.
    CloseSession(u64),
    /// Freeze a source-bound plan and queue a real heavy task.
    Extract {
        /// Immutable source session.
        session: u64,
        /// Explicit selected output intent.
        options: crate::extraction::Options,
        /// Previously checked output object, when supplied by the selecting host.
        target_identity: Option<TargetIdentity>,
    },
    /// Continue the unfinished records of a previous extraction in this runtime.
    RetryExtraction {
        /// Current immutable archive session, checked against the saved source.
        session: u64,
        /// Previous terminal task.
        task: u64,
        /// Empty reuses the original destination.
        target: String,
        /// Checked identity when choosing a new directory.
        target_identity: Option<TargetIdentity>,
    },
    /// Queue a whole-archive read-only integrity check of the frozen source.
    Check {
        /// Immutable source session.
        session: u64,
    },
    /// Validate a selected target and private staging primitives on the metadata worker.
    CheckTarget {
        /// Current input session, used to protect the source archive.
        session: u64,
        /// Explicit selected existing directory.
        path: String,
        /// Previously confirmed object through a shell handoff, when applicable.
        target_identity: Option<TargetIdentity>,
    },
    /// Modify a numbered archive into a different, non-overwriting output group.
    EditVolumes {
        /// Original reader session.
        session: u64,
        /// Explicit destination. The source determines the split limit.
        output: crate::creation::VolumeOutput,
        /// Changes applied to the copy.
        edit: crate::updating::VolumeEdit,
    },
    /// Join or re-split a complete verified archive without re-encoding.
    Volumes {
        /// Immutable source session.
        session: u64,
        /// Explicit no-replace destination.
        output: crate::creation::VolumeOutput,
    },
    /// Create a new archive from an immutable selection in the current session.
    Convert {
        /// Session owning the entry identifiers.
        session: u64,
        /// Extraction selection and limits. No entries are published to this directory.
        selection: crate::extraction::Options,
        /// Output settings only. Disk inputs and exclusions must be empty.
        output: crate::creation::Options,
        /// Identity of the selected parent if the host already confirmed it.
        target_identity: Option<TargetIdentity>,
    },
    /// Queue a whole-archive creation independent of an open archive session.
    Create(crate::creation::Options, Option<TargetIdentity>),
    /// Read nonrecursive selection sizes for display, never creation authority.
    InspectInputs(Vec<String>),
    /// Check every effective addition root against the selected archive directory.
    InspectAddition {
        /// Session owning the target directory.
        session: u64,
        /// Local inputs and the frozen destination.
        options: crate::updating::Options,
    },
    /// Return the current session identity without filesystem work.
    Snapshot,
}
pub(crate) fn scan_error(error: xdzip_codec_api::ScanError) -> &'static str {
    match error {
        xdzip_codec_api::ScanError::Io => "source_io",
        xdzip_codec_api::ScanError::Invalid => "invalid_archive",
        xdzip_codec_api::ScanError::Unsupported => "unsupported_feature",
        xdzip_codec_api::ScanError::Limit => "resource_limit",
        xdzip_codec_api::ScanError::Cancelled => "cancelled",
        xdzip_codec_api::ScanError::SourceChanged => "source_changed",
        xdzip_codec_api::ScanError::MissingVolume => "missing_volume",
        xdzip_codec_api::ScanError::PasswordRequired => "password_required",
        xdzip_codec_api::ScanError::WrongPassword => "wrong_password",
        xdzip_codec_api::ScanError::PasswordOrIntegrity => "password_or_integrity",
    }
}

impl Command {
    fn navigation_session(&self) -> Option<u64> {
        match self {
            Self::Discover(req) => Some(req.session),
            Self::Hash(req) => req.session,
            Self::Maintain { session, .. }
            | Self::CompareLocations { session, .. }
            | Self::Compare { session, .. }
            | Self::Inspect { session, .. }
            | Self::CorrectName { session }
            | Self::Analyze { session }
            | Self::ArchiveComment { session, .. }
            | Self::SaveArchiveComment { session, .. }
            | Self::ReplaceEntryText { session, .. }
            | Self::FreezeSelection { session, .. }
            | Self::Preview { session, .. }
            | Self::Catalog { session, .. }
            | Self::SelectMembers { session, .. }
            | Self::CopyEntries { session, .. }
            | Self::Move { session, .. }
            | Self::ChangePassword { session, .. }
            | Self::EditEntries { session, .. }
            | Self::InspectAddition { session, .. }
            | Self::Update { session, .. }
            | Self::ExportManifest { session, .. }
            | Self::Export { session, .. }
            | Self::OpenEntry { session, .. }
            | Self::OpenNested { session, .. }
            | Self::ReturnNested { from: session, .. }
            | Self::Browse { session, .. }
            | Self::Preflight { session, .. }
            | Self::EditVolumes { session, .. }
            | Self::Volumes { session, .. }
            | Self::Convert { session, .. }
            | Self::RetryExtraction { session, .. }
            | Self::Output { session, .. }
            | Self::Extract { session, .. }
            | Self::Check { session, .. }
            | Self::CheckTarget { session, .. }
            | Self::CloseSession(session) => Some(*session),
            _ => None,
        }
    }
    fn bytes(&self) -> usize {
        match self {
            Self::Discover(req) => req.bytes(),
            Self::Hash(req) => req.bytes(),
            Self::Recover {
                path,
                directory,
                expected,
            } => path.capacity() + directory.capacity() + expected.capacity(),
            Self::SaveArchiveComment { text, .. } => text.capacity(),
            Self::ReplaceEntryText { draft, .. } => draft.capacity(),
            Self::ExportEntryContent {
                source,
                original,
                protected_paths,
                protected_ids,
                target,
                ..
            } => {
                source.capacity()
                    + original.capacity()
                    + target.capacity()
                    + protected_paths
                        .iter()
                        .map(|path| path.capacity() + std::mem::size_of::<String>())
                        .sum::<usize>()
                    + protected_ids.capacity() * std::mem::size_of::<TargetIdentity>()
            }
            Self::FreezeSelection { selectors, .. } => {
                selectors.iter().map(|s| s.capacity() + 24).sum()
            }
            Self::Preview { password, .. } => password.as_ref().map_or(0, |value| value.bytes()),
            Self::SelectMembers {
                members,
                entry_ids,
                directory,
                ..
            } => {
                members.iter().map(String::len).sum::<usize>()
                    + entry_ids.len() * 8
                    + directory.len()
            }
            Self::PublishExport { source, target } => source.capacity() + target.capacity(),
            Self::InspectAddition { options, .. } | Self::Update { options, .. } => options.bytes(),
            Self::Move { options, .. } | Self::CopyEntries { options, .. } => options.bytes(),
            Self::Maintain {
                path,
                proof,
                selected,
                ..
            } => {
                path.capacity()
                    + proof.capacity()
                    + selected.iter().map(|s| s.capacity() + 24).sum::<usize>()
            }
            Self::ChangePassword { password, .. } => {
                password.as_ref().map_or(0, |p| p.expose().len())
            }
            Self::EditEntries { options, .. } => options.bytes(),
            Self::Export { options, .. } | Self::ExportManifest { options, .. } => options.bytes(),
            Self::OpenNested { path, password, .. } => {
                path.len() + password.as_ref().map_or(0, |secret| secret.bytes())
            }
            Self::ReturnNested { directory, .. } => directory.len(),
            Self::OpenEntry { cache, .. } => cache.capacity(),
            Self::CompareLocations { roots, .. } => roots.iter().map(String::capacity).sum(),
            Self::CopyLocal { paths, target } => {
                target.capacity() + paths.iter().map(|s| s.capacity() + 24).sum::<usize>()
            }
            Self::Compare { path, .. }
            | Self::DiagnoseVolumes(path)
            | Self::Open(path)
            | Self::OpenWithRecoveryHint(path)
            | Self::CheckTarget { path, .. } => path.len(),
            Self::OpenWithPassword {
                path,
                password,
                encoding,
            } => path.len() + password.bytes() + encoding.as_ref().map_or(0, String::len),
            Self::OpenWithParent { path, parent } => path.len() + parent.len(),
            Self::OpenWithFilenameEncoding { path, encoding } => path.len() + encoding.len(),
            Self::OpenVerifiedArchive { path, sha256, .. } => path.len() + sha256.len(),
            Self::Browse {
                directory,
                text,
                remember,
                ..
            } => {
                directory.len()
                    + text.len()
                    + remember.iter().map(|s| s.capacity() + 24).sum::<usize>()
            }
            Self::Preflight { selected, .. } => selected.len() * 8,
            Self::RetryExtraction { target, .. } => target.capacity(),
            Self::Output { options, rules, .. } => options.bytes() + rules.bytes(),
            Self::Extract { options, .. } => options.bytes(),
            Self::Convert {
                selection, output, ..
            } => selection.bytes() + output.bytes(),
            Self::EditVolumes { output, edit, .. } => output.bytes() + edit.bytes(),
            Self::Volumes { output, .. } => output.bytes(),
            Self::Create(options, _) => options.bytes(),
            Self::InspectInputs(paths) => paths
                .iter()
                .map(|p| p.len() + std::mem::size_of::<String>())
                .sum(),
            _ => 0,
        }
    }
    fn bounded(&self) -> bool {
        match self {
            Self::Discover(req) => req.bounded(),
            Self::Hash(req) => req.bounded(),
            Self::Recover {
                path,
                directory,
                expected,
            } => {
                !path.is_empty()
                    && path.len() <= 32768
                    && directory.len() <= 32768
                    && expected.len() <= 64
            }
            Self::SaveArchiveComment { text, .. } => text.len() <= MAX_ARCHIVE_COMMENT_BYTES,
            Self::ReplaceEntryText { entry, draft, .. } => {
                *entry > 0
                    && draft.len() <= 4096
                    && !draft.contains('\0')
                    && Path::new(draft).is_absolute()
            }
            Self::FreezeSelection { selectors, .. } => {
                !selectors.is_empty()
                    && selectors.len() <= 100_000
                    && selectors.iter().all(|s| s.len() <= 96)
                    && selectors.iter().map(String::len).sum::<usize>() <= 4 * 1024 * 1024
            }
            Self::Preview { entry, .. } => *entry > 0,
            Self::SelectMembers {
                members,
                entry_ids,
                directory,
                ..
            } => {
                members.len().saturating_add(entry_ids.len()) <= xdzip_codec_api::MAX_ENTRIES
                    && directory.len() <= 4096
                    && members
                        .iter()
                        .all(|path| path.len() <= 4096 && !path.contains('\0'))
            }
            Self::CompareLocations {
                roots,
                source,
                local,
                ..
            } => {
                roots.iter().all(|s| s.len() <= 4096 && !s.contains('\0'))
                    && (source.is_some() || Path::new(&roots[0]).is_absolute())
                    && (!*local || (source.is_none() && Path::new(&roots[1]).is_absolute()))
            }
            Self::CopyLocal { paths, target } => {
                !paths.is_empty()
                    && paths.len() <= 10000
                    && paths
                        .iter()
                        .chain([target])
                        .all(|s| s.len() <= 4096 && !s.contains('\0') && Path::new(s).is_absolute())
            }
            Self::PublishExport { source, target } => [source, target]
                .iter()
                .all(|p| !p.contains('\0') && p.len() <= 4096 && Path::new(p).is_absolute()),
            Self::ExportEntryContent {
                source,
                original,
                protected_paths,
                protected_ids,
                target,
                ..
            } => {
                !protected_paths.is_empty()
                    && protected_paths.len() == protected_ids.len()
                    && protected_paths
                        .iter()
                        .chain([source, original, target])
                        .all(|p| !p.contains('\0') && p.len() <= 4096 && Path::new(p).is_absolute())
            }
            Self::InspectAddition { options, .. } | Self::Update { options, .. } => {
                options.bounded()
            }
            Self::Move { options, .. } | Self::CopyEntries { options, .. } => options.bounded(),
            Self::Maintain {
                mode,
                path,
                proof,
                selected,
                ..
            } => {
                *mode <= 8
                    && path.len() <= 4096
                    && !path.contains('\0')
                    && proof.len() <= 64
                    && selected.len() <= 10000
                    && selected.iter().all(|s| s.len() <= 20)
            }
            Self::ChangePassword { session, .. } => *session != 0,
            Self::EditEntries { options, .. } => options.bounded(),
            Self::Export { options, .. } | Self::ExportManifest { options, .. } => {
                options.bounded()
            }
            Self::OpenNested { path, session, .. } => {
                *session != 0
                    && path.len() <= 4096
                    && !path.contains('\0')
                    && Path::new(path).is_absolute()
            }
            Self::ReturnNested {
                from,
                session,
                directory,
                sort,
                generation,
            } => {
                *from != 0
                    && *session != 0
                    && directory.len() <= 21
                    && *sort <= 12
                    && *generation != 0
            }
            Self::OpenEntry { cache, entry, .. } => {
                *entry > 0
                    && !cache.is_empty()
                    && cache.len() <= 4096
                    && !cache.contains('\0')
                    && Path::new(cache).is_absolute()
            }
            Self::DiagnoseVolumes(path)
            | Self::Open(path)
            | Self::OpenWithRecoveryHint(path)
            | Self::OpenWithPassword { path, .. }
            | Self::OpenWithFilenameEncoding { path, .. } => {
                !path.is_empty() && path.len() <= 4096 && !path.contains('\0')
            }
            Self::OpenWithParent { path, parent } => [path, parent]
                .iter()
                .all(|s| s.len() <= 4096 && !s.contains('\0') && Path::new(s).is_absolute()),
            Self::OpenVerifiedArchive { path, size, sha256 } => {
                path.len() <= 4096
                    && !path.contains('\0')
                    && Path::new(path).is_absolute()
                    && (1..=2 * 1024 * 1024 * 1024).contains(size)
                    && sha256.len() == 64
                    && sha256
                        .bytes()
                        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            }
            Self::CheckTarget { path, .. } => {
                !path.is_empty()
                    && path.len() <= 4096
                    && !path.contains('\0')
                    && Path::new(path).is_absolute()
            }
            Self::Browse {
                directory,
                text,
                sort,
                remember,
                ..
            } => {
                remember.len() <= 4096
                    && remember.iter().all(|v| v.len() <= 96)
                    && directory.len() <= 21
                    && text.len() <= 1024
                    && *sort <= 12
            }
            Self::Preflight { selected, .. } => {
                !selected.is_empty() && selected.len() <= xdzip_codec_api::MAX_ENTRIES
            }
            Self::RetryExtraction { task, target, .. } => {
                *task != 0
                    && target.len() <= 4096
                    && !target.contains('\0')
                    && (target.is_empty() || Path::new(target).is_absolute())
            }
            Self::Output { options, .. } | Self::Extract { options, .. } => options.bounded(),
            Self::Convert {
                selection, output, ..
            } => {
                selection.bounded()
                    && selection.all == selection.selected.is_empty()
                    && !selection.create_folder
                    && selection.shell_layout == 0
                    && selection.target == output.target
                    && output.inputs.is_empty()
                    && output.exclusions.is_empty()
                    && output.valid_output()
            }
            Self::EditVolumes { output, edit, .. } => output.bounded() && edit.bounded(),
            Self::Volumes { output, .. } => output.bounded(),
            Self::Create(options, _) => options.bounded(),
            Self::InspectInputs(paths) => {
                !paths.is_empty()
                    && paths.len() <= 256
                    && paths.iter().all(|p| {
                        !p.is_empty()
                            && p.len() <= 4096
                            && !p.contains('\0')
                            && Path::new(p).is_absolute()
                    })
            }
            _ => true,
        }
    }
}
/// A display row has no raw filename or output capability.
#[derive(Debug)]
pub struct Row {
    /// Physical identity, retained through view filtering.
    pub id: u64,
    /// Nonzero only for an implicit directory; id is then zero, never an EntryId.
    pub navigation_id: u64,
    /// Escaped display text.
    pub name: String,
    /// Declared original bytes.
    pub size: u64,
    /// False when an archive record has no known original size.
    pub size_known: bool,
    /// Declared compressed bytes.
    pub packed_size: u64,
    /// Effective compression method identifier, independent of decode support.
    pub method: u16,
    /// ZIP local DOS date/time without an inferred timezone.
    pub modified_dos: u32,
    /// Explicit directory marker.
    pub directory: bool,
    /// Encryption metadata flag.
    pub encrypted: bool,
    /// Metadata requiring review.
    pub warning: bool,
    /// Display-only optional metadata from the physical record.
    pub encryption_method: String,
    /// Declared CRC, formatted in hexadecimal.
    pub crc: String,
    /// Container-specific attributes.
    pub attributes: String,
    /// Safely decoded per-entry comment.
    pub comment: String,
}

fn display_comment(entry: &xdzip_codec_api::Entry) -> String {
    use xdzip_codec_api::names::{NameEncoding, decode_legacy};
    let raw = &entry.details.comment;
    let decoded = match (entry.details.comment_utf8, entry.name_encoding) {
        (true, _) => std::str::from_utf8(raw).ok().map(str::to_owned),
        (false, NameEncoding::Legacy(label)) => decode_legacy(raw, label),
        (false, _) => decode_legacy(raw, "CP437"),
    }
    .unwrap_or_else(|| String::from_utf8_lossy(raw).into_owned());
    let mut result: String = decoded.chars().map(|ch| {
        if (ch.is_control() && !matches!(ch, '\n' | '\r' | '\t'))
            || matches!(ch, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}') {
            '\u{fffd}'
        } else {
            ch
        }
    }).collect();
    if entry.details.comment_truncated {
        result.push('…');
    }
    result
}
/// Advisory selection metadata. Creation always takes a new frozen input tree.
#[derive(Debug, Default)]
pub struct InputInfo {
    /// Present only for successfully inspected addition inputs.
    pub selection: Option<xdzip_io::InputSelection>,
    /// An archive record or implicit directory occupies the destination.
    pub existing: bool,
    /// Another effective input has exactly this target name.
    pub duplicate: bool,
    /// At least one occupant of a conflicting path is a directory.
    pub directory_conflict: bool,
    /// This input cannot be admitted, including a missing or protected source.
    pub unavailable: bool,
    /// An ordinary file size is available; directory totals are deliberately unknown.
    pub known: bool,
    /// Selected leaf is a directory; no descendants were scanned.
    pub directory: bool,
    /// Current ordinary-file length, valid only when known.
    pub bytes: u64,
}
/// Physical file totals for the entire metadata snapshot, excluding directories and links.
#[derive(Clone, Copy, Debug, Default)]
pub struct ArchiveSummary {
    /// Logical byte stream used for splitting and joining.
    pub stream_bytes: u64,
    /// Preserved limit for numbered edits, zero when unavailable.
    pub volume_edit_bytes: u64,
    /// Declared uncompressed bytes, absent for incomplete totals.
    pub size: Option<u64>,
    /// Packed bytes, absent when storage is shared or unknown.
    pub packed: Option<u64>,
    /// Packed percentage of original bytes, absent for a zero or unknown denominator.
    pub ratio_percent: Option<f64>,
}
/// The sole payload event for one accepted request. Finished follows it exactly once.
#[derive(Debug)]
pub enum Payload {
    /// Bounded UTF-8 JSON shared by desktop and CLI.
    Analysis(Vec<u8>),
    /// Bounded discovery report or export receipt.
    Discovery(Vec<u8>),
    /// Bounded checksum report with per-file outcomes.
    Hash(Vec<u8>),
    /// Per-record archive recovery results.
    Recovery(Vec<u8>),
    /// Bounded JSON comparison with physical identities.
    Comparison(Vec<u8>),
    /// Plain-text projection and edit capability for the current archive.
    ArchiveComment(crate::updating::comment::Comment),
    /// Complete authenticated preview. Its bounded bytes participate in mailbox backpressure.
    Preview(crate::preview::Content),
    /// Lightweight receipt for opening a physical catalog.
    CatalogOpened {
        /// Immutable session identity.
        session: u64,
        /// Detected format.
        format: xdzip_codec_api::Format,
    },
    /// Headless page retaining physical identity and effective names.
    Catalog {
        /// Source session.
        session: u64,
        /// Physical record count.
        total: u64,
        /// Bounded metadata page.
        entries: Vec<crate::catalog::PhysicalEntry>,
    },
    /// Resolved selectors; no target authority is conferred.
    Selected {
        /// Physical or navigation identities.
        selected: Vec<String>,
        /// Resolved existing directory identity.
        directory: String,
    },
    /// Frozen relative export names without host paths or destination authority.
    ExportManifest(Vec<crate::extraction::ExportEntry>),
    /// Metadata in the same order as the bounded selected input paths.
    Inputs(Vec<InputInfo>),
    /// Immutable bounded page with session and offset identity.
    Page {
        /// Session identity checked before acting.
        session: u64,
        /// Complete query result identity.
        key: QueryKey,
        /// Offset within the immutable result.
        offset: u64,
        /// Listing rows matching this query, including implicit navigation directories.
        total: u64,
        /// Complete physical record count, independent of the current directory.
        archive_total: u64,
        /// Sent with new navigation only. Scrolling never rescans metadata.
        summary: Option<Box<ArchiveSummary>>,
        /// One-based target position, zero when no location was requested.
        focus_row: u64,
        /// Inclusive pairs in the new stable order.
        selection: Vec<u32>,
        /// Whole-source editing admission, independent of the displayed page.
        update_allowed: bool,
        /// 0 unavailable, 1 add, 2 change or remove.
        protection_mode: u8,
        /// Bit 0 encrypted, bit 1 split, bit 2 unsupported records.
        edit_restriction: u8,
        /// Container determined from source bytes.
        format: xdzip_codec_api::Format,
        /// Host-derived same-folder name, revalidated by the output grant.
        folder_name: String,
        /// Opaque identity of the complete source volume group.
        source_group: String,
        /// Base archive name only for directly repartitionable streams.
        volume_name: String,
        /// Suggested new leaf for a confirmed, single-file format.
        suggested_name: String,
        /// At most 128 owned display rows.
        rows: Vec<Row>,
        /// Complete bounded navigation, sent only when opening a new session.
        navigation: Option<Vec<crate::navigation::Directory>>,
        /// The independent navigation budget was exceeded; flat browsing remains available.
        navigation_limited: bool,
    },
    /// Bounded metadata report.
    Preflight(xdzip_extract_plan::Report),
    /// Read-only extraction destination and projected records.
    OutputPlan(Box<crate::extraction::OutputPlan>),
    /// Current session, or zero when no session is open.
    Snapshot(u64),
    /// Request terminal; an empty error code means success.
    Finished(&'static str),
    /// All accepted requests drained, archive dropped, worker joined by receiver.
    ShutdownReady,
    /// One accepted heavy task identity, returned before its request terminal.
    TaskAccepted(u64),
    /// Initial image task and the bounded, naturally ordered reading list.
    ImageAccepted(u64, Vec<crate::catalog::ImagePage>),
    /// Target staging check succeeded, with untouched workspace count and selected identity.
    TargetChecked(u64, TargetIdentity),
    /// Latest coalesced task state; Event.request retains its originating request.
    /// This is not another ordinary payload or request terminal.
    Task(Box<crate::extraction::Snapshot>),
    /// Worker panicked; the service is abandoned and pending requests fail.
    RuntimeFault,
}
impl Payload {
    /// Count retained string bytes for end-to-end mailbox admission (containers separately bounded).
    pub fn bytes(&self) -> usize {
        match self {
            Self::ImageAccepted(_, pages) => {
                pages.capacity() * std::mem::size_of::<crate::catalog::ImagePage>()
                    + pages.iter().map(|page| page.path.capacity()).sum::<usize>()
            }
            Self::Discovery(report)
            | Self::Hash(report)
            | Self::Recovery(report)
            | Self::Comparison(report)
            | Self::Analysis(report) => report.capacity(),
            Self::ArchiveComment(comment) => comment.text.capacity(),
            Self::Preview(content) => {
                content.bytes.capacity() + std::mem::size_of::<crate::preview::Content>()
            }
            Self::Catalog { entries, .. } => entries
                .iter()
                .map(|entry| {
                    entry.display_name.len()
                        + entry.path.as_ref().map_or(0, String::len)
                        + std::mem::size_of::<crate::catalog::PhysicalEntry>()
                })
                .sum(),
            Self::Selected {
                selected,
                directory,
            } => selected.iter().map(|id| id.len() + 24).sum::<usize>() + directory.len(),
            Self::ExportManifest(entries) => entries.iter().map(|e| e.name.capacity() + 32).sum(),
            Self::Page {
                selection,
                summary,
                rows,
                navigation,
                folder_name,
                source_group,
                volume_name,
                suggested_name,
                ..
            } => {
                selection.capacity() * std::mem::size_of::<u32>()
                    + summary
                        .as_ref()
                        .map_or(0, |_| std::mem::size_of::<ArchiveSummary>())
                    + folder_name.len()
                    + source_group.len()
                    + volume_name.len()
                    + suggested_name.len()
                    + rows
                        .iter()
                        .map(|row| {
                            row.name.capacity()
                                + row.encryption_method.capacity()
                                + row.crc.capacity()
                                + row.attributes.capacity()
                                + row.comment.capacity()
                        })
                        .sum::<usize>()
                    + navigation
                        .iter()
                        .flatten()
                        .map(|node| node.name.len() + node.path.len())
                        .sum::<usize>()
            }
            Self::OutputPlan(plan) => plan.bytes(),
            Self::Preflight(report) => report.findings.len() * 64,
            Self::Inputs(rows) => rows.len() * std::mem::size_of::<InputInfo>(),
            _ => 0,
        }
    }
}
/// Receiver-delivered sequence is monotonic across payload, terminal and control events.
#[derive(Debug)]
pub struct Event {
    /// Delivery sequence, never reused within a service.
    pub sequence: u64,
    /// Accepted request identity; ShutdownReady uses the idempotent shutdown request ID.
    pub request: u64,
    /// Owned event data.
    pub payload: Payload,
}
/// Immediate command rejection. No ID is consumed when rejected.
#[derive(Debug, PartialEq, Eq)]
pub enum Rejection {
    /// A bounded queue is full or admission mutex is briefly contended.
    Busy,
    /// Shutdown or receiver loss already closed admission.
    Closed,
    /// Command payload exceeds the public bound.
    Invalid,
    /// Request sequence has no remaining representable identity.
    Exhausted,
}
type InputSelection = Option<Vec<xdzip_io::InputSelection>>;

struct Pending {
    id: u64,
    command: Command,
    control: Arc<Cancellation>,
    input_selection: Result<InputSelection, &'static str>,
    bytes: usize,
}
struct State {
    commands: VecDeque<Pending>,
    command_bytes: usize,
    tasks: tasks::Queue,
    task_turn: bool,
    events: VecDeque<(u64, Payload)>,
    controls: VecDeque<(u64, Payload)>,
    outstanding: BTreeMap<u64, Arc<Cancellation>>,
    last_id: u64,
    sequence: u64,
    bytes: usize,
    shutdown: Option<u64>,
    receiver_alive: bool,
    interactive_space: bool,
    worker_done: bool,
    shutdown_delivered: bool,
    failed: bool,
    fault_pending: bool,
    control_turn: bool,
}
impl Default for State {
    fn default() -> Self {
        Self {
            commands: VecDeque::with_capacity(MAX_OUTSTANDING),
            command_bytes: 0,
            tasks: tasks::Queue::default(),
            task_turn: false,
            events: VecDeque::with_capacity(256),
            controls: VecDeque::with_capacity(MAX_OUTSTANDING),
            outstanding: BTreeMap::new(),
            last_id: 0,
            sequence: 0,
            bytes: 0,
            shutdown: None,
            receiver_alive: true,
            interactive_space: false,
            worker_done: false,
            shutdown_delivered: false,
            failed: false,
            fault_pending: false,
            control_turn: true,
        }
    }
}
struct Shared {
    external_leases: Mutex<Vec<Arc<xdzip_io::Grant>>>,
    selections: Mutex<crate::query::Selections>,
    history: crate::updating::history::Shared,
    state: Mutex<State>,
    changed: Condvar,
    admission_closed: AtomicBool,
}
impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().expect("runtime mutex poisoned")
    }
    fn stop(&self, disconnect: bool) -> u64 {
        // This control lane never waits for data capacity. Critical sections contain no I/O,
        // callbacks or archive work. At most 128 atomic cancellation stores occur here.
        let mut state = self.lock();
        let id = match state.shutdown {
            Some(id) => id,
            None => {
                // Ordinary admission reserves the last ID for this mandatory control signal.
                state.last_id += 1;
                let id = state.last_id;
                state.shutdown = Some(id);
                id
            }
        };
        // A closed service must not appear transiently busy while workers finish.
        // Publish closure while holding the same lock as the authoritative state.
        self.admission_closed.store(true, Ordering::Release);
        for control in state.outstanding.values() {
            control.cancel();
        }
        state.tasks.cancel_all();
        if disconnect {
            state.receiver_alive = false;
        }
        self.changed.notify_all();
        id
    }
}
type ReaderLevels = Mutex<Vec<Option<Archive>>>;

/// Non-owning, session-scoped permission to freeze a selection for another reader.
pub struct CopySource {
    levels: Weak<ReaderLevels>,
    session: u64,
}

/// Exclusive producer handle. Send, but foreign callers must not concurrently call it.
pub struct Client(Arc<Shared>, Weak<ReaderLevels>);
/// Exclusive receiver. Blocking receive/join belongs on the receiver thread, never the GUI.
pub struct Receiver {
    shared: Arc<Shared>,
    worker: Option<JoinHandle<()>>,
    task_worker: Option<JoinHandle<()>>,
}

/// Start one product worker and return independently owned command and receive handles.
pub fn start() -> std::io::Result<(Client, Receiver)> {
    start_worker(false, false)
}
/// CLI selection IDs must use the same complete order as CLI listing.
pub fn start_complete() -> std::io::Result<(Client, Receiver)> {
    start_worker(false, true)
}

/// Start a read-only physical catalog and check session without navigation models.
pub fn start_catalog() -> std::io::Result<(Client, Receiver)> {
    start_worker(true, false)
}
fn nested_fits(depth: usize, retained: u64, next: u64) -> bool {
    depth < 8 && retained.saturating_add(next) <= crate::extraction::MAX_FILE_BYTES
}

fn start_worker(catalog_only: bool, complete: bool) -> std::io::Result<(Client, Receiver)> {
    let snapshots = Arc::new(Mutex::new(vec![None::<Archive>]));
    let handle = Arc::downgrade(&snapshots);
    let mut active = 0;
    let mut staged: Option<usize> = None;
    let mut previous_wim: Option<(usize, Archive)> = None;
    spawn_with_shared(move |request, command, control, shared, input_selection| {
        // Only metadata workers mutate the stack. Foreign readers and rename previews
        // use try_lock so that neither blocks on another reader's command.
        let mut levels = snapshots.lock().map_err(|_| "runtime_fault")?;
        if catalog_only
            && !matches!(
                &command,
                Command::Open(_)
                    | Command::OpenWithPassword { .. }
                    | Command::OpenWithFilenameEncoding { .. }
                    | Command::Catalog { .. }
                    | Command::Analyze { .. }
                    | Command::Compare { .. }
                    | Command::Check { .. }
                    | Command::CloseSession(_)
            )
        {
            return Err("invalid_command");
        }
        // Page delivery can be cancelled after execute succeeds. Keep the prior
        // snapshot until a request names the session actually shown by the UI.
        // A cancelled delivery can leave the controller on the prior WIM
        // image. Its next session-bound command acknowledges which page won.
        if let Some((index, prior)) = previous_wim.take()
            && index < levels.len()
        {
            if command.navigation_session() == Some(prior.key.session.get()) {
                levels[index] = Some(prior);
            } else if command.navigation_session().is_none()
                && !matches!(
                    command,
                    Command::Open(_)
                        | Command::OpenWithRecoveryHint(_)
                        | Command::OpenWithParent { .. }
                        | Command::OpenWithPassword { .. }
                        | Command::OpenWithFilenameEncoding { .. }
                        | Command::OpenVerifiedArchive { .. }
                )
            {
                previous_wim = Some((index, prior));
            }
        }
        let session_at = |i: usize| levels[i].as_ref().map(|a| a.key().session.get());
        let mut slot = active;
        if let (Some(candidate), Some(session)) = (staged, command.navigation_session()) {
            if session_at(candidate) == Some(session) {
                slot = candidate;
            } else if session_at(active) != Some(session) {
                return Err("stale_session");
            }
            if !matches!(command, Command::Browse { query, .. } if query != 0) {
                active = slot;
                staged = None;
                levels.truncate(active + 1);
            }
        }
        let mut entering = None;
        let mut returning = false;
        let mut command = match command {
            Command::OpenNested {
                entry,
                session,
                path,
                password,
            } => {
                let parent = levels[active]
                    .as_ref()
                    .filter(|a| a.key().session.get() == session)
                    .ok_or("stale_session")?;
                parent.source.validate().map_err(|_| "source_changed")?;
                let size = std::fs::metadata(&path).map_err(|_| "source_io")?.len();
                let prior = levels
                    .iter()
                    .skip(1)
                    .flatten()
                    .map(|a| a.source.length())
                    .fold(0, u64::saturating_add);
                if !nested_fits(active, prior, size) {
                    return Err("resource_limit");
                }
                entering = Some((prior, entry));
                slot = levels.len();
                levels.push(None);
                match password {
                    Some(password) => Command::OpenWithPassword {
                        path,
                        password,
                        encoding: None,
                    },
                    None => Command::Open(path),
                }
            }
            Command::ReturnNested { from, session, .. } => {
                if !levels[active]
                    .as_ref()
                    .is_some_and(|a| a.key().session.get() == from)
                {
                    return Err("stale_session");
                }
                slot = levels
                    .iter()
                    .position(|a| a.as_ref().is_some_and(|a| a.key().session.get() == session))
                    .ok_or("stale_session")?;
                if slot >= active {
                    return Err("stale_session");
                }
                returning = true;
                command
            }
            Command::Open(_)
            | Command::OpenWithRecoveryHint(_)
            | Command::OpenWithParent { .. }
            | Command::OpenVerifiedArchive { .. }
            | Command::OpenWithPassword { .. }
            | Command::OpenWithFilenameEncoding { .. } => {
                levels.truncate(1);
                active = 0;
                slot = 0;
                staged = None;
                command
            }
            _ => command,
        };
        let prior_view = if let Some(archive) = levels[slot].as_ref()
            && let Some(view) = archive
                .switch_wim(&mut command, control)
                .map_err(scan_error)?
        {
            levels[slot].replace(view)
        } else {
            None
        };
        let (ancestors, current) = levels.split_at_mut(slot);
        let mut result = execute(
            (ancestors, &mut current[0]),
            request,
            command,
            control,
            shared,
            (catalog_only, complete),
            input_selection,
        );
        if let Some(prior) = prior_view {
            if result.is_ok() {
                previous_wim = Some((slot, prior));
            } else {
                levels[slot] = Some(prior);
            }
        }
        if let Some((prior, entry)) = entering {
            if let Ok(Payload::Page {
                update_allowed,
                edit_restriction,
                ..
            }) = &mut result
            {
                // Check the source actually opened as well as the pre-open metadata.
                let length = levels[slot]
                    .as_ref()
                    .ok_or("stale_session")?
                    .source
                    .length();
                if !nested_fits(active, prior, length) {
                    levels.pop();
                    return Err("resource_limit");
                }
                let (parents, child) = levels.split_at_mut(slot);
                let child = child[0].as_mut().ok_or("stale_session")?;
                child
                    .source
                    .protect_parents(&parents[active].as_ref().ok_or("stale_session")?.source);
                let parent = parents[active].as_ref().ok_or("stale_session")?;
                child.source.parent_entry = entry;
                if !parent.can_update()
                    || entry == 0
                    || length > crate::updating::NESTED_LIMIT as u64
                    || !parent
                        .entry(entry)
                        .is_ok_and(|row| !row.directory && row.size == length)
                {
                    child.update_allowed = false;
                    // Preserve the first blocking ancestor across deeper navigation.
                    // The high nibble holds its zero-based index (at most eight levels).
                    let blocked = if parent.edit_restriction & 8 != 0 {
                        parent.edit_restriction & 0xf0
                    } else {
                        (active as u8) << 4
                    };
                    child.edit_restriction |= 8 | blocked;
                }
                *update_allowed = child.update_allowed;
                *edit_restriction = child.edit_restriction;
                staged = Some(slot);
            } else {
                levels.pop();
            }
        } else if returning && result.is_ok() {
            staged = Some(slot);
        } else if levels[slot].is_none() || matches!(result, Err("source_changed")) {
            previous_wim = None;
            levels.clear();
            levels.push(None);
            active = 0;
            staged = None;
        }
        result
    })
    .map(|(mut client, receiver)| {
        client.1 = handle;
        (client, receiver)
    })
}
#[cfg(test)]
fn spawn<F>(mut handler: F) -> std::io::Result<(Client, Receiver)>
where
    F: FnMut(Command, &Cancellation) -> Result<Payload, &'static str> + Send + 'static,
{
    spawn_with_shared(move |_, command, control, _, _| handler(command, control))
}
fn spawn_with_shared<F>(mut handler: F) -> std::io::Result<(Client, Receiver)>
where
    F: FnMut(
            u64,
            Command,
            &Cancellation,
            &Arc<Shared>,
            InputSelection,
        ) -> Result<Payload, &'static str>
        + Send
        + 'static,
{
    let shared = Arc::new(Shared {
        external_leases: Default::default(),
        selections: Default::default(),
        history: Default::default(),
        state: Mutex::new(State::default()),
        changed: Condvar::new(),
        admission_closed: AtomicBool::new(false),
    });
    let task_shared = Arc::clone(&shared);
    let task_worker = thread::Builder::new()
        .name("xdzip-extract".into())
        .spawn(move || tasks::worker(task_shared))?;
    let worker_shared = Arc::clone(&shared);
    let worker = thread::Builder::new()
        .name("xdzip-runtime".into())
        .spawn(move || {
            loop {
                let pending = {
                    let mut state = worker_shared.lock();
                    loop {
                        if let Some(pending) = state.commands.pop_front() {
                            state.command_bytes -= pending.bytes;
                            break Some(pending);
                        }
                        if state.shutdown.is_some() || !state.receiver_alive {
                            break None;
                        }
                        state = worker_shared
                            .changed
                            .wait(state)
                            .expect("runtime mutex poisoned");
                    }
                };
                let Some(pending) = pending else { break };
                let result = if pending.control.check().is_err() {
                    Err("cancelled")
                } else {
                    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        handler(
                            pending.id,
                            pending.command,
                            &pending.control,
                            &worker_shared,
                            pending.input_selection?,
                        )
                    })) {
                        Ok(result) => result,
                        Err(_) => {
                            worker_shared.stop(false);
                            let mut state = worker_shared.lock();
                            state.failed = true;
                            state.fault_pending = true;
                            worker_shared.changed.notify_all();
                            Err("runtime_unavailable")
                        }
                    }
                };
                let (mut payload, mut error) = match result {
                    Ok(payload) => (Some(payload), ""),
                    Err(error) => (None, error),
                };
                let bytes = payload.as_ref().map_or(0, Payload::bytes);
                if bytes > MAX_EVENT_BYTES {
                    payload = None;
                    error = "resource_limit";
                }
                let mut state = worker_shared.lock();
                while payload.is_some()
                    && state.bytes + bytes > MAX_EVENT_BYTES
                    && state.receiver_alive
                    && pending.control.check().is_ok()
                {
                    state = worker_shared
                        .changed
                        .wait(state)
                        .expect("runtime mutex poisoned");
                }
                if !state.receiver_alive {
                    break;
                }
                if pending.control.check().is_err() {
                    payload = None;
                    error = "cancelled";
                }
                if state.failed {
                    payload = None;
                    error = "runtime_unavailable";
                }
                if let Some(payload) = payload {
                    state.bytes += bytes;
                    state.events.push_back((pending.id, payload));
                }
                // Each outstanding request reserves two event slots; terminal cannot be crowded out.
                state
                    .events
                    .push_back((pending.id, Payload::Finished(error)));
                worker_shared.changed.notify_all();
            }
            // Drop session/source and handler captures before acknowledging worker completion.
            drop(handler);
            let mut state = worker_shared.lock();
            state.worker_done = true;
            worker_shared.changed.notify_all();
        });
    let worker = match worker {
        Ok(worker) => worker,
        Err(error) => {
            shared.stop(false);
            return Err(error);
        }
    };
    Ok((
        Client(Arc::clone(&shared), Weak::new()),
        Receiver {
            shared,
            worker: Some(worker),
            task_worker: Some(task_worker),
        },
    ))
}
impl Client {
    /// Opt in only when the receiver offers resume and cancellation controls.
    pub fn enable_space_prompts(&self) {
        self.0.lock().interactive_space = true;
    }

    /// Check a preview against the entire immutable index, even when the search
    /// hides siblings. No file access or waiting for an in-progress query.
    /// A missing result invalidates the preview. Commit repeats the full checks.
    pub fn occupied_names(&self, session: u64, names: &[String]) -> Option<Vec<u8>> {
        if names.len() > xdzip_codec_api::MAX_ENTRIES
            || names.iter().map(String::len).sum::<usize>() > 4 * 1024 * 1024
        {
            return None;
        }
        let rows = {
            let owner = self.1.upgrade()?;
            let levels = owner.try_lock().ok()?;
            let archive = levels
                .iter()
                .flatten()
                .find(|a| a.key().session.get() == session && a.can_update())?;
            Arc::clone(&archive.rows)
        };
        let mut targets: std::collections::HashSet<_> =
            names.iter().map(|name| name.as_bytes()).collect();
        for row in rows.iter() {
            let path = row.name_bytes();
            targets.remove(path.strip_suffix(b"/").unwrap_or(path));
            if targets.is_empty() {
                break;
            }
        }
        Some(
            names
                .iter()
                .map(|name| u8::from(!targets.contains(name.as_bytes())))
                .collect(),
        )
    }

    /// Bind this reader's immutable session to a subsequent destination command.
    /// This does not keep a closed reader, its contents or its credentials alive.
    pub fn copy_source(&self, session: u64) -> CopySource {
        CopySource {
            levels: self.1.clone(),
            session,
        }
    }

    /// Normal admission never waits for queue capacity. Create and Add capture
    /// the explicitly selected roots before enqueueing any background work.
    pub fn submit(&self, command: Command) -> Result<u64, Rejection> {
        self.submit_inner(command, false, None)
    }
    /// Retain the selection already captured before a host's own command queue.
    pub fn submit_with_input_selection(
        &self,
        command: Command,
        selection: Result<Vec<xdzip_io::InputSelection>, &'static str>,
    ) -> Result<u64, Rejection> {
        self.submit_inner(command, false, Some(selection))
    }
    /// Serialize admission for a headless host. This waits only for the short
    /// state mutex and never for queue capacity. Create and Add use the same
    /// confirmation-time identity capture as desktop admission.
    pub fn submit_wait(&self, command: Command) -> Result<u64, Rejection> {
        self.submit_inner(command, true, None)
    }
    fn submit_inner(
        &self,
        command: Command,
        wait: bool,
        selection: Option<Result<Vec<xdzip_io::InputSelection>, &'static str>>,
    ) -> Result<u64, Rejection> {
        if !command.bounded() {
            return Err(Rejection::Invalid);
        }
        if self.0.admission_closed.load(Ordering::Acquire) {
            return Err(Rejection::Closed);
        }
        let paths = match &command {
            Command::Create(options, _) => Some(&options.inputs),
            Command::EditVolumes {
                edit: crate::updating::VolumeEdit::Add(options),
                ..
            }
            | Command::Update { options, .. } => Some(&options.inputs),
            _ => None,
        };
        let input_selection = match (paths, selection) {
            (Some(paths), Some(selection)) => {
                if selection
                    .as_ref()
                    .is_ok_and(|selection| selection.len() != paths.len())
                {
                    return Err(Rejection::Invalid);
                }
                selection.map(Some)
            }
            (Some(paths), None) => xdzip_io::InputSelection::capture_paths(paths)
                .map(Some)
                .map_err(xdzip_io::InputError::code),
            (None, None) => Ok(None),
            (None, Some(_)) => return Err(Rejection::Invalid),
        };
        let bytes = command.bytes()
            + input_selection
                .as_ref()
                .ok()
                .and_then(Option::as_ref)
                .map_or(0, |s| {
                    s.capacity() * std::mem::size_of::<xdzip_io::InputSelection>()
                });
        let mut state = if wait {
            self.0.lock()
        } else {
            match self.0.state.try_lock() {
                Ok(state) => state,
                Err(TryLockError::WouldBlock) => {
                    return Err(if self.0.admission_closed.load(Ordering::Acquire) {
                        Rejection::Closed
                    } else {
                        Rejection::Busy
                    });
                }
                Err(TryLockError::Poisoned(_)) => panic!("runtime mutex poisoned"),
            }
        };
        if state.shutdown.is_some() || !state.receiver_alive {
            return Err(Rejection::Closed);
        }
        if state.outstanding.len() >= MAX_OUTSTANDING
            || state.command_bytes + bytes > MAX_COMMAND_BYTES
        {
            return Err(Rejection::Busy);
        }
        if state.last_id >= u64::MAX - 1 {
            return Err(Rejection::Exhausted);
        }
        state.last_id += 1;
        let id = state.last_id;
        let control = Arc::new(Cancellation::default());
        state.outstanding.insert(id, Arc::clone(&control));
        state.command_bytes += bytes;
        state.commands.push_back(Pending {
            id,
            command,
            control,
            input_selection,
            bytes,
        });
        self.0.changed.notify_all();
        Ok(id)
    }
    /// Independent cancellation lane. Acknowledgement is a separate terminal event;
    /// the target may already have completed and still retains its original terminal outcome.
    pub fn cancel(&self, target: u64) -> Result<u64, Rejection> {
        let mut state = self.0.lock();
        if state.shutdown.is_some() || !state.receiver_alive {
            return Err(Rejection::Closed);
        }
        if state.controls.len() >= MAX_OUTSTANDING {
            return Err(Rejection::Busy);
        }
        if state.last_id >= u64::MAX - 1 {
            return Err(Rejection::Exhausted);
        }
        state.last_id += 1;
        let id = state.last_id;
        let error = if let Some(control) = state.outstanding.get(&target) {
            control.cancel();
            ""
        } else {
            "stale_request"
        };
        state.controls.push_back((id, Payload::Finished(error)));
        self.0.changed.notify_all();
        Ok(id)
    }
    /// Idempotent out-of-band shutdown; repeated calls return the same control request ID.
    pub fn shutdown(&self) -> u64 {
        self.0.stop(false)
    }
}
impl Receiver {
    /// Blocking event receive, including the shutdown join barrier. No idle polling.
    pub fn receive(&mut self) -> Option<Event> {
        let mut state = self.shared.lock();
        loop {
            let item = if state.task_turn && !state.tasks.pending.is_empty() {
                state.task_turn = false;
                state.tasks.take_event()
            } else if state.fault_pending {
                state.fault_pending = false;
                Some((0, Payload::RuntimeFault))
            } else if state.control_turn && !state.controls.is_empty() || state.events.is_empty() {
                state.control_turn = false;
                state.controls.pop_front()
            } else {
                state.control_turn = true;
                state.events.pop_front()
            };
            let item = item.or_else(|| state.tasks.take_event());
            if let Some((request, payload)) = item {
                state.task_turn = !matches!(payload, Payload::Task(_));
                state.bytes -= payload.bytes();
                if matches!(payload, Payload::Finished(_)) {
                    state.outstanding.remove(&request);
                }
                state.sequence = state
                    .sequence
                    .checked_add(1)
                    .expect("event sequence exhausted");
                let event = Event {
                    sequence: state.sequence,
                    request,
                    payload,
                };
                self.shared.changed.notify_all();
                return Some(event);
            }
            if state.worker_done && state.tasks.done {
                if state.shutdown_delivered {
                    return None;
                }
                state.shutdown_delivered = true;
                state.sequence = state
                    .sequence
                    .checked_add(1)
                    .expect("event sequence exhausted");
                let event = Event {
                    sequence: state.sequence,
                    request: state.shutdown.unwrap_or(0),
                    payload: Payload::ShutdownReady,
                };
                drop(state);
                if let Some(worker) = self.worker.take() {
                    worker.join().expect("runtime worker panicked");
                }
                if let Some(worker) = self.task_worker.take() {
                    worker.join().expect("task worker panicked");
                }
                return Some(event);
            }
            state = self
                .shared
                .changed
                .wait(state)
                .expect("runtime mutex poisoned");
        }
    }
}
impl Drop for Client {
    fn drop(&mut self) {
        self.shutdown();
    }
}
impl Drop for Receiver {
    fn drop(&mut self) {
        // Abandonment cancels and wakes publication waits. Dropping JoinHandle detaches;
        // graceful ShutdownReady is the explicit joined path. Never join in a GUI destructor.
        self.shared.stop(true);
    }
}
fn execute(
    (parents, archive): (&[Option<Archive>], &mut Option<Archive>),
    request: u64,
    command: Command,
    control: &Cancellation,
    shared: &Arc<Shared>,
    (catalog_only, complete): (bool, bool),
    input_selection: InputSelection,
) -> Result<Payload, &'static str> {
    let fail = scan_error;
    let mut previous = None;
    let focus = match &command {
        Command::Browse {
            focus_entry,
            text,
            query,
            ..
        } => {
            if *query == 0 && crate::search::Search::parse(text).is_err() {
                return Err("invalid_search");
            }
            *focus_entry
        }
        _ => 0,
    };
    let expanded = if let Some(current) = archive.as_mut().filter(|a| {
        a.source.wim_images.is_some() && command.navigation_session() == Some(a.key().session.get())
    }) {
        current.prepare_wim(&command, control)?
    } else {
        false
    };
    let (session, directory, text, offset, sort, query, generation, revision, replace_navigation) =
        match command {
            Command::Recover {
                path,
                directory,
                expected,
            } => {
                return crate::recovery::run(&path, &directory, &expected, control)
                    .map(Payload::Recovery);
            }
            Command::Discover(req) => {
                let current = archive
                    .as_ref()
                    .filter(|a| a.key().session.get() == req.session)
                    .ok_or("stale_session")?;
                return req
                    .run_with_progress(current, control, &mut |bytes| {
                        // Only one extra event can be queued. If the reader falls behind the next
                        // batch retries the same offset, and the final report is always complete.
                        let payload = Payload::Discovery(bytes);
                        let mut state = shared.lock();
                        if !state.receiver_alive
                            || !state.events.is_empty()
                            || state.bytes + payload.bytes() > MAX_EVENT_BYTES
                            || control.check().is_err()
                        {
                            return false;
                        }
                        state.bytes += payload.bytes();
                        state.events.push_back((request, payload));
                        shared.changed.notify_all();
                        true
                    })
                    .map(Payload::Discovery);
            }
            Command::Hash(req) => {
                let current = req
                    .session
                    .map(|session| {
                        archive
                            .as_ref()
                            .filter(|a| a.key().session.get() == session)
                            .ok_or("stale_session")
                    })
                    .transpose()?;
                return req.run(current, control).map(Payload::Hash);
            }
            Command::Maintain {
                session,
                mode,
                path,
                proof,
                selected,
            } => {
                let current = archive
                    .as_ref()
                    .filter(|a| a.key().session.get() == session)
                    .ok_or("stale_session")?;
                use crate::updating::maintenance::{Outcome, Request};
                let req = Request {
                    mode,
                    path,
                    proof,
                    selected,
                };
                return match req.execute(current, &shared.history, control)? {
                    Outcome::Report(bytes) => Ok(Payload::Comparison(bytes)),
                    Outcome::Apply(job) => {
                        let job = job.with_parents(parents, control)?.record(&shared.history);
                        let id = shared.enqueue_task(request, tasks::Job::Update(job))?;
                        *archive = None;
                        Ok(Payload::TaskAccepted(id))
                    }
                };
            }
            Command::CompareLocations {
                session,
                source,
                roots,
                local,
                exact,
            } => {
                let current = archive
                    .as_ref()
                    .filter(|a| a.key().session.get() == session)
                    .ok_or("stale_session")?;
                let result = if let Some(source) = source {
                    let owner = source.levels.upgrade().ok_or("copy_source_changed")?;
                    let mut levels = owner.try_lock().map_err(|_| "busy")?;
                    let other = levels
                        .iter_mut()
                        .flatten()
                        .find(|a| a.key().session.get() == source.session)
                        .ok_or("copy_source_changed")?;
                    if other.source.wim_images.is_some() {
                        other.prepare_wim_selection(&[], control)?;
                    }
                    current.compare_locations(Some(other), &roots, false, exact, control)
                } else {
                    current.compare_locations(None, &roots, local, exact, control)
                };
                return result.map(Payload::Comparison);
            }
            Command::CopyLocal { paths, target } => {
                let source = paths.first().ok_or("invalid_selection")?.clone();
                return shared
                    .enqueue_task(
                        request,
                        tasks::Job::ExportCopy(crate::exporting::Job {
                            source,
                            target,
                            local: paths,
                            exact: None,
                        }),
                    )
                    .map(Payload::TaskAccepted);
            }
            Command::Compare {
                session,
                path,
                exact,
                text,
                reverse,
            } => {
                return archive
                    .as_ref()
                    .filter(|a| a.key().session.get() == session)
                    .ok_or("stale_session")?
                    .compare(Path::new(&path), exact, text, reverse, control)
                    .map(Payload::Comparison);
            }
            Command::DiagnoseVolumes(path) => {
                return crate::volume_diagnostic::diagnose(std::path::Path::new(&path), control)
                    .map(Payload::Analysis)
                    .map_err(fail);
            }
            Command::Inspect { session, entry } => {
                return archive
                    .as_ref()
                    .filter(|a| a.key().session.get() == session)
                    .ok_or("stale_session")?
                    .inspect_types(entry, parents.len(), control)
                    .map(Payload::Analysis)
                    .map_err(fail);
            }
            Command::CorrectName { session } => {
                let a = archive
                    .as_ref()
                    .filter(|a| a.key().session.get() == session)
                    .ok_or("stale_session")?;
                return a.correct_name(control).map(Payload::Analysis);
            }
            Command::Analyze { session } => {
                return archive
                    .as_ref()
                    .filter(|a| a.key().session.get() == session)
                    .ok_or("stale_session")?
                    .analyze(control)
                    .map(Payload::Analysis)
                    .map_err(fail);
            }
            Command::ArchiveComment { session } => {
                let current = archive
                    .as_ref()
                    .filter(|a| a.key().session.get() == session)
                    .ok_or("stale_session")?;
                return current
                    .archive_comment(control)
                    .map(Payload::ArchiveComment)
                    .map_err(fail);
            }
            Command::SaveArchiveComment { session, text } => {
                let current = archive
                    .as_ref()
                    .filter(|a| a.key().session.get() == session)
                    .ok_or("stale_session")?;
                let job = current.comment_job(text, control)?;
                let id = shared.enqueue_task(request, tasks::Job::Comment(job))?;
                *archive = None;
                return Ok(Payload::TaskAccepted(id));
            }
            Command::ReplaceEntryText {
                session,
                entry,
                draft,
                external_digest,
                expected_source,
            } => {
                let current = archive
                    .as_ref()
                    .filter(|a| a.key().session.get() == session)
                    .ok_or("stale_session")?;
                let job = current.replace_file_job(
                    entry,
                    Path::new(&draft),
                    expected_source,
                    external_digest.as_deref(),
                    control,
                )?;
                let id = shared.enqueue_task(
                    request,
                    tasks::Job::Update(job.with_parents(parents, control)?.record(&shared.history)),
                )?;
                return Ok(Payload::TaskAccepted(id));
            }
            Command::ExportEntryContent {
                session,
                source,
                original,
                protected_paths,
                protected_ids,
                target,
                overwrite,
            } => {
                let exact = crate::exporting::ExactFile {
                    session,
                    protected: protected_ids,
                    protected_paths,
                    overwrite,
                    #[cfg(windows)]
                    original,
                };
                #[cfg(not(windows))]
                let _ = original;
                return shared
                    .enqueue_task(
                        request,
                        tasks::Job::ExportCopy(crate::exporting::Job {
                            local: vec![],
                            source,
                            target,
                            exact: Some(exact),
                        }),
                    )
                    .map(Payload::TaskAccepted);
            }
            Command::FreezeSelection {
                session,
                selectors,
                files_only,
            } => {
                let current = archive
                    .as_ref()
                    .filter(|a| a.key().session.get() == session)
                    .ok_or("stale_session")?;
                current.source.validate().map_err(|_| "source_changed")?;
                let mut selected = current.resolve_query_selectors(&selectors, control)?;
                if files_only {
                    let mut files = Vec::new();
                    for token in selected {
                        control.check().map_err(fail)?;
                        let id = token.parse().map_err(|_| "invalid_selection")?;
                        if !current.entry(id).map_err(fail)?.directory {
                            files.push(token);
                        }
                    }
                    if files.is_empty() {
                        return Err("no_matching_files");
                    }
                    selected = files;
                }
                current.source.validate().map_err(|_| "source_changed")?;
                return Ok(Payload::Selected {
                    selected,
                    directory: String::new(),
                });
            }
            Command::Preview {
                session,
                entry,
                password,
                mode,
                text_fallback,
            } => {
                let current = archive
                    .as_ref()
                    .filter(|a| a.key().session.get() == session)
                    .ok_or("stale_session")?;
                return current
                    .preview_with_text_fallback(
                        entry,
                        password.as_ref(),
                        control,
                        mode,
                        text_fallback,
                    )
                    .map(Payload::Preview);
            }
            Command::Catalog { session, offset } => {
                let current = archive
                    .as_ref()
                    .filter(|a| a.key().session.get() == session)
                    .ok_or("stale_session")?;
                return Ok(Payload::Catalog {
                    session,
                    total: current.len() as u64,
                    entries: current.catalog(offset, 128, control).map_err(fail)?,
                });
            }
            Command::SelectMembers {
                session,
                members,
                entry_ids,
                directory,
            } => {
                let current = archive
                    .as_ref()
                    .filter(|a| a.key().session.get() == session)
                    .ok_or("stale_session")?;
                let selected = current.resolve_members(&members, &entry_ids, control)?;
                let directory = current.resolve_directory(&directory, control)?;
                return Ok(Payload::Selected {
                    selected,
                    directory,
                });
            }
            Command::PublishExport { source, target } => {
                return shared
                    .enqueue_task(
                        request,
                        tasks::Job::ExportCopy(crate::exporting::Job {
                            local: vec![],
                            source,
                            target,
                            exact: None,
                        }),
                    )
                    .map(Payload::TaskAccepted);
            }
            Command::CopyEntries {
                session,
                source,
                options,
            } => {
                let target = archive
                    .as_ref()
                    .filter(|a| a.key().session.get() == session)
                    .ok_or("stale_session")?;
                let job = {
                    let owner = source.levels.upgrade().ok_or("copy_source_changed")?;
                    let mut levels = owner.try_lock().map_err(|e| match e {
                        TryLockError::WouldBlock => "busy",
                        TryLockError::Poisoned(_) => "copy_source_changed",
                    })?;
                    let from = levels
                        .iter_mut()
                        .flatten()
                        .find(|a| a.key().session.get() == source.session)
                        .ok_or("copy_source_changed")?;
                    from.prepare_wim_selection(&options.selected, control)?;
                    target.copy_entries_job(from, options, control)?
                };
                let id = shared.enqueue_task(
                    request,
                    tasks::Job::Update(job.with_parents(parents, control)?.record(&shared.history)),
                )?;
                *archive = None;
                return Ok(Payload::TaskAccepted(id));
            }
            Command::Move { session, options } => {
                let current = archive
                    .as_ref()
                    .filter(|a| a.key().session.get() == session)
                    .ok_or("stale_session")?;
                let job = current.move_job(options, control)?;
                let id = shared.enqueue_task(
                    request,
                    tasks::Job::Update(job.with_parents(parents, control)?.record(&shared.history)),
                )?;
                // No new request may use old physical IDs once editing is admitted.
                *archive = None;
                return Ok(Payload::TaskAccepted(id));
            }
            Command::ChangePassword {
                session,
                password,
                headers,
                confirmed,
            } => {
                let current = archive
                    .as_ref()
                    .filter(|a| a.key().session.get() == session)
                    .ok_or("stale_session")?;
                let job = current.protection_job(password, headers, confirmed, control)?;
                let id = shared.enqueue_task(request, tasks::Job::Update(job))?;
                // Never keep an undo copy across a protection boundary.
                *shared.history.lock().unwrap() = Default::default();
                *archive = None;
                return Ok(Payload::TaskAccepted(id));
            }
            Command::EditEntries { session, options } => {
                let current = archive
                    .as_ref()
                    .filter(|a| a.key().session.get() == session)
                    .ok_or("stale_session")?;
                let job = current.edit_entries_job(options, control)?;
                let id = shared.enqueue_task(
                    request,
                    tasks::Job::Update(job.with_parents(parents, control)?.record(&shared.history)),
                )?;
                // IDs belong to the retired snapshot after successful admission.
                *archive = None;
                return Ok(Payload::TaskAccepted(id));
            }
            Command::Update { session, options } => {
                let current = archive
                    .as_ref()
                    .filter(|a| a.key().session.get() == session)
                    .ok_or("stale_session")?;
                let job = current.update_selected_job(options, input_selection, control)?;
                let id = shared.enqueue_task(
                    request,
                    tasks::Job::Update(job.with_parents(parents, control)?.record(&shared.history)),
                )?;
                // No new request may use old physical IDs once editing is admitted.
                *archive = None;
                return Ok(Payload::TaskAccepted(id));
            }
            Command::ExportManifest { session, options } => {
                let current = archive
                    .as_ref()
                    .filter(|a| a.key().session.get() == session)
                    .ok_or("stale_session")?;
                return current
                    .export_manifest(&options, control)
                    .map(Payload::ExportManifest);
            }
            Command::Export { session, options } => {
                let current = archive
                    .as_ref()
                    .filter(|a| a.key().session.get() == session)
                    .ok_or("stale_session")?;
                return shared
                    .enqueue_task(
                        request,
                        tasks::Job::Export(current.export_job(options, control)?),
                    )
                    .map(Payload::TaskAccepted);
            }
            Command::OpenEntry {
                session,
                entry,
                cache,
                image_sequence,
                expected_source,
            } => {
                let archive = archive
                    .as_ref()
                    .filter(|a| a.key().session.get() == session)
                    .ok_or("stale_session")?;
                if let Some(identity) = expected_source
                    && archive
                        .source
                        .identities()
                        .map_err(|_| "source_changed")?
                        .as_slice()
                        != [identity]
                {
                    return Err("source_changed");
                }
                let job = archive.open_entry_job(entry, Path::new(&cache), control)?;
                // External applications may keep editing the copy after extraction ends.
                // The cache already caps this namespace at 256 private workspaces.
                if Path::new(&cache).ends_with("opened-files")
                    && let Some(grant) = &job.temporary
                {
                    let mut leases = shared.external_leases.lock().unwrap();
                    if leases.len() >= 256 {
                        return Err("resource_limit");
                    }
                    leases.push(grant.clone());
                }
                if let Some(recursive) = image_sequence {
                    let pages = archive
                        .image_pages(entry, recursive, control)
                        .map_err(fail)?;
                    let id = shared.enqueue_task(request, tasks::Job::Extract(job))?;
                    return Ok(Payload::ImageAccepted(id, pages));
                }
                return shared
                    .enqueue_task(request, tasks::Job::Extract(job))
                    .map(Payload::TaskAccepted);
            }
            Command::InspectAddition { session, options } => {
                let current = archive
                    .as_ref()
                    .filter(|a| a.key().session.get() == session)
                    .ok_or("stale_session")?;
                return current
                    .inspect_addition(&options, control)
                    .map(Payload::Inputs);
            }
            Command::InspectInputs(paths) => {
                let mut rows = Vec::with_capacity(paths.len());
                for path in paths {
                    control.check().map_err(|_| "cancelled")?;
                    // Keep links visible. These lengths are display-only and cannot
                    // authorize encoding, traversal, quota admission or publication.
                    let metadata = std::fs::symlink_metadata(path).ok();
                    rows.push(InputInfo {
                        known: metadata.as_ref().is_some_and(|m| m.is_file()),
                        directory: metadata.as_ref().is_some_and(|m| m.is_dir()),
                        bytes: metadata.filter(|m| m.is_file()).map_or(0, |m| m.len()),
                        ..InputInfo::default()
                    });
                }
                return Ok(Payload::Inputs(rows));
            }
            Command::CheckTarget {
                session,
                path,
                target_identity,
            } => {
                let path = Path::new(&path);
                if session != 0 {
                    let archive = archive
                        .as_ref()
                        .filter(|a| a.key().session.get() == session)
                        .ok_or("stale_session")?;
                    archive.source.validate().map_err(|_| "source_changed")?;
                    let ids = archive.source.identities().map_err(|_| "source_changed")?;
                    let target = xdzip_io::ExtractionTarget::open(path, &ids)
                        .map_err(xdzip_io::OutputError::code)?;
                    target
                        .require_identity(target_identity)
                        .map_err(xdzip_io::OutputError::code)?;
                    let leftovers = target.leftover_count();
                    return Ok(Payload::TargetChecked(leftovers as u64, target.identity()));
                }
                let grant = xdzip_io::Grant::for_selected_creation(path)
                    .map_err(xdzip_io::OutputError::code)?;
                grant
                    .require_identity(target_identity)
                    .map_err(|_| "target_changed")?;
                let leftovers = grant.leftover_count();
                return Ok(Payload::TargetChecked(leftovers as u64, grant.identity()));
            }
            Command::RetryExtraction {
                session,
                task,
                target,
                target_identity,
            } => {
                let archive = archive
                    .as_ref()
                    .filter(|a| a.key().session.get() == session)
                    .ok_or("stale_session")?;
                return shared
                    .retry_extraction(request, task, archive, target, target_identity, control)
                    .map(Payload::TaskAccepted);
            }
            Command::Output {
                session,
                options,
                rules,
                target_identity,
                preview,
            } => {
                let archive = archive
                    .as_ref()
                    .filter(|a| a.key().session.get() == session)
                    .ok_or("stale_session")?;
                if preview {
                    return archive
                        .output_plan(options, &rules, target_identity, control)
                        .map(Box::new)
                        .map(Payload::OutputPlan);
                }
                let mut job = archive.extraction_with_rules(options, control, false, &rules)?;
                job.target_identity = target_identity;
                return shared
                    .enqueue_task(request, tasks::Job::Extract(job))
                    .map(Payload::TaskAccepted);
            }
            Command::Extract {
                session,
                options,
                target_identity,
            } => {
                let archive = archive
                    .as_ref()
                    .filter(|a| a.key().session.get() == session)
                    .ok_or("stale_session")?;
                let mut job = archive.extraction_job(options, control)?;
                job.target_identity = target_identity;
                return shared
                    .enqueue_task(request, tasks::Job::Extract(job))
                    .map(Payload::TaskAccepted);
            }
            Command::Convert {
                session,
                selection,
                output,
                target_identity,
            } => {
                let archive = archive
                    .as_ref()
                    .filter(|a| a.key().session.get() == session)
                    .ok_or("stale_session")?;
                let input = archive.extraction_job_with_names(selection, control, true)?;
                let job = crate::creation::Job {
                    options: output,
                    target_identity,
                    input_selection: None,
                };
                return shared
                    .enqueue_task(request, tasks::Job::Convert(Box::new((job, input))))
                    .map(Payload::TaskAccepted);
            }
            Command::Create(options, target_identity) => {
                return shared
                    .enqueue_task(
                        request,
                        tasks::Job::Create(crate::creation::Job {
                            options,
                            target_identity,
                            input_selection,
                        }),
                    )
                    .map(Payload::TaskAccepted);
            }
            Command::EditVolumes {
                session,
                output,
                edit,
            } => {
                let current = archive
                    .as_ref()
                    .filter(|a| a.key().session.get() == session)
                    .ok_or("stale_session")?;
                let job = current.volume_edit_job(edit, output, input_selection, control)?;
                return shared
                    .enqueue_task(request, tasks::Job::Update(job))
                    .map(Payload::TaskAccepted);
            }
            Command::Volumes { session, output } => {
                let archive = archive
                    .as_ref()
                    .filter(|a| a.key().session.get() == session)
                    .ok_or("stale_session")?;
                let job = archive.volume_job(output, control)?;
                return shared
                    .enqueue_task(request, tasks::Job::Check(job))
                    .map(Payload::TaskAccepted);
            }
            Command::Check { session } => {
                let archive = archive
                    .as_ref()
                    .filter(|a| a.key().session.get() == session)
                    .ok_or("stale_session")?;
                let job = archive.check_job(control)?;
                return shared
                    .enqueue_task(request, tasks::Job::Check(job))
                    .map(Payload::TaskAccepted);
            }
            Command::Snapshot => {
                return Ok(Payload::Snapshot(
                    archive.as_ref().map_or(0, |a| a.key().session.get()),
                ));
            }
            Command::ReturnNested {
                session,
                from: _,
                directory,
                sort,
                generation,
            } => (
                session,
                directory,
                String::new(),
                0,
                sort,
                0,
                generation,
                0,
                true,
            ),
            Command::OpenNested { .. } => return Err("invalid_command"),
            opening @ (Command::Open(_)
            | Command::OpenWithRecoveryHint(_)
            | Command::OpenWithParent { .. }
            | Command::OpenWithPassword { .. }
            | Command::OpenWithFilenameEncoding { .. }
            | Command::OpenVerifiedArchive { .. }) => {
                *archive = None;
                let request_hint = matches!(opening, Command::OpenWithRecoveryHint(_));
                let mut mode = if catalog_only {
                    crate::ScanMode::Catalog
                } else if complete {
                    crate::ScanMode::Complete
                } else {
                    crate::ScanMode::Interactive
                };
                let (path, password, verification, encoding) = match opening {
                    Command::OpenWithParent { path, parent } => {
                        mode = crate::ScanMode::Parent(parent);
                        (path, None, None, None)
                    }
                    Command::Open(path) | Command::OpenWithRecoveryHint(path) => {
                        (path, None, None, None)
                    }
                    Command::OpenWithPassword {
                        path,
                        password,
                        encoding,
                    } => (path, Some(password), None, encoding),
                    Command::OpenWithFilenameEncoding { path, encoding } => {
                        (path, None, None, Some(encoding))
                    }
                    Command::OpenVerifiedArchive { path, size, sha256 } => {
                        (path, None, Some((size, sha256)), None)
                    }
                    _ => unreachable!(),
                };
                let encoding = encoding
                    .as_deref()
                    .map(|label| {
                        xdzip_codec_api::names::filename_encoding(label)
                            .ok_or("invalid_filename_encoding")
                    })
                    .transpose()?;
                let mut damaged_zip = false;
                let opened = Archive::scan_source(
                    Path::new(&path),
                    control,
                    password,
                    mode,
                    verification
                        .as_ref()
                        .map(|(size, digest)| (*size, digest.as_str())),
                    encoding,
                    request_hint.then_some(&mut damaged_zip),
                )
                .map_err(|err| {
                    if matches!(err, xdzip_codec_api::ScanError::Io) {
                        // Preserve an unknown read failure unless the selected source still
                        // reports a specific access error. Never infer a lock from a generic I/O error.
                        match xdzip_io::open_regular_readonly(Path::new(&path)) {
                            Err(e) if xdzip_io::file_busy(&e) => "file_busy",
                            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
                                "source_access_denied"
                            }
                            _ => fail(err),
                        }
                    } else if damaged_zip {
                        "damaged_zip"
                    } else {
                        fail(err)
                    }
                })?;
                let session = opened.key().session.get();
                let format = opened.format();
                *archive = Some(opened);
                if catalog_only {
                    return Ok(Payload::CatalogOpened { session, format });
                }
                (session, String::new(), String::new(), 0, 0, 0, 1, 0, true)
            }
            Command::Browse {
                focus_entry: _,
                remember,
                session,
                directory,
                text,
                offset,
                sort,
                query,
                generation,
                revision,
            } => {
                previous = Some(remember);
                (
                    session, directory, text, offset, sort, query, generation, revision, false,
                )
            }
            Command::Preflight { session, selected } => {
                let archive = archive
                    .as_ref()
                    .filter(|a| a.key().session.get() == session)
                    .ok_or("stale_session")?;
                return archive
                    .preflight(&selected, control)
                    .map(Payload::Preflight)
                    .map_err(fail);
            }
            Command::CloseSession(session) => {
                if archive
                    .as_ref()
                    .is_none_or(|a| a.key().session.get() != session)
                {
                    return Err("stale_session");
                }
                *archive = None;
                *shared.history.lock().unwrap() = Default::default();
                *shared.selections.lock().unwrap() = Default::default();
                shared.external_leases.lock().unwrap().clear();
                return Ok(Payload::Snapshot(0));
            }
        };
    let archive = archive
        .as_mut()
        .filter(|a| a.key().session.get() == session)
        .ok_or("stale_session")?;
    let replace_navigation = replace_navigation
        || expanded
        || (query == 0 && archive.source.wim_images.is_some() && archive.wim_navigation_pending);
    let directory = if archive.source.wim_images.is_some()
        && archive.directories.is_none()
        && let Some(id) = directory.strip_prefix('d')
    {
        id.to_owned()
    } else {
        directory
    };
    let archive_total = archive.len() as u64;
    let summary = replace_navigation
        .then(|| {
            archive.status_summary(control).map(|mut stats| {
                stats.stream_bytes = archive.source.length();
                if archive.can_edit_volume_copy() {
                    stats.volume_edit_bytes =
                        archive.source.numbered_edit_limit().unwrap_or_default();
                }
                stats
            })
        })
        .transpose()
        .map_err(fail)?;
    let format = archive.format();
    let folder_name = archive.output_folder().to_owned();
    let source_group = archive.source.group_key();
    let volume_name = archive.volume_name().unwrap_or_default().to_owned();
    let navigation = replace_navigation.then(|| archive.directories().unwrap_or(&[]).to_vec());
    let navigation_limited = archive.directories().is_none();
    let generation = if generation == 0 {
        archive
            .cached_query
            .as_ref()
            .map_or(Some(1), |cache| cache.key.generation.get().checked_add(1))
            .ok_or("resource_limit")?
    } else {
        generation
    };
    let expected = if query == 0 {
        None
    } else {
        Some(QueryKey {
            session: archive.key().session,
            query: QueryId::try_from(query).map_err(|_| "stale_query")?,
            generation: QueryGeneration::try_from(generation).map_err(|_| "stale_query")?,
            revision: SnapshotRevision::try_from(revision).map_err(|_| "stale_query")?,
        })
    };
    let update_allowed = archive.can_update();
    let edit_restriction = archive.edit_restriction;
    if query == 0
        && let Some(selected) = previous
    {
        shared
            .selections
            .lock()
            .unwrap()
            .remember(archive, &selected, control)?;
    }
    let page = archive
        .query_with_focus(
            crate::query::QueryRequest {
                directory: &directory,
                text: &text,
                sort,
                offset,
                expected,
                generation,
            },
            focus,
            control,
        )
        .map_err(|error| match error {
            crate::query::QueryError::Scan(error) => fail(error),
            crate::query::QueryError::Stale => "stale_query",
        })?;
    if replace_navigation {
        archive.wim_navigation_pending = false;
    }
    Ok(Payload::Page {
        update_allowed,
        protection_mode: archive.protection_mode,
        edit_restriction,
        session,
        key: page.key,
        selection: if query == 0 && focus == 0 {
            shared
                .selections
                .lock()
                .unwrap()
                .restore(archive, control)?
        } else {
            vec![]
        },
        focus_row: page.focus.map_or(0, |i| i as u64 + 1),
        offset,
        total: page.total as u64,
        archive_total,
        summary: summary.map(Box::new),
        format,
        folder_name,
        source_group,
        volume_name,
        suggested_name: if replace_navigation && parents.is_empty() {
            archive.suggested_name().unwrap_or_default()
        } else {
            String::new()
        },
        navigation,
        navigation_limited,
        rows: page
            .rows
            .into_iter()
            .map(|listing| match listing {
                crate::query::QueryRow::Physical(entry) => Row {
                    id: entry.id.get(),
                    navigation_id: 0,
                    name: entry.display_name.clone(),
                    size: entry.size,
                    size_known: entry.size_known,
                    packed_size: entry.packed_size,
                    method: entry.details.effective_method.unwrap_or(entry.method),
                    modified_dos: entry.modified_dos,
                    directory: entry.directory,
                    encrypted: entry.encrypted,
                    warning: entry.warning,
                    encryption_method: entry.details.encryption.clone().unwrap_or_default(),
                    crc: entry
                        .details
                        .crc
                        .map(|(value, bits)| {
                            format!("{:0width$X}", value, width = usize::from(bits / 4))
                        })
                        .unwrap_or_default(),
                    attributes: entry.details.attributes.clone().unwrap_or_default(),
                    comment: display_comment(&entry),
                },
                crate::query::QueryRow::Directory(node) => Row {
                    id: 0,
                    navigation_id: node.id,
                    name: node.path.clone(),
                    size: 0,
                    size_known: false,
                    packed_size: 0,
                    method: 0,
                    modified_dos: 0,
                    directory: true,
                    encrypted: false,
                    warning: false,
                    encryption_method: String::new(),
                    crc: String::new(),
                    attributes: String::new(),
                    comment: String::new(),
                },
            })
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    #[test]
    fn comment_decoding_keeps_utf8_and_legacy_text_safe() {
        let control = Cancellation::default();
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/zip/normal.zip");
        let archive = crate::Archive::open(&path, &control).unwrap();
        let mut entry = archive.rows[0].clone();
        entry.details.comment_utf8 = true;
        entry.details.comment = "中文 <plain>\n\u{202e}".as_bytes().to_vec();
        assert_eq!(display_comment(&entry), "中文 <plain>\n�");
        entry.details.comment_utf8 = false;
        entry.name_encoding = xdzip_codec_api::names::NameEncoding::Utf8;
        entry.details.comment = b"caf\x82".to_vec();
        assert_eq!(display_comment(&entry), "café");
    }

    fn submit(client: &Client, make: impl Fn() -> Command) -> u64 {
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            match client.submit(make()) {
                Ok(id) => return id,
                Err(Rejection::Busy) if Instant::now() < deadline => thread::yield_now(),
                other => panic!("unexpected admission: {other:?}"),
            }
        }
    }
    fn drain(mut receiver: Receiver) -> Vec<Event> {
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let mut events = Vec::new();
            while let Some(event) = receiver.receive() {
                events.push(event);
            }
            tx.send(events).unwrap();
        });
        rx.recv_timeout(Duration::from_secs(5))
            .expect("shutdown/receiver must not deadlock")
    }
    #[test]
    fn advisory_input_sizes_are_ordered_nonrecursive_and_bounded() {
        let root = std::env::temp_dir().join(format!("xdzip-input-preview-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        struct Cleanup(std::path::PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = Cleanup(root.clone());
        std::fs::write(root.join("file"), b"seven!!").unwrap();
        std::fs::write(root.join("empty"), b"").unwrap();
        std::fs::create_dir(root.join("directory")).unwrap();
        std::fs::write(root.join("directory/descendant"), b"not included").unwrap();
        let paths = ["file", "directory", "empty", "missing"]
            .map(|name| root.join(name).to_string_lossy().into_owned())
            .to_vec();
        #[cfg(unix)]
        let paths = {
            std::os::unix::fs::symlink(root.join("file"), root.join("link")).unwrap();
            let mut paths = paths;
            paths.push(root.join("link").to_string_lossy().into_owned());
            paths
        };
        let (client, mut receiver) = start().unwrap();
        assert_eq!(
            client.submit(Command::InspectInputs(vec![paths[0].clone(); 257])),
            Err(Rejection::Invalid)
        );
        assert_eq!(
            client.submit(Command::InspectInputs(vec!["relative".into()])),
            Err(Rejection::Invalid)
        );
        let id = submit(&client, || Command::InspectInputs(paths.clone()));
        let event = receiver.receive().unwrap();
        assert_eq!(event.request, id);
        let Payload::Inputs(rows) = event.payload else {
            panic!("expected selection metadata")
        };
        assert_eq!(rows.len(), paths.len());
        assert!(rows[0].known && !rows[0].directory);
        assert_eq!(rows[0].bytes, 7);
        assert!(!rows[1].known && rows[1].directory);
        assert_eq!(rows[1].bytes, 0);
        assert!(rows[2].known && rows[2].bytes == 0);
        for row in &rows[3..] {
            assert!(!row.known && !row.directory && row.bytes == 0);
        }
        let terminal = receiver.receive().unwrap();
        assert_eq!(terminal.request, id);
        assert!(matches!(terminal.payload, Payload::Finished("")));
        client.shutdown();
        drain(receiver);
        assert_eq!(std::fs::read(root.join("file")).unwrap(), b"seven!!");
        assert_eq!(
            std::fs::read(root.join("directory/descendant")).unwrap(),
            b"not included"
        );
    }
    #[test]
    fn full_admission_cancel_shutdown_and_exactly_once_terminals() {
        let (release, gate) = mpsc::channel();
        let (started, entered) = mpsc::channel();
        let mut first = true;
        let (client, receiver) = spawn(move |_, _| {
            if first {
                first = false;
                started.send(()).unwrap();
                gate.recv().unwrap();
            }
            Ok(Payload::Snapshot(0))
        })
        .unwrap();
        let first_id = submit(&client, || Command::Snapshot);
        entered
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        let ids: Vec<_> = std::iter::once(first_id)
            .chain((1..MAX_OUTSTANDING).map(|_| submit(&client, || Command::Snapshot)))
            .collect();
        assert_eq!(client.submit(Command::Snapshot), Err(Rejection::Busy));
        let cancel = client.cancel(ids[0]).unwrap();
        let shutdown = client.shutdown();
        assert_eq!(client.shutdown(), shutdown);
        assert_eq!(client.submit(Command::Snapshot), Err(Rejection::Closed));
        let held = client.0.lock();
        assert_eq!(client.submit(Command::Snapshot), Err(Rejection::Closed));
        drop(held);
        release.send(()).unwrap();
        let events = drain(receiver);
        for id in ids.into_iter().chain([cancel]) {
            assert_eq!(
                events
                    .iter()
                    .filter(|e| e.request == id && matches!(e.payload, Payload::Finished(_)))
                    .count(),
                1
            );
        }
        assert!(matches!(
            events.last().unwrap().payload,
            Payload::ShutdownReady
        ));
        assert_eq!(events.last().unwrap().request, shutdown);
        assert!(
            events
                .windows(2)
                .all(|pair| pair[0].sequence < pair[1].sequence)
        );
    }
    #[test]
    fn byte_backpressure_does_not_block_control_or_shutdown() {
        let (client, receiver) = spawn(|_, _| {
            Ok(Payload::Page {
                selection: vec![],
                update_allowed: false,
                protection_mode: 0,
                edit_restriction: 4,
                key: QueryKey {
                    session: 1.try_into().unwrap(),
                    query: 1.try_into().unwrap(),
                    generation: 1.try_into().unwrap(),
                    revision: 1.try_into().unwrap(),
                },
                navigation: None,
                navigation_limited: false,
                session: 1,
                offset: 0,
                total: 1,
                archive_total: 1,
                summary: None,
                focus_row: 0,
                format: xdzip_codec_api::Format::Zip,
                folder_name: "archive".into(),
                source_group: "test".into(),
                volume_name: String::new(),
                suggested_name: String::new(),
                rows: vec![Row {
                    id: 1,
                    navigation_id: 0,
                    name: "x".repeat(MAX_EVENT_BYTES / 2 - "archive".len() - "test".len()),
                    size: 0,
                    size_known: true,
                    packed_size: 0,
                    method: 0,
                    modified_dos: 0,
                    directory: false,
                    encrypted: false,
                    warning: false,
                    encryption_method: String::new(),
                    crc: String::new(),
                    attributes: String::new(),
                    comment: String::new(),
                }],
            })
        })
        .unwrap();
        let ids: Vec<_> = (0..3)
            .map(|_| submit(&client, || Command::Snapshot))
            .collect();
        let mut state = client.0.lock();
        let deadline = Instant::now() + Duration::from_secs(3);
        while state.bytes != MAX_EVENT_BYTES {
            let remaining = deadline.saturating_duration_since(Instant::now());
            assert!(!remaining.is_zero());
            state = client.0.changed.wait_timeout(state, remaining).unwrap().0;
        }
        drop(state);
        client.cancel(ids[2]).unwrap();
        client.shutdown();
        let events = drain(receiver);
        assert!(events.iter().any(|event| event.request == ids[2]
            && matches!(event.payload, Payload::Finished("cancelled"))));
        assert_eq!(
            events
                .iter()
                .filter(|e| matches!(e.payload, Payload::ShutdownReady))
                .count(),
            1
        );
    }
    #[test]
    fn a_complete_maximum_preview_crosses_the_bounded_event_queue() {
        let (client, mut receiver) = spawn(|_, _| {
            Ok(Payload::Preview(crate::preview::Content {
                session: 1,
                entry: 1,
                kind: 5,
                bytes: vec![0; crate::preview::IMAGE_BYTES],
            }))
        })
        .unwrap();
        let id = submit(&client, || Command::Snapshot);
        let mut observed = false;
        while let Some(event) = receiver.receive() {
            if event.request != id {
                continue;
            }
            match event.payload {
                Payload::Preview(content) => {
                    assert_eq!(content.bytes.len(), crate::preview::IMAGE_BYTES);
                    assert!(Payload::Preview(content).bytes() <= MAX_EVENT_BYTES);
                    observed = true;
                }
                Payload::Finished(error) => {
                    assert_eq!(error, "");
                    break;
                }
                _ => (),
            }
        }
        assert!(observed);
        client.shutdown();
        assert!(
            drain(receiver)
                .iter()
                .any(|e| matches!(e.payload, Payload::ShutdownReady))
        );
    }
    #[test]
    fn receiver_loss_and_idle_shutdown_wake_without_polling() {
        let (client, receiver) = start().unwrap();
        drop(receiver);
        assert_eq!(client.submit(Command::Snapshot), Err(Rejection::Closed));
        let (client, receiver) = start().unwrap();
        drop(client);
        let events = drain(receiver);
        assert_eq!(events.len(), 1);
        assert!(matches!(events[0].payload, Payload::ShutdownReady));
    }
    #[test]
    fn contention_rejection_and_identifier_exhaustion_preserve_shutdown_slot() {
        let (client, receiver) = start().unwrap();
        {
            let mut state = client.0.lock();
            assert_eq!(client.submit(Command::Snapshot), Err(Rejection::Busy));
            state.last_id = u64::MAX - 1;
        }
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            let result = client.submit(Command::Snapshot);
            if result == Err(Rejection::Busy) && Instant::now() < deadline {
                thread::yield_now();
                continue;
            }
            assert_eq!(result, Err(Rejection::Exhausted));
            break;
        }
        assert_eq!(client.shutdown(), u64::MAX);
        assert_eq!(drain(receiver).last().unwrap().request, u64::MAX);
    }
    #[test]
    fn worker_fault_abandons_service_and_completes_pending_requests() {
        let (client, receiver) =
            spawn(|_, _| -> Result<Payload, &'static str> { panic!("injected worker fault") })
                .unwrap();
        let id = submit(&client, || Command::Snapshot);
        let events = drain(receiver);
        assert_eq!(
            events
                .iter()
                .filter(|e| matches!(e.payload, Payload::RuntimeFault))
                .count(),
            1
        );
        assert!(
            events.iter().any(|e| e.request == id
                && matches!(e.payload, Payload::Finished("runtime_unavailable")))
        );
        assert!(matches!(
            events.last().unwrap().payload,
            Payload::ShutdownReady
        ));
    }
    #[test]
    fn nested_limits_apply_to_the_whole_path() {
        let limit = 8_u64 << 30;
        assert!(nested_fits(0, 0, limit));
        assert!(nested_fits(7, limit - 32, 32));
        assert!(!nested_fits(7, limit - 32, 33));
        assert!(!nested_fits(8, 0, 1));
        assert!(!nested_fits(1, 1, u64::MAX));
    }

    #[test]
    fn nested_navigation_commits_only_the_session_the_browser_keeps() {
        let (client, mut receiver) = start().unwrap();
        let fixture = |name: &str| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../tests/fixtures")
                .join(name)
                .to_string_lossy()
                .into_owned()
        };
        let mut page = |command| {
            let id = client.submit_wait(command).unwrap();
            let event = receiver.receive().unwrap();
            assert_eq!(event.request, id);
            let Payload::Page {
                session,
                update_allowed,
                ..
            } = event.payload
            else {
                panic!("unexpected page response {:?}", event.payload);
            };
            assert!(matches!(
                receiver.receive().unwrap().payload,
                Payload::Finished("")
            ));
            (session, update_allowed)
        };
        let (outer, _) = page(Command::Open(fixture("zip/normal.zip")));
        let enter = || Command::OpenNested {
            session: outer,
            entry: 0,
            path: fixture("extract/stored.zip"),
            password: None,
        };
        let browse = |session| Command::Browse {
            remember: vec![],
            focus_entry: 0,
            session,
            directory: String::new(),
            text: String::new(),
            sort: 0,
            offset: 0,
            query: 0,
            generation: 0,
            revision: 0,
        };
        let (abandoned, writable) = page(enter());
        assert!(!writable);
        // Simulate cancellation after receiving the page but before installing it.
        assert_eq!(page(browse(outer)).0, outer);
        let (child, writable) = page(enter());
        assert_ne!(child, abandoned);
        assert!(!writable);
        let back = |generation| Command::ReturnNested {
            from: child,
            session: outer,
            directory: String::new(),
            sort: 0,
            generation,
        };
        assert_eq!(page(back(3)).0, outer);
        assert_eq!(page(browse(child)), (child, false));
        assert_eq!(page(back(4)).0, outer);
        assert_eq!(page(browse(outer)).0, outer);
        let (reopened, _) = page(enter());
        client
            .submit_wait(Command::ArchiveComment { session: reopened })
            .unwrap();
        let Payload::ArchiveComment(comment) = receiver.receive().unwrap().payload else {
            panic!("expected the nested ZIP comment");
        };
        assert!(!comment.editable);
        assert!(matches!(
            receiver.receive().unwrap().payload,
            Payload::Finished("")
        ));
        client.submit_wait(browse(child)).unwrap();
        assert!(matches!(
            receiver.receive().unwrap().payload,
            Payload::Finished("stale_session")
        ));
        client.shutdown();
        drain(receiver);
    }

    #[test]
    fn recovery_hint_is_opt_in_and_preserves_open_errors() {
        let (client, mut receiver) = start().unwrap();
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/zip");
        let path = |name: &str| fixtures.join(name).to_string_lossy().into_owned();
        let mut check = |command, expected| {
            let id = client.submit_wait(command).unwrap();
            let event = receiver.receive().unwrap();
            assert_eq!(event.request, id);
            let Payload::Finished(error) = event.payload else {
                panic!("failed open must not publish archive data");
            };
            assert_eq!(error, expected);
        };
        for name in ["truncated.zip", "wrong-count.zip"] {
            check(Command::Open(path(name)), "invalid_archive");
            check(Command::OpenWithRecoveryHint(path(name)), "damaged_zip");
        }
        check(
            Command::OpenWithRecoveryHint(path("missing.zip")),
            "source_io",
        );
        check(
            Command::OpenWithRecoveryHint(path("README.md")),
            "invalid_archive",
        );
        check(
            Command::OpenWithRecoveryHint(path("../aescrypt/v0-phrase.aes")),
            "password_required",
        );
        let root = std::env::temp_dir().join(format!("xdzip-recovery-hint-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let split = root.join("split.zip");
        std::fs::copy(path("truncated.zip"), &split).unwrap();
        std::fs::write(root.join("split.z02"), b"part two").unwrap();
        check(
            Command::OpenWithRecoveryHint(split.to_string_lossy().into_owned()),
            "missing_volume",
        );
        std::fs::remove_file(root.join("split.z02")).unwrap();
        std::fs::remove_file(split).unwrap();
        std::fs::remove_dir(root).unwrap();
        client.shutdown();
        drain(receiver);
    }

    #[test]
    fn real_commands_preserve_session_and_payload_before_terminal() {
        let (client, mut receiver) = start().unwrap();
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/zip/normal.zip")
            .to_string_lossy()
            .into_owned();
        let id = submit(&client, || Command::Open(path.clone()));
        let page = receiver.receive().unwrap();
        assert_eq!(page.request, id);
        let session = match page.payload {
            Payload::Page {
                session,
                rows,
                navigation,
                navigation_limited,
                ..
            } => {
                assert_eq!(rows.len(), 4);
                assert!(!navigation_limited);
                assert_eq!(navigation.unwrap().len(), 1);
                session
            }
            _ => panic!("expected page"),
        };
        assert!(matches!(
            receiver.receive().unwrap().payload,
            Payload::Finished("")
        ));
        submit(&client, || Command::Browse {
            remember: vec![],
            focus_entry: 0,
            query: 0,
            generation: 0,
            revision: 0,
            session,
            directory: "d1".into(),
            text: String::new(),
            offset: 0,
            sort: 2,
        });
        match receiver.receive().unwrap().payload {
            Payload::Page {
                navigation,
                total,
                rows,
                ..
            } => {
                assert!(navigation.is_none());
                assert_eq!(total, 1);
                assert_eq!(rows[0].id, 2);
            }
            _ => panic!("expected bounded directory query"),
        }
        assert!(matches!(
            receiver.receive().unwrap().payload,
            Payload::Finished("")
        ));
        assert_eq!(
            client.submit(Command::Browse {
                remember: vec![],
                focus_entry: 0,
                query: 0,
                generation: 0,
                revision: 0,
                session,
                directory: String::new(),
                text: String::new(),
                offset: 0,
                sort: 13
            }),
            Err(Rejection::Invalid)
        );
        let stale = submit(&client, || Command::Browse {
            remember: vec![],
            focus_entry: 0,
            query: 0,
            generation: 0,
            revision: 0,
            sort: 0,
            session: session + 1,
            directory: String::new(),
            text: String::new(),
            offset: 0,
        });
        let error = receiver.receive().unwrap();
        assert_eq!(error.request, stale);
        assert!(matches!(error.payload, Payload::Finished("stale_session")));
        submit(&client, || Command::CloseSession(session));
        assert!(matches!(
            receiver.receive().unwrap().payload,
            Payload::Snapshot(0)
        ));
        assert!(matches!(
            receiver.receive().unwrap().payload,
            Payload::Finished("")
        ));
        client.shutdown();
        drain(receiver);
    }
}
