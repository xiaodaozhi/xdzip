//! Product cxx boundary: unique command and blocking event handles, no GUI archive calls.
mod cli;
mod documents;
use documents::document_preview;
mod update;
use cli::{cli_request_read, cli_request_write, cli_status_write, shell_request_read};

use xdzip_domain::identity::EntryId;
use xdzip_runtime::service;

// Generated ABI glue is the only unsafe boundary; handwritten service code remains safe Rust.
#[allow(unsafe_code)]
#[cxx::bridge(namespace = "xdzip::reader")]
mod ffi {
    enum Admission {
        Accepted,
        Busy,
        Closed,
        Invalid,
        Exhausted,
    }
    struct Submission {
        status: Admission,
        request_id: u64,
    }
    enum CommandKind {
        FreezeSelection,
        Preview,
        Open,
        OpenWithPassword,
        OpenNested,
        OpenNestedWithPassword,
        ReturnNested,
        OpenWithFilenameEncoding,
        Browse,
        Preflight,
        PreviewOutput,
        CloseSession,
        Snapshot,
        Extract,
        RetryExtraction,
        CheckTarget,
        Create,
        InspectInputs,
        OpenEntry,
        OpenImage,
        Check,
        PublishExport,
        Update,
        Export,
        ExportManifest,
        Move,
        CreateEntry,
        RenameEntry,
        ChangePassword,
        DeleteEntries,
        Discover,
        Hash,
        Recovery,
        Compare,
        Maintain,
        Analyze,
        Inspect,
        DiagnoseVolumes,
        CorrectName,
        ArchiveComment,
        SaveArchiveComment,
        ReplaceEntryText,
        ExportEntryContent,
        Convert,
        Volumes,
        CopyEntries,
    }
    struct MetadataLimits {
        entries: u64,
        directories: u64,
        directory_bytes: u64,
        rows_per_batch: u64,
    }
    struct Command {
        kind: CommandKind,
        session: u64,
        path: String,
        target_identity: String,
        directory: String,
        text: String,
        offset: u64,
        retry_task: u64,
        focus_entry: u64,
        query: u64,
        generation: u64,
        revision: u64,
        sort: u8,
        selected: Vec<u64>,
        selectors: Vec<String>,
        inputs: Vec<String>,
        exclusions: String,
        omitted_ids: Vec<u64>,
        conditional: u8,
        directory_policy: u8,
        restricted_policy: u8,
        include_only: bool,
        creation_plan: String,
        input_selection: Vec<String>,
        input_selection_error: bool,
        method: u16,
        level: u8,
        sha256_manifest: bool,
        volume_bytes: u64,
        volume_edit: u8,
        solid: bool,
        encrypt_headers: bool,
        encrypt: bool,
        password: String,
        all: bool,
        create_folder: bool,
        shell_layout: u8,
        output_mode: u8,
        strip: u8,
        flat: bool,
        conflict: u8,
        allow_high_ratio: bool,
        large_extraction: bool,
        batches: bool,
        extended_preview: bool,
        text_preview_fallback: bool,
        reconcile: bool,
        exact: bool,
    }
    struct Row {
        id: String,
        navigation_id: String,
        physical: bool,
        name: String,
        size: u64,
        size_known: bool,
        packed_size: u64,
        method: u16,
        modified_dos: u32,
        directory: bool,
        encrypted: bool,
        warning: bool,
        encryption_method: String,
        crc: String,
        attributes: String,
        comment: String,
    }
    struct Directory {
        id: String,
        parent: String,
        name: String,
        path: String,
        count: u64,
    }
    struct InputInfo {
        selection: String,
        existing: bool,
        duplicate: bool,
        directory_conflict: bool,
        unavailable: bool,
        known: bool,
        directory: bool,
        bytes: u64,
    }
    struct PlannedPath {
        id: u64,
        source: String,
        path: String,
        action: String,
        reason: String,
        directory: bool,
        conflict: bool,
    }
    #[derive(Default)]
    struct PreflightReport {
        capacity: String,
        batches: u64,
        largest: u64,
        demand: u64,
        default_file: u64,
        default_task: u64,
        large_file: u64,
        large_task: u64,
        target: String,
        available: String,
        conflicts: u64,
        blocked: u64,
        insufficient: bool,
        items: Vec<PlannedPath>,
        entries: u64,
        declared_bytes: String,
        findings: Vec<String>,
        finding_count: u64,
        unicode_review: bool,
    }
    struct TaskOutcome {
        name: String,
        original_name: String,
        size: u64,
        status: String,
        error: String,
    }
    struct TaskSnapshot {
        kind: String,
        source: String,
        format: String,
        creating: bool,
        total_known: bool,
        can_pause: bool,
        id: u64,
        session: u64,
        status: String,
        target: String,
        open_path: String,
        open_sources: Vec<String>,
        open_identities: Vec<String>,
        replacement_entry: u64,
        replacement_identity: String,
        current: String,
        files: u64,
        declared_bytes: u64,
        decoded_bytes: u64,
        read_bytes: u64,
        physical_records: u64,
        batch_count: u64,
        batch_processed: u64,
        batch_index: u64,
        verified_records: u64,
        verified_files: u64,
        verified_bytes: u64,
        written_bytes: u64,
        committed_bytes: u64,
        committed_files: u64,
        skipped_files: u64,
        created_directories: u64,
        elapsed_ms: u64,
        error: String,
        cleanup_warning: bool,
        outcome_uncertain: bool,
        leftovers: u64,
        details: Vec<TaskOutcome>,
        retry_count: u64,
        omitted_details: u64,
        external_reader: bool,
        output_parts: u64,
        prompt_id: u64,
        prompt_name: String,
        existing_bytes: u64,
        incoming_bytes: u64,
        rename_path: String,
        existing_modified: String,
        incoming_modified_dos: u32,
        overwrite_allowed: bool,
        password_prompt_id: u64,
        password_prompt_name: String,
        password_retry: bool,
    }
    enum EventKind {
        Selected,
        Preview,
        Page,
        Preflight,
        Snapshot,
        Finished,
        ShutdownReady,
        RuntimeFault,
        End,
        TaskAccepted,
        TaskUpdate,
        TargetChecked,
        Inputs,
        ExportManifest,
        Discover,
        Hash,
        Recovery,
        Comparison,
        Analysis,
        ArchiveComment,
    }
    struct ImagePage {
        id: u64,
        path: String,
        encrypted: bool,
    }
    struct Event {
        kind: EventKind,
        sequence: u64,
        request_id: u64,
        session: u64,
        offset: u64,
        total: u64,
        archive_total: u64,
        stream_bytes: u64,
        volume_edit_bytes: u64,
        archive_size: String,
        archive_packed: String,
        archive_ratio: f64,
        focus_row: u64,
        selection: Vec<u32>,
        update_allowed: bool,
        protection_mode: u8,
        edit_restriction: u8,
        format: String,
        target_identity: String,
        folder_name: String,
        source_group: String,
        volume_name: String,
        suggested_name: String,
        query: u64,
        generation: u64,
        revision: u64,
        rows: Vec<Row>,
        inputs: Vec<InputInfo>,
        image_pages: Vec<ImagePage>,
        directories: Vec<Directory>,
        replace_directories: bool,
        navigation_limited: bool,
        content: Vec<u8>,
        content_kind: u8,
        content_entry: u64,
        selectors: Vec<String>,
        report: PreflightReport,
        error: String,
        task: TaskSnapshot,
    }
    extern "Rust" {
        fn shell_request_read(directory: &str, root: &str) -> String;
        fn cli_request_read(directory: &str, root: &str) -> String;
        fn cli_request_write(directory: &str, root: &str, result: &str) -> bool;
        fn cli_status_write(root: &str, result: &str) -> bool;
        type Runtime;
        type CommandClient;
        type EventReceiver;
        fn metadata_limits() -> MetadataLimits;
        fn mailbox_byte_limit() -> usize;
        fn event_mailbox_bytes(event: &Event) -> usize;
        fn editor_decode(bytes: &[u8], label: &str) -> String;
        fn editor_detect_text_encoding(name: &str, bytes: &[u8], complete: bool) -> String;
        fn editor_encode(text: &str, label: &str) -> Vec<u8>;
        fn document_preview(bytes: &[u8], kind: &str, option: i32) -> Vec<u8>;
        fn editor_json(text: &str) -> String;
        fn inspector_kind(name: &str) -> u8;
        fn task_source_stamp(path: &str) -> String;
        fn supports_preview_name(name: &str) -> bool;
        fn editor_binary_header(bytes: &[u8]) -> bool;
        fn viewer_image_kind(name: &str) -> u8;
        fn viewer_exif(bytes: &[u8]) -> Vec<String>;
        fn valid_viewer_image(kind: u8, bytes: &[u8]) -> bool;
        type PlanScan;
        fn plan_scan() -> Box<PlanScan>;
        fn stop_plan(self: &PlanScan);
        fn review_plan(self: &PlanScan, request: &str) -> String;
        fn valid_output_types(text: &str, include_only: bool) -> bool;
        fn search_conditions(text: &str) -> String;
        fn valid_creation_exclusions(text: &str) -> bool;
        fn external_digest(path: &str) -> String;
        fn valid_entry_name(name: &str) -> bool;
        fn valid_archive_comment(text: &str) -> bool;
        fn sum_declared_sizes(values: &[u64]) -> String;
        fn freeze_input_selection(command: &mut Command);
        fn new_runtime() -> Result<Box<Runtime>>;
        fn take_client(self: &mut Runtime) -> Result<Box<CommandClient>>;
        fn take_receiver(self: &mut Runtime) -> Result<Box<EventReceiver>>;
        fn submit(self: &CommandClient, command: Command) -> Submission;
        fn submit_copy(
            self: &CommandClient,
            source: &CommandClient,
            command: Command,
        ) -> Submission;
        fn cancel(self: &CommandClient, request_id: u64) -> Submission;
        fn set_task_paused(self: &CommandClient, task: u64, paused: bool) -> bool;
        fn occupied_names(self: &CommandClient, session: u64, names: Vec<String>) -> Vec<u8>;
        fn cancel_task(self: &CommandClient, task: u64) -> bool;
        fn release_export(self: &CommandClient, task: u64) -> bool;
        fn decide_task(self: &CommandClient, task: u64, prompt: u64, policy: u8, all: bool)
        -> bool;
        fn respond_password(self: &CommandClient, task: u64, prompt: u64, password: String)
        -> bool;
        fn shutdown(self: &CommandClient) -> u64;
        fn next_event(self: &mut EventReceiver) -> Event;
    }
}
fn valid_archive_comment(text: &str) -> bool {
    service::valid_archive_comment(text)
}
fn mailbox_byte_limit() -> usize {
    service::MAX_EVENT_BYTES
}

// Account for the converted event, including strings and buffers created by this bridge.
fn event_mailbox_bytes(event: &ffi::Event) -> usize {
    use std::mem::size_of;
    let task = &event.task;
    let mut bytes = [
        &event.format,
        &event.folder_name,
        &event.source_group,
        &event.volume_name,
        &event.suggested_name,
        &event.error,
        &event.report.declared_bytes,
        &event.report.target,
        &event.report.available,
        &task.kind,
        &task.source,
        &task.format,
        &task.status,
        &task.target,
        &task.open_path,
        &task.replacement_identity,
        &task.current,
        &task.error,
        &task.prompt_name,
        &task.existing_modified,
        &task.password_prompt_name,
    ]
    .into_iter()
    .map(String::capacity)
    .sum::<usize>();
    bytes += event.report.items.capacity() * size_of::<ffi::PlannedPath>();
    for item in &event.report.items {
        bytes += item.path.capacity()
            + item.source.capacity()
            + item.action.capacity()
            + item.reason.capacity();
    }
    bytes += event.content.capacity();
    bytes += event.inputs.capacity() * size_of::<ffi::InputInfo>();
    bytes += event
        .inputs
        .iter()
        .map(|row| row.selection.capacity())
        .sum::<usize>();
    bytes += event.rows.capacity() * size_of::<ffi::Row>();
    bytes += event.directories.capacity() * size_of::<ffi::Directory>();
    bytes += task.details.capacity() * size_of::<ffi::TaskOutcome>();
    for strings in [
        &event.selectors,
        &event.report.findings,
        &task.open_sources,
        &task.open_identities,
    ] {
        bytes += strings.capacity() * size_of::<String>();
        bytes += strings.iter().map(String::capacity).sum::<usize>();
    }
    for row in &event.rows {
        bytes += row.name.capacity()
            + row.id.capacity()
            + row.navigation_id.capacity()
            + row.encryption_method.capacity()
            + row.crc.capacity()
            + row.attributes.capacity()
            + row.comment.capacity();
    }
    for node in &event.directories {
        bytes += node.id.capacity()
            + node.parent.capacity()
            + node.name.capacity()
            + node.path.capacity();
    }
    for detail in &task.details {
        bytes += detail.name.capacity()
            + detail.original_name.capacity()
            + detail.status.capacity()
            + detail.error.capacity();
    }
    bytes
}

/// Input slices live only through the call. A nonempty input never
/// converts to an empty string or buffer, so empty signals rejection.
pub fn editor_decode(bytes: &[u8], label: &str) -> String {
    xdzip_runtime::editor::decode(bytes, label).unwrap_or_default()
}
/// Borrow a verified text sample. Empty means that no supported encoding was detected.
pub fn editor_detect_text_encoding(name: &str, bytes: &[u8], complete: bool) -> String {
    xdzip_runtime::editor::detect_text_encoding(name, bytes, complete)
        .unwrap_or_default()
        .into()
}
/// No lossy substitution or filesystem side effects on rejection.
pub fn editor_encode(text: &str, label: &str) -> Vec<u8> {
    xdzip_runtime::editor::encode(text, label).unwrap_or_default()
}
/// Empty means invalid JSON or a size limit. Keep the draft intact.
pub fn editor_json(text: &str) -> String {
    xdzip_runtime::editor::pretty_json(text).unwrap_or_default()
}

/// Borrow the display name for a format allowlist check, with no I/O or retained data.
pub fn supports_preview_name(name: &str) -> bool {
    xdzip_runtime::preview::supports_name(name)
}

/// Check whether automatic text recognition should reject a known binary header.
pub fn editor_binary_header(bytes: &[u8]) -> bool {
    xdzip_runtime::editor::has_binary_header(bytes)
}

/// Identity and version are hints for rejecting stale task plans, never access grants.
pub fn task_source_stamp(path: &str) -> String {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return String::new();
    };
    if !meta.is_file() {
        return String::new();
    }
    let Ok(file) = std::fs::File::open(path) else {
        return String::new();
    };
    let Ok(stamp) = xdzip_io::FileVersion::read(&file) else {
        return String::new();
    };
    format!(
        "{}:{}:{:?}",
        stamp.identity.encode(),
        stamp.length,
        stamp.modified
    )
}

/// Identify the preview payload without classifying binary entries as text.
pub fn inspector_kind(name: &str) -> u8 {
    xdzip_runtime::preview::inspector_kind(name)
}

/// Look up the fixed decoder profile for the selected entry's name.
pub fn viewer_image_kind(name: &str) -> u8 {
    xdzip_runtime::preview::viewer_image_kind(name)
}

/// Only the allowlisted display fields are passed to the viewer.
pub fn viewer_exif(bytes: &[u8]) -> Vec<String> {
    xdzip_runtime::preview::jpeg_metadata(bytes).into()
}

/// Enforce encoded size, signature and dimension admission for the viewer.
pub fn valid_viewer_image(kind: u8, bytes: &[u8]) -> bool {
    xdzip_runtime::preview::valid_viewer_image(kind, bytes)
}
/// Read-only resource admission shared with the Qt receiver; no filesystem work.
pub fn metadata_limits() -> ffi::MetadataLimits {
    ffi::MetadataLimits {
        entries: xdzip_codec_api::MAX_WIM_ENTRIES as u64,
        directories: xdzip_runtime::navigation::MAX_DIRECTORIES as u64,
        directory_bytes: xdzip_runtime::navigation::MAX_DIRECTORY_BYTES as u64,
        rows_per_batch: 128,
    }
}
/// The desktop editor accepts both Western and full-width separators.
fn creation_exclusions(text: &str) -> Option<xdzip_domain::pattern::Exclusions> {
    if text.len() > 4096 {
        return None;
    }
    xdzip_domain::pattern::Exclusions::parse(
        text.split([';', '；']).filter(|s| !s.trim().is_empty()),
    )
}

/// Shared with one Qt worker until its completion or cancellation.
pub struct PlanScan(std::sync::atomic::AtomicBool);
fn plan_scan() -> Box<PlanScan> {
    Box::new(PlanScan(false.into()))
}
impl PlanScan {
    fn stop_plan(&self) {
        self.0.store(true, std::sync::atomic::Ordering::Relaxed)
    }
    fn review_plan(&self, request: &str) -> String {
        xdzip_runtime::creation::plan::preview(request, &|| {
            self.0.load(std::sync::atomic::Ordering::Relaxed)
        })
    }
}

fn valid_output_types(text: &str, include_only: bool) -> bool {
    use xdzip_runtime::extraction::{OutputRules, WriteMode};
    OutputRules::parse(WriteMode::All, 0, false, text)
        .and_then(|rules| rules.with_include_only(include_only))
        .is_ok()
}

fn search_conditions(text: &str) -> String {
    xdzip_runtime::search_conditions(text)
}
fn valid_creation_exclusions(text: &str) -> bool {
    creation_exclusions(text).is_some()
}

/// Syntax-only check for immediate feedback in the rename field.
fn external_digest(path: &str) -> String {
    xdzip_runtime::updating::external_digest(std::path::Path::new(path)).unwrap_or_default()
}
fn valid_entry_name(name: &str) -> bool {
    xdzip_runtime::updating::valid_entry_name(name)
}

/// Exact bounded metadata aggregation, without I/O or retaining the borrowed slice.
pub fn sum_declared_sizes(values: &[u64]) -> String {
    if values.len() > xdzip_codec_api::MAX_ENTRIES {
        return String::new();
    }
    values
        .iter()
        .map(|&value| u128::from(value))
        .sum::<u128>()
        .to_string()
}
/// Temporary owner. Each independent handle may be transferred once.
pub struct Runtime {
    client: Option<CommandClient>,
    receiver: Option<EventReceiver>,
}
/// Exclusive GUI command handle. Short admission/control calls only.
pub struct CommandClient(service::Client);
/// Exclusive receiver-thread handle. Receive may block and joins the worker at shutdown.
pub struct EventReceiver {
    receiver: service::Receiver,
    export_rows: std::collections::VecDeque<xdzip_runtime::extraction::ExportEntry>,
    export_request: u64,
    sequence: u64,
}
/// Start a runtime; thread creation failure returns a fixed error without source paths.
pub fn new_runtime() -> Result<Box<Runtime>, &'static str> {
    let (client, receiver) = service::start().map_err(|_| "runtime_unavailable")?;
    client.enable_space_prompts();
    Ok(Box::new(Runtime {
        client: Some(CommandClient(client)),
        receiver: Some(EventReceiver {
            receiver,
            export_rows: Default::default(),
            export_request: 0,
            sequence: 0,
        }),
    }))
}
impl Runtime {
    /// Transfer the unique producer.
    pub fn take_client(&mut self) -> Result<Box<CommandClient>, &'static str> {
        self.client
            .take()
            .map(Box::new)
            .ok_or("client_already_taken")
    }
    /// Transfer the unique blocking receiver.
    pub fn take_receiver(&mut self) -> Result<Box<EventReceiver>, &'static str> {
        self.receiver
            .take()
            .map(Box::new)
            .ok_or("receiver_already_taken")
    }
}
fn admission(result: Result<u64, service::Rejection>) -> ffi::Submission {
    match result {
        Ok(request_id) => ffi::Submission {
            status: ffi::Admission::Accepted,
            request_id,
        },
        Err(error) => ffi::Submission {
            request_id: 0,
            status: match error {
                service::Rejection::Busy => ffi::Admission::Busy,
                service::Rejection::Closed => ffi::Admission::Closed,
                service::Rejection::Invalid => ffi::Admission::Invalid,
                service::Rejection::Exhausted => ffi::Admission::Exhausted,
            },
        },
    }
}
fn freeze_input_selection(command: &mut ffi::Command) {
    match xdzip_io::InputSelection::capture_paths(&command.inputs) {
        Ok(selection) => {
            command.input_selection = selection.into_iter().map(|item| item.encode()).collect();
        }
        Err(_) => command.input_selection_error = true,
    }
}

impl CommandClient {
    /// One flag per proposed path, or no flags for a stale or unavailable index.
    pub fn occupied_names(&self, session: u64, names: Vec<String>) -> Vec<u8> {
        self.0.occupied_names(session, &names).unwrap_or_default()
    }

    /// Validate bounded foreign DTOs before admitting any work. Rejection consumes no ID.
    pub fn submit(&self, command: ffi::Command) -> ffi::Submission {
        self.submit_from(None, command)
    }

    /// Borrow the live reader only during admission. No secret crosses the C++ bridge.
    pub fn submit_copy(&self, source: &CommandClient, command: ffi::Command) -> ffi::Submission {
        self.submit_from(Some(source), command)
    }

    fn submit_from(
        &self,
        source: Option<&CommandClient>,
        command: ffi::Command,
    ) -> ffi::Submission {
        // Move the ABI-owned secret into zeroizing storage before any rejection.
        // It never becomes a progress field, debug string or retained event.
        let header_open = matches!(
            command.kind,
            ffi::CommandKind::OpenWithPassword
                | ffi::CommandKind::OpenNestedWithPassword
                | ffi::CommandKind::Preview
        );
        let empty_password = command.password.is_empty() || header_open;
        let (candidate, opening_password) = if header_open {
            let secret = match xdzip_runtime::extraction::Password::new(command.password) {
                Ok(value) => value,
                Err(_) => return admission(Err(service::Rejection::Invalid)),
            };
            (
                xdzip_runtime::creation::Password::new(String::new()),
                Some(secret),
            )
        } else {
            (
                xdzip_runtime::creation::Password::new(command.password),
                None,
            )
        };
        let password = if command.encrypt {
            match candidate {
                Ok(value) => Some(value),
                Err(_) => return admission(Err(Rejection::Invalid)),
            }
        } else {
            if !empty_password {
                return admission(Err(Rejection::Invalid));
            }
            None
        };
        use service::{Command, Rejection};
        let max_text = if command.kind == ffi::CommandKind::Discover {
            1024 * 1024
        } else if command.kind == ffi::CommandKind::Open {
            4096
        } else if command.kind == ffi::CommandKind::SaveArchiveComment {
            service::MAX_ARCHIVE_COMMENT_BYTES
        } else {
            1024
        };
        if command.inputs.len() > xdzip_codec_api::MAX_ENTRIES
            || command
                .inputs
                .iter()
                .any(|p| p.len() > 4096 || p.contains('\0'))
            || command.inputs.iter().map(String::len).sum::<usize>() > 4 * 1024 * 1024
            || command.path.len() > 4096
            || command.directory.len()
                > if matches!(
                    command.kind,
                    ffi::CommandKind::Hash | ffi::CommandKind::Recovery
                ) {
                    4096
                } else {
                    21
                }
            || command.text.len() > max_text
            || command.selected.len() > xdzip_codec_api::MAX_ENTRIES
            || command.sort > 12
            || command.selectors.len() > xdzip_codec_api::MAX_ENTRIES
            || command.selectors.iter().any(|s| s.len() > 96)
            || command
                .selectors
                .iter()
                .map(|s| s.len() + std::mem::size_of::<String>())
                .sum::<usize>()
                > 4 * 1024 * 1024
        {
            return admission(Err(Rejection::Invalid));
        }
        let target_identity = if command.target_identity.is_empty() {
            None
        } else if let Some(identity) = service::TargetIdentity::decode(&command.target_identity) {
            Some(identity)
        } else {
            return admission(Err(Rejection::Invalid));
        };
        let value = match command.kind {
            ffi::CommandKind::Recovery => Command::Recover {
                path: command.path,
                directory: command.directory,
                expected: command.text,
            },
            ffi::CommandKind::Discover => Command::Discover(xdzip_runtime::discovery::Request {
                session: command.session,
                options: command.text,
                selectors: command.selectors,
                output: command.path,
            }),
            ffi::CommandKind::Hash => Command::Hash(xdzip_runtime::hashing::Request {
                discover: command.all,
                session: (command.session != 0).then_some(command.session),
                inputs: command.inputs,
                selectors: command.selectors,
                algorithm: command.text,
                check: command.path,
                output: command.directory,
            }),
            ffi::CommandKind::Maintain => Command::Maintain {
                session: command.session,
                mode: command.conflict,
                path: command.path,
                proof: command.text,
                selected: command.selectors,
            },
            ffi::CommandKind::Compare if command.all => {
                let source = if command.offset == 0 {
                    None
                } else {
                    let Some(s) = source.filter(|s| !std::ptr::eq(*s, self)) else {
                        return admission(Err(Rejection::Invalid));
                    };
                    Some(s.0.copy_source(command.offset))
                };
                Command::CompareLocations {
                    session: command.session,
                    source,
                    local: !command.inputs.is_empty(),
                    roots: [
                        command.path,
                        command
                            .inputs
                            .into_iter()
                            .next()
                            .unwrap_or(command.directory),
                    ],
                    exact: command.exact,
                }
            }
            ffi::CommandKind::Compare => Command::Compare {
                session: command.session,
                path: command.path,
                exact: command.exact,
                text: command.exact,
                reverse: false,
            },
            ffi::CommandKind::DiagnoseVolumes => Command::DiagnoseVolumes(command.path),
            ffi::CommandKind::Inspect => Command::Inspect {
                session: command.session,
                entry: command.focus_entry,
            },
            ffi::CommandKind::CorrectName => Command::CorrectName {
                session: command.session,
            },
            ffi::CommandKind::Analyze => Command::Analyze {
                session: command.session,
            },
            ffi::CommandKind::ArchiveComment => Command::ArchiveComment {
                session: command.session,
            },
            ffi::CommandKind::SaveArchiveComment => Command::SaveArchiveComment {
                session: command.session,
                text: command.text,
            },
            ffi::CommandKind::ReplaceEntryText => Command::ReplaceEntryText {
                session: command.session,
                entry: command.offset,
                draft: command.path,
                external_digest: command.all.then_some(command.text),
                expected_source: target_identity,
            },
            ffi::CommandKind::ExportEntryContent => {
                if command.inputs.len() < 3 || command.selectors.len() + 2 != command.inputs.len() {
                    return admission(Err(Rejection::Invalid));
                }
                let Some(protected_ids) = command
                    .selectors
                    .iter()
                    .map(|identity| xdzip_io::FileIdentity::decode(identity))
                    .collect()
                else {
                    return admission(Err(Rejection::Invalid));
                };
                let mut inputs = command.inputs.into_iter();
                Command::ExportEntryContent {
                    session: command.session,
                    source: inputs.next().expect("checked input count"),
                    original: inputs.next().expect("checked input count"),
                    protected_paths: inputs.collect(),
                    protected_ids,
                    target: command.path,
                    overwrite: command.conflict == 3,
                }
            }
            ffi::CommandKind::FreezeSelection => Command::FreezeSelection {
                files_only: command.all,
                session: command.session,
                selectors: command.selectors,
            },
            ffi::CommandKind::Preview => Command::Preview {
                session: command.session,
                entry: command.offset,
                password: if command.all { opening_password } else { None },
                text_fallback: command.text_preview_fallback,
                mode: if command.extended_preview {
                    xdzip_runtime::preview::Mode::Extended
                } else {
                    xdzip_runtime::preview::Mode::Automatic
                },
            },
            ffi::CommandKind::PublishExport if command.all => Command::CopyLocal {
                paths: command.inputs,
                target: command.path,
            },
            ffi::CommandKind::PublishExport => Command::PublishExport {
                source: command.text,
                target: command.path,
            },
            ffi::CommandKind::Move | ffi::CommandKind::CopyEntries => {
                let Some(conflict) =
                    xdzip_runtime::extraction::ConflictPolicy::from_code(command.conflict)
                else {
                    return admission(Err(Rejection::Invalid));
                };
                let options = xdzip_runtime::updating::MoveOptions {
                    selected: command.selectors,
                    target: command.path,
                    directory: command.directory,
                    conflict,
                };
                if command.kind == ffi::CommandKind::CopyEntries {
                    let Some(source) = source.filter(|s| !std::ptr::eq(*s, self)) else {
                        return admission(Err(Rejection::Invalid));
                    };
                    Command::CopyEntries {
                        session: command.session,
                        source: source.0.copy_source(command.offset),
                        options,
                    }
                } else {
                    Command::Move {
                        session: command.session,
                        options,
                    }
                }
            }
            ffi::CommandKind::ChangePassword => Command::ChangePassword {
                session: command.session,
                password,
                headers: command.encrypt_headers,
                confirmed: command.all,
            },
            ffi::CommandKind::CreateEntry
            | ffi::CommandKind::RenameEntry
            | ffi::CommandKind::DeleteEntries => {
                use xdzip_runtime::updating::{EntryEdit, EntryEditOptions};
                let action = match command.kind {
                    ffi::CommandKind::CreateEntry => EntryEdit::Create {
                        name: command.text,
                        directory: command.all,
                    },
                    ffi::CommandKind::RenameEntry if !command.inputs.is_empty() => {
                        EntryEdit::Batch(command.inputs)
                    }
                    ffi::CommandKind::RenameEntry => EntryEdit::Rename(command.text),
                    _ if command.all => EntryEdit::SearchDelete,
                    _ => EntryEdit::Delete,
                };
                Command::EditEntries {
                    session: command.session,
                    options: EntryEditOptions {
                        selected: command.selectors,
                        directory: command.directory,
                        action,
                    },
                }
            }
            ffi::CommandKind::Update => {
                let Some(conflict) =
                    xdzip_runtime::extraction::ConflictPolicy::from_code(command.conflict)
                else {
                    return admission(Err(Rejection::Invalid));
                };
                Command::Update {
                    session: command.session,
                    options: xdzip_runtime::updating::Options {
                        inputs: command.inputs,
                        directory: command.directory,
                        conflict,
                    },
                }
            }
            ffi::CommandKind::Export | ffi::CommandKind::ExportManifest => {
                let options = xdzip_runtime::extraction::Options {
                    target: command.path,
                    all: false,
                    selected: command.selectors,
                    directory: command.directory,
                    create_folder: false,
                    shell_layout: 0,
                    conflict: xdzip_runtime::extraction::ConflictPolicy::Ask,
                    allow_high_ratio: false,
                };
                if command.kind == ffi::CommandKind::Export {
                    Command::Export {
                        session: command.session,
                        options,
                    }
                } else {
                    Command::ExportManifest {
                        session: command.session,
                        options,
                    }
                }
            }
            ffi::CommandKind::Volumes => {
                use xdzip_runtime::extraction::ConflictPolicy;
                use xdzip_runtime::updating::{EntryEdit, EntryEditOptions, Options, VolumeEdit};
                let session = command.session;
                let output = xdzip_runtime::creation::VolumeOutput {
                    target: command.path,
                    name: command.text,
                    volume_bytes: command.volume_bytes,
                    target_identity,
                };
                match command.volume_edit {
                    0 if command.inputs.is_empty() && command.all => {
                        Command::Volumes { session, output }
                    }
                    1 | 2 if command.all && command.selectors.is_empty() => Command::EditVolumes {
                        session,
                        output,
                        edit: VolumeEdit::Add(Options {
                            inputs: command.inputs,
                            directory: command.directory,
                            conflict: if command.volume_edit == 2 {
                                ConflictPolicy::Overwrite
                            } else {
                                ConflictPolicy::Ask
                            },
                        }),
                    },
                    3 if !command.all && command.inputs.is_empty() => Command::EditVolumes {
                        session,
                        output,
                        edit: VolumeEdit::Entries(EntryEditOptions {
                            directory: command.directory,
                            selected: command.selectors,
                            action: EntryEdit::Delete,
                        }),
                    },
                    _ => return admission(Err(Rejection::Invalid)),
                }
            }
            ffi::CommandKind::Check => Command::Check {
                session: command.session,
            },
            ffi::CommandKind::InspectInputs if command.session != 0 => Command::InspectAddition {
                session: command.session,
                options: xdzip_runtime::updating::Options {
                    inputs: command.inputs,
                    directory: command.directory,
                    conflict: xdzip_runtime::extraction::ConflictPolicy::Ask,
                },
            },
            ffi::CommandKind::InspectInputs => Command::InspectInputs(command.inputs),
            ffi::CommandKind::Create | ffi::CommandKind::Convert => {
                let Some(exclusions) = creation_exclusions(&command.exclusions).and_then(|rules| {
                    xdzip_runtime::creation::plan::reviewed(rules, &command.creation_plan)
                }) else {
                    return admission(Err(Rejection::Invalid));
                };
                let Some(conflict) =
                    xdzip_runtime::extraction::ConflictPolicy::from_code(command.conflict)
                else {
                    return admission(Err(Rejection::Invalid));
                };
                let output = xdzip_runtime::creation::Options {
                    inputs: command.inputs,
                    exclusions,
                    target: command.path,
                    name: command.text,
                    method: command.method,
                    level: command.level,
                    conflict,
                    sha256_manifest: command.sha256_manifest,
                    volume_bytes: command.volume_bytes,
                    solid: command.solid,
                    encrypt_headers: command.encrypt_headers,
                    password,
                };
                if command.kind == ffi::CommandKind::Convert {
                    Command::Convert {
                        session: command.session,
                        selection: xdzip_runtime::extraction::Options {
                            target: output.target.clone(),
                            all: command.all,
                            selected: command.selectors,
                            directory: command.directory,
                            create_folder: false,
                            shell_layout: 0,
                            conflict,
                            allow_high_ratio: command.allow_high_ratio,
                        },
                        output,
                        target_identity,
                    }
                } else {
                    Command::Create(output, target_identity)
                }
            }
            ffi::CommandKind::OpenNested | ffi::CommandKind::OpenNestedWithPassword => {
                Command::OpenNested {
                    entry: command.offset,
                    session: command.session,
                    path: command.path,
                    password: opening_password,
                }
            }
            ffi::CommandKind::ReturnNested => Command::ReturnNested {
                from: command.session,
                session: command.offset,
                directory: command.directory,
                sort: command.sort,
                generation: command.generation,
            },
            ffi::CommandKind::Open if !command.text.is_empty() => Command::OpenWithParent {
                path: command.path,
                parent: command.text,
            },
            ffi::CommandKind::Open => Command::OpenWithRecoveryHint(command.path),
            ffi::CommandKind::OpenWithPassword => Command::OpenWithPassword {
                path: command.path,
                password: opening_password.expect("header secret admitted"),
                encoding: (!command.text.is_empty()).then_some(command.text),
            },
            ffi::CommandKind::OpenWithFilenameEncoding => Command::OpenWithFilenameEncoding {
                path: command.path,
                encoding: command.text,
            },
            ffi::CommandKind::Browse => Command::Browse {
                remember: command.selectors,
                focus_entry: command.focus_entry,
                session: command.session,
                directory: command.directory,
                text: command.text,
                offset: command.offset,
                query: command.query,
                generation: command.generation,
                revision: command.revision,
                sort: command.sort,
            },
            ffi::CommandKind::Preflight => {
                let Some(selected) = command
                    .selected
                    .into_iter()
                    .map(|n| EntryId::try_from(n).ok())
                    .collect::<Option<Vec<_>>>()
                else {
                    return admission(Err(Rejection::Invalid));
                };
                Command::Preflight {
                    session: command.session,
                    selected,
                }
            }
            ffi::CommandKind::OpenEntry | ffi::CommandKind::OpenImage => Command::OpenEntry {
                image_sequence: (command.kind == ffi::CommandKind::OpenImage)
                    .then_some(command.all),
                session: command.session,
                entry: command.offset,
                cache: command.path,
                expected_source: target_identity,
            },
            ffi::CommandKind::RetryExtraction => Command::RetryExtraction {
                session: command.session,
                task: command.retry_task,
                target: command.path,
                target_identity,
            },
            ffi::CommandKind::Extract | ffi::CommandKind::PreviewOutput => {
                use xdzip_runtime::extraction::{OutputRules, WriteMode};
                let mode = match command.output_mode {
                    0 => WriteMode::All,
                    1 => WriteMode::Update,
                    2 => WriteMode::New,
                    _ => return admission(Err(Rejection::Invalid)),
                };
                let Ok(rules) =
                    OutputRules::parse(mode, command.strip, command.flat, &command.exclusions)
                        .and_then(|rules| rules.with_include_only(command.include_only))
                        .and_then(|rules| {
                            rules.with_review(
                                command.omitted_ids,
                                command.conditional,
                                command.directory_policy,
                                command.restricted_policy,
                            )
                        })
                else {
                    return admission(Err(Rejection::Invalid));
                };
                let Some(conflict) =
                    xdzip_runtime::extraction::ConflictPolicy::from_code(command.conflict)
                else {
                    return admission(Err(Rejection::Invalid));
                };
                // A preview may price the larger budget, but never enqueues a task.
                let preview = command.kind == ffi::CommandKind::PreviewOutput;
                let rules = if preview || command.large_extraction {
                    rules.with_large_zip()
                } else {
                    rules
                };
                let rules = if command.batches {
                    if preview || target_identity.is_none() {
                        return admission(Err(Rejection::Invalid));
                    }
                    rules.with_batches()
                } else {
                    rules
                };
                let rules = if command.reconcile {
                    if preview || command.large_extraction || target_identity.is_none() {
                        return admission(Err(Rejection::Invalid));
                    }
                    rules.with_reconciliation()
                } else {
                    rules
                };
                Command::Output {
                    preview,
                    rules,
                    session: command.session,
                    target_identity,
                    options: xdzip_runtime::extraction::Options {
                        target: command.path,
                        all: command.all,
                        selected: command.selectors,
                        directory: command.directory,
                        create_folder: command.create_folder,
                        shell_layout: command.shell_layout,
                        conflict,
                        allow_high_ratio: command.allow_high_ratio,
                    },
                }
            }
            ffi::CommandKind::CheckTarget => Command::CheckTarget {
                session: command.session,
                path: command.path,
                target_identity,
            },
            ffi::CommandKind::CloseSession => Command::CloseSession(command.session),
            ffi::CommandKind::Snapshot => Command::Snapshot,
            _ => return admission(Err(Rejection::Invalid)),
        };
        let selection = if command.input_selection_error {
            Err("source_changed")
        } else if !command.input_selection.is_empty() {
            let Some(selection) = command
                .input_selection
                .iter()
                .map(|item| xdzip_io::InputSelection::decode(item))
                .collect::<Option<Vec<_>>>()
            else {
                return admission(Err(Rejection::Invalid));
            };
            Ok(selection)
        } else {
            return admission(self.0.submit(value));
        };
        admission(self.0.submit_with_input_selection(value, selection))
    }
    /// Independent control acknowledgement; does not pretend cancellation has finished.
    pub fn cancel(&self, request_id: u64) -> ffi::Submission {
        admission(self.0.cancel(request_id))
    }
    /// Release a completed native consumer cache lease without deleting payloads.
    pub fn release_export(&self, task: u64) -> bool {
        self.0.release_export(task)
    }
    /// Pass pause intent directly to the owning task lane.
    pub fn set_task_paused(&self, task: u64, paused: bool) -> bool {
        self.0.set_task_paused(task, paused).is_ok()
    }
    /// Cancel a heavy task without queueing a normal command.
    pub fn cancel_task(&self, task: u64) -> bool {
        self.0.cancel_task(task).is_ok()
    }
    /// Resolve only a current conflict, with explicit overwrite policy.
    pub fn decide_task(&self, task: u64, prompt: u64, policy: u8, all: bool) -> bool {
        let Some(policy) = xdzip_runtime::extraction::ConflictPolicy::from_code(policy) else {
            return false;
        };
        self.0.decide_task(task, prompt, policy, all).is_ok()
    }
    /// Move a foreign-owned secret into zeroizing storage before any rejection.
    /// This uses the task's bounded control slot, never the command/event queues.
    pub fn respond_password(&self, task: u64, prompt: u64, password: String) -> bool {
        let Ok(password) = xdzip_runtime::extraction::Password::new(password) else {
            return false;
        };
        self.0.respond_password(task, prompt, password).is_ok()
    }
    /// Idempotently stop admission and request cooperative cancellation.
    pub fn shutdown(&self) -> u64 {
        self.0.shutdown()
    }
}
impl EventReceiver {
    fn stamp(&mut self, event: &mut ffi::Event) {
        if let Some(sequence) = self.sequence.checked_add(1) {
            self.sequence = sequence;
            event.sequence = sequence;
        } else {
            event.kind = ffi::EventKind::RuntimeFault;
        }
    }
    fn export_batch(&mut self) -> Vec<ffi::Row> {
        // Preserve the same 128-row transport bound used by archive pages. A
        // large directory never becomes one huge native mailbox allocation.
        let count = self.export_rows.len().min(128);
        self.export_rows
            .drain(..count)
            .map(|r| ffi::Row {
                id: String::new(),
                navigation_id: String::new(),
                physical: false,
                name: r.name,
                size: r.size,
                size_known: true,
                packed_size: 0,
                method: 0,
                modified_dos: 0,
                directory: r.directory,
                encrypted: false,
                warning: false,
                encryption_method: String::new(),
                crc: String::new(),
                attributes: String::new(),
                comment: String::new(),
            })
            .collect()
    }

    /// Block without polling, return an owned typed event or explicit end-of-stream.
    pub fn next_event(&mut self) -> ffi::Event {
        let mut event = empty_event();
        if !self.export_rows.is_empty() {
            event.request_id = self.export_request;
            event.kind = ffi::EventKind::ExportManifest;
            event.rows = self.export_batch();
            self.stamp(&mut event);
            return event;
        }
        let Some(value) = self.receiver.receive() else {
            return event;
        };
        self.stamp(&mut event);
        event.request_id = value.request;
        match value.payload {
            service::Payload::Preview(content) => {
                event.kind = ffi::EventKind::Preview;
                event.session = content.session;
                event.content_entry = content.entry;
                event.content_kind = content.kind;
                event.content = content.bytes;
            }
            // Headless commands are never submitted through this Qt adapter.
            service::Payload::Catalog { .. } | service::Payload::CatalogOpened { .. } => {
                event.kind = ffi::EventKind::Finished;
                event.error = "invalid_command".into();
            }
            service::Payload::Selected { selected, .. } => {
                event.kind = ffi::EventKind::Selected;
                event.selectors = selected;
            }
            service::Payload::ExportManifest(rows) => {
                event.kind = ffi::EventKind::ExportManifest;
                self.export_request = value.request;
                self.export_rows = rows.into();
                event.rows = self.export_batch();
            }
            service::Payload::Recovery(bytes) => {
                event.kind = ffi::EventKind::Recovery;
                event.content = bytes;
            }
            service::Payload::Discovery(bytes) => {
                event.kind = ffi::EventKind::Discover;
                event.content = bytes;
            }
            service::Payload::Hash(bytes) => {
                event.kind = ffi::EventKind::Hash;
                event.content = bytes;
            }
            service::Payload::Comparison(bytes) => {
                event.kind = ffi::EventKind::Comparison;
                event.content = bytes;
            }
            service::Payload::Analysis(bytes) => {
                event.kind = ffi::EventKind::Analysis;
                event.content = bytes;
            }
            service::Payload::ArchiveComment(comment) => {
                event.kind = ffi::EventKind::ArchiveComment;
                event.content_kind = if comment.unavailable {
                    2
                } else {
                    u8::from(comment.editable)
                };
                event.content = comment.text.into_bytes();
            }
            service::Payload::Page {
                session,
                offset,
                total,
                archive_total,
                summary,
                focus_row,
                selection,
                update_allowed,
                protection_mode,
                edit_restriction,
                format,
                folder_name,
                source_group,
                volume_name,
                suggested_name,
                key,
                rows,
                navigation,
                navigation_limited,
            } => {
                event.kind = ffi::EventKind::Page;
                event.session = session;
                event.offset = offset;
                event.total = total;
                event.archive_total = archive_total;
                if let Some(stats) = summary {
                    event.stream_bytes = stats.stream_bytes;
                    event.volume_edit_bytes = stats.volume_edit_bytes;
                    event.archive_size = stats.size.map(|n| n.to_string()).unwrap_or_default();
                    event.archive_packed = stats.packed.map(|n| n.to_string()).unwrap_or_default();
                    event.archive_ratio = stats.ratio_percent.unwrap_or(-1.0);
                }
                event.focus_row = focus_row;
                event.selection = selection;
                event.update_allowed = update_allowed;
                event.protection_mode = protection_mode;
                event.edit_restriction = edit_restriction;
                event.format = format.label().into();
                event.folder_name = folder_name;
                event.source_group = source_group;
                event.volume_name = volume_name;
                event.suggested_name = suggested_name;
                event.query = key.query.get();
                event.generation = key.generation.get();
                event.revision = key.revision.get();
                event.replace_directories = navigation.is_some();
                event.navigation_limited = navigation_limited;
                event.directories = navigation
                    .unwrap_or_default()
                    .into_iter()
                    .map(|node| ffi::Directory {
                        id: format!("d{}", node.id),
                        parent: if node.parent == 0 {
                            String::new()
                        } else {
                            format!("d{}", node.parent)
                        },
                        name: node.name,
                        path: node.path,
                        count: node.count,
                    })
                    .collect();
                event.rows = rows
                    .into_iter()
                    .map(|row| ffi::Row {
                        id: if row.id == 0 {
                            format!("d{}", row.navigation_id)
                        } else {
                            row.id.to_string()
                        },
                        navigation_id: if row.navigation_id == 0 {
                            String::new()
                        } else {
                            format!("d{}", row.navigation_id)
                        },
                        physical: row.id != 0,
                        name: row.name,
                        size: row.size,
                        size_known: row.size_known,
                        packed_size: row.packed_size,
                        method: row.method,
                        modified_dos: row.modified_dos,
                        directory: row.directory,
                        encrypted: row.encrypted,
                        warning: row.warning,
                        encryption_method: row.encryption_method,
                        crc: row.crc,
                        attributes: row.attributes,
                        comment: row.comment,
                    })
                    .collect();
            }
            service::Payload::OutputPlan(plan) => {
                event.kind = ffi::EventKind::Preflight;
                let insufficient = plan.insufficient();
                event.report = ffi::PreflightReport {
                    capacity: plan.capacity.into(),
                    batches: plan.batches,
                    largest: plan.largest,
                    demand: plan.declared,
                    default_file: xdzip_runtime::extraction::MAX_FILE_BYTES,
                    default_task: xdzip_runtime::extraction::MAX_TASK_BYTES,
                    large_file: xdzip_runtime::extraction::LARGE_FILE_BYTES,
                    large_task: xdzip_runtime::extraction::LARGE_TASK_BYTES,
                    target: plan.target,
                    entries: plan.entries,
                    conflicts: plan.conflicts,
                    blocked: plan.blocked,
                    insufficient,
                    declared_bytes: plan
                        .required
                        .map_or_else(|| "unknown".into(), |n| n.to_string()),
                    available: plan
                        .available
                        .map_or_else(|| "unknown".into(), |n| n.to_string()),
                    findings: plan
                        .metadata
                        .findings
                        .into_iter()
                        .map(|f| format!("{}:{}", f.entry.get(), f.reason))
                        .collect(),
                    finding_count: plan.metadata.finding_count as u64,
                    unicode_review: plan.metadata.unicode_review,
                    items: plan
                        .items
                        .into_iter()
                        .map(|item| ffi::PlannedPath {
                            id: item.id,
                            source: item.source,
                            path: item.path,
                            action: item.action.into(),
                            reason: item.reason.into(),
                            directory: item.directory,
                            conflict: item.conflict,
                        })
                        .collect(),
                };
            }
            service::Payload::Preflight(report) => {
                event.kind = ffi::EventKind::Preflight;
                event.report = ffi::PreflightReport {
                    entries: report.entries as u64,
                    declared_bytes: report
                        .declared_bytes
                        .map(|n| n.to_string())
                        .unwrap_or_else(|| "unknown".into()),
                    findings: report
                        .findings
                        .into_iter()
                        .map(|f| format!("{}:{}", f.entry.get(), f.reason))
                        .collect(),
                    finding_count: report.finding_count as u64,
                    unicode_review: report.unicode_review,
                    ..Default::default()
                };
            }
            service::Payload::Inputs(rows) => {
                event.kind = ffi::EventKind::Inputs;
                event.inputs = rows
                    .into_iter()
                    .map(|r| ffi::InputInfo {
                        selection: r.selection.map(|s| s.encode()).unwrap_or_default(),
                        existing: r.existing,
                        duplicate: r.duplicate,
                        directory_conflict: r.directory_conflict,
                        unavailable: r.unavailable,
                        known: r.known,
                        directory: r.directory,
                        bytes: r.bytes,
                    })
                    .collect();
            }
            service::Payload::ImageAccepted(id, pages) => {
                event.kind = ffi::EventKind::TaskAccepted;
                event.task.id = id;
                event.image_pages = pages
                    .into_iter()
                    .map(|page| ffi::ImagePage {
                        id: page.id,
                        path: page.path,
                        encrypted: page.encrypted,
                    })
                    .collect();
            }
            service::Payload::TaskAccepted(id) => {
                event.kind = ffi::EventKind::TaskAccepted;
                event.task.id = id;
            }
            service::Payload::TargetChecked(leftovers, identity) => {
                event.kind = ffi::EventKind::TargetChecked;
                event.total = leftovers;
                event.target_identity = identity.encode();
            }
            service::Payload::Task(task) => {
                event.kind = ffi::EventKind::TaskUpdate;
                event.task = task_snapshot(*task);
            }
            service::Payload::Snapshot(session) => {
                event.kind = ffi::EventKind::Snapshot;
                event.session = session;
            }
            service::Payload::Finished(error) => {
                event.kind = ffi::EventKind::Finished;
                event.error = error.into();
            }
            service::Payload::ShutdownReady => event.kind = ffi::EventKind::ShutdownReady,
            service::Payload::RuntimeFault => {
                event.kind = ffi::EventKind::RuntimeFault;
                event.error = "runtime_unavailable".into();
            }
        }
        event
    }
}

fn empty_event() -> ffi::Event {
    ffi::Event {
        kind: ffi::EventKind::End,
        sequence: 0,
        request_id: 0,
        session: 0,
        offset: 0,
        total: 0,
        archive_total: 0,
        stream_bytes: 0,
        volume_edit_bytes: 0,
        archive_size: String::new(),
        archive_packed: String::new(),
        archive_ratio: -1.0,
        focus_row: 0,
        selection: vec![],
        update_allowed: false,
        protection_mode: 0,
        edit_restriction: 4,
        format: String::new(),
        target_identity: String::new(),
        folder_name: String::new(),
        source_group: String::new(),
        volume_name: String::new(),
        suggested_name: String::new(),
        query: 0,
        generation: 0,
        revision: 0,
        rows: Vec::new(),
        inputs: Vec::new(),
        image_pages: Vec::new(),
        directories: Vec::new(),
        replace_directories: false,
        navigation_limited: false,
        content: Vec::new(),
        content_kind: 0,
        content_entry: 0,
        selectors: Vec::new(),
        error: String::new(),
        task: empty_task(),
        report: ffi::PreflightReport {
            entries: 0,
            declared_bytes: String::new(),
            findings: Vec::new(),
            finding_count: 0,
            unicode_review: false,
            ..Default::default()
        },
    }
}

fn empty_task() -> ffi::TaskSnapshot {
    ffi::TaskSnapshot {
        kind: String::new(),
        source: String::new(),
        format: String::new(),
        creating: false,
        total_known: false,
        can_pause: false,
        id: 0,
        session: 0,
        status: String::new(),
        target: String::new(),
        open_path: String::new(),
        open_sources: Vec::new(),
        open_identities: Vec::new(),
        replacement_entry: 0,
        replacement_identity: String::new(),
        current: String::new(),
        files: 0,
        declared_bytes: 0,
        decoded_bytes: 0,
        read_bytes: 0,
        physical_records: 0,
        batch_count: 0,
        batch_processed: 0,
        batch_index: 0,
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
        details: Vec::new(),
        retry_count: 0,
        omitted_details: 0,
        external_reader: false,
        output_parts: 0,
        prompt_id: 0,
        prompt_name: String::new(),
        existing_bytes: 0,
        incoming_bytes: 0,
        rename_path: String::new(),
        existing_modified: String::new(),
        incoming_modified_dos: 0,
        overwrite_allowed: false,
        password_prompt_id: 0,
        password_prompt_name: String::new(),
        password_retry: false,
    }
}
fn task_snapshot(s: xdzip_runtime::extraction::Snapshot) -> ffi::TaskSnapshot {
    let can_pause = s.can_pause();
    let retry_count = s.retry_count();
    let prompt = s.prompt;
    let password = s.password_prompt;
    ffi::TaskSnapshot {
        kind: s.kind.code().into(),
        source: s.source,
        format: s.format.into(),
        creating: s.creating,
        total_known: s.total_known,
        can_pause,
        id: s.id,
        session: s.session,
        status: s.status.code().into(),
        target: s.target,
        open_path: s.open_path,
        open_sources: s.open_sources,
        open_identities: s.open_identities,
        replacement_entry: s.replacement_entry,
        replacement_identity: s.replacement_identity,
        current: s.current,
        files: s.files,
        declared_bytes: s.declared_bytes,
        decoded_bytes: s.decoded_bytes,
        read_bytes: s.read_bytes,
        physical_records: s.physical_records,
        batch_count: s.batch_count,
        batch_processed: s.batch_processed,
        batch_index: s.batch_index,
        verified_records: s.verified_records,
        verified_files: s.verified_files,
        verified_bytes: s.verified_bytes,
        written_bytes: s.written_bytes,
        committed_bytes: s.committed_bytes,
        committed_files: s.committed_files,
        skipped_files: s.skipped_files,
        created_directories: s.created_directories,
        elapsed_ms: s.elapsed_ms,
        error: s.error,
        cleanup_warning: s.cleanup_warning,
        outcome_uncertain: s.outcome_uncertain,
        leftovers: s.leftovers,
        details: s
            .details
            .iter()
            .map(|d| ffi::TaskOutcome {
                name: d.name.clone(),
                original_name: d.original_name.clone().unwrap_or_default(),
                size: d.size,
                status: d.status.into(),
                error: d.error.into(),
            })
            .collect(),
        retry_count,
        omitted_details: s.omitted_details,
        external_reader: s.external_reader,
        output_parts: s.output_parts,
        prompt_id: prompt.as_ref().map_or(0, |p| p.id),
        prompt_name: prompt.as_ref().map_or(String::new(), |p| p.name.clone()),
        existing_bytes: prompt.as_ref().map_or(0, |p| p.existing_bytes),
        incoming_bytes: prompt.as_ref().map_or(0, |p| p.incoming_bytes),
        rename_path: prompt
            .as_ref()
            .map(|p| p.rename_path.clone())
            .unwrap_or_default(),
        existing_modified: prompt
            .as_ref()
            .and_then(|p| p.existing_modified)
            .map_or(String::new(), |n| n.to_string()),
        incoming_modified_dos: prompt.as_ref().map_or(0, |p| p.incoming_modified_dos),
        overwrite_allowed: prompt.as_ref().is_some_and(|p| p.overwrite_allowed),
        password_prompt_id: password.as_ref().map_or(0, |p| p.id),
        password_prompt_name: password.as_ref().map_or(String::new(), |p| p.name.clone()),
        password_retry: password.as_ref().is_some_and(|p| p.retry),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn creation_editor_uses_the_same_rules_for_validation_and_submission() {
        let rules = super::creation_exclusions("  *.tmp；cache/; **/test/?.txt; ").unwrap();
        assert!(rules.matches("dir/x.tmp", false));
        assert!(rules.matches("cache", true));
        assert!(rules.matches("test/例.txt", false));
        assert!(!super::valid_creation_exclusions("../private;*.tmp"));
        assert!(super::valid_creation_exclusions(""));
    }

    #[test]
    fn output_filter_validation_is_shared_with_presets() {
        assert!(valid_output_types("", false));
        assert!(valid_output_types("*.jpg, .Jpeg, png", true));
        assert!(!valid_output_types(" , ;", true));
        assert!(!valid_output_types("../bad", false));
    }

    #[test]
    fn mailbox_accounts_for_converted_metadata_and_task_detail_allocations() {
        let mut event = empty_event();
        let baseline = event_mailbox_bytes(&event);
        event.folder_name = String::with_capacity(101);
        event.task.open_path = String::with_capacity(211);
        event.task.details.push(ffi::TaskOutcome {
            name: String::from("result name"),
            original_name: String::from("source name"),
            size: 0,
            status: String::from("completed"),
            error: String::new(),
        });
        let detail = &event.task.details[0];
        assert_eq!(
            event_mailbox_bytes(&event) - baseline,
            event.folder_name.capacity()
                + event.task.open_path.capacity()
                + event.task.replacement_identity.capacity()
                + event.task.details.capacity() * std::mem::size_of::<ffi::TaskOutcome>()
                + detail.name.capacity()
                + detail.original_name.capacity()
                + detail.status.capacity()
        );
    }

    #[test]
    fn mailbox_accounts_for_entry_property_strings() {
        let mut event = empty_event();
        let baseline = event_mailbox_bytes(&event);
        event.rows.push(ffi::Row {
            id: String::new(),
            navigation_id: String::new(),
            physical: true,
            name: String::new(),
            size: 0,
            size_known: true,
            packed_size: 0,
            method: 0,
            modified_dos: 0,
            directory: false,
            encrypted: false,
            warning: false,
            encryption_method: String::with_capacity(17),
            crc: String::with_capacity(19),
            attributes: String::with_capacity(23),
            comment: String::with_capacity(65_535),
        });
        let row = &event.rows[0];
        assert_eq!(
            event_mailbox_bytes(&event) - baseline,
            event.rows.capacity() * std::mem::size_of::<ffi::Row>()
                + row.encryption_method.capacity()
                + row.crc.capacity()
                + row.attributes.capacity()
                + row.comment.capacity()
        );
    }

    #[test]
    fn check_command_delivers_read_only_kind_and_verified_counters() {
        fn submit(client: &CommandClient, make: impl Fn() -> ffi::Command) -> ffi::Submission {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
            loop {
                let request = client.submit(make());
                if request.status != ffi::Admission::Busy {
                    assert!(request.status == ffi::Admission::Accepted);
                    assert_ne!(request.request_id, 0);
                    return request;
                }
                // Startup and event delivery share the short state lock with admission.
                // Busy is retryable and must not consume a request identity.
                assert_eq!(request.request_id, 0);
                assert!(
                    std::time::Instant::now() < deadline,
                    "command admission remained Busy beyond the bounded retry window"
                );
                std::thread::yield_now();
            }
        }
        fn command(kind: ffi::CommandKind, session: u64, path: String) -> ffi::Command {
            ffi::Command {
                retry_task: 0,
                focus_entry: 0,
                kind,
                session,
                path,
                target_identity: String::new(),
                directory: String::new(),
                text: String::new(),
                offset: 0,
                query: 0,
                generation: 0,
                revision: 0,
                sort: 0,
                selected: Vec::new(),
                selectors: Vec::new(),
                inputs: Vec::new(),
                input_selection: Vec::new(),
                input_selection_error: false,
                method: 0,
                level: 0,
                exclusions: String::new(),
                omitted_ids: Vec::new(),
                conditional: 0,
                directory_policy: 0,
                restricted_policy: 0,
                include_only: false,
                creation_plan: String::new(),
                sha256_manifest: false,
                volume_bytes: 0,
                volume_edit: 0,
                solid: false,
                encrypt_headers: false,
                encrypt: false,
                password: String::new(),
                all: false,
                create_folder: false,
                shell_layout: 0,
                output_mode: 0,
                strip: 0,
                flat: false,
                conflict: 0,
                allow_high_ratio: false,
                extended_preview: false,
                text_preview_fallback: false,
                reconcile: false,
                exact: false,
                large_extraction: false,
                batches: false,
            }
        }
        let mut runtime = new_runtime().unwrap();
        let client = runtime.take_client().unwrap();
        let mut receiver = runtime.take_receiver().unwrap();
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/extract/stored.zip");
        let request = submit(&client, || {
            command(
                ffi::CommandKind::Open,
                0,
                path.to_string_lossy().into_owned(),
            )
        });
        let mut session = 0;
        loop {
            let event = receiver.next_event();
            if event.kind == ffi::EventKind::Page {
                session = event.session;
            }
            if event.kind == ffi::EventKind::Finished && event.request_id == request.request_id {
                assert!(event.error.is_empty());
                break;
            }
        }
        assert_ne!(session, 0);
        let request = submit(&client, || {
            command(ffi::CommandKind::Check, session, String::new())
        });
        let (mut accepted, mut finished, mut terminal) = (false, false, false);
        while !accepted || !finished || !terminal {
            let event = receiver.next_event();
            if event.kind == ffi::EventKind::TaskUpdate {
                assert_eq!(event.request_id, request.request_id);
                assert_eq!(event.task.session, session);
            }
            if event.kind == ffi::EventKind::TaskAccepted {
                accepted = true;
            }
            if event.kind == ffi::EventKind::Finished && event.request_id == request.request_id {
                assert!(event.error.is_empty());
                finished = true;
            }
            if event.kind == ffi::EventKind::TaskUpdate
                && matches!(
                    event.task.status.as_str(),
                    "succeeded" | "failed" | "cancelled"
                )
            {
                assert_eq!(event.task.status, "succeeded", "{}", event.task.error);
                assert_eq!(event.task.kind, "check");
                assert!(
                    !event.task.creating
                        && event.task.target.is_empty()
                        && event.task.open_path.is_empty()
                );
                assert_eq!(event.task.verified_files, 1);
                assert!(event.task.verified_bytes > 0 && event.task.read_bytes > 0);
                assert_eq!(event.task.written_bytes, 0);
                assert_eq!(event.task.committed_files, 0);
                terminal = true;
            }
        }
        client.shutdown();
        while receiver.next_event().kind != ffi::EventKind::ShutdownReady {}
        assert!(receiver.next_event().kind == ffi::EventKind::End);
    }
    #[test]
    fn metadata_summary_is_exact_above_64_bits_and_bounded() {
        assert_eq!(sum_declared_sizes(&[]), "0");
        assert_eq!(
            sum_declared_sizes(&[u64::MAX, u64::MAX]),
            "36893488147419103230"
        );
        assert!(sum_declared_sizes(&vec![0; xdzip_codec_api::MAX_ENTRIES + 1]).is_empty());
    }
    #[test]
    fn unique_handles_foreign_bounds_and_shutdown() {
        let mut runtime = new_runtime().unwrap();
        let client = runtime.take_client().unwrap();
        assert!(runtime.take_client().is_err());
        let mut receiver = runtime.take_receiver().unwrap();
        assert!(runtime.take_receiver().is_err());
        drop(runtime);
        let invalid = ffi::Command {
            output_mode: 0,
            strip: 0,
            flat: false,
            retry_task: 0,
            focus_entry: 0,
            query: 0,
            generation: 0,
            revision: 0,
            kind: ffi::CommandKind::Open,
            session: 0,
            path: "x".repeat(4097),
            target_identity: String::new(),
            directory: String::new(),
            text: String::new(),
            offset: 0,
            sort: 0,
            selected: Vec::new(),
            selectors: Vec::new(),
            inputs: Vec::new(),
            input_selection: Vec::new(),
            input_selection_error: false,
            method: 8,
            level: 6,
            sha256_manifest: false,
            volume_bytes: 0,
            volume_edit: 0,
            solid: false,
            exclusions: String::new(),
            omitted_ids: Vec::new(),
            conditional: 0,
            directory_policy: 0,
            restricted_policy: 0,
            include_only: false,
            creation_plan: String::new(),
            encrypt_headers: false,
            encrypt: false,
            password: String::new(),
            all: false,
            create_folder: false,
            shell_layout: 0,
            conflict: 0,
            allow_high_ratio: false,
            extended_preview: false,
            text_preview_fallback: false,
            reconcile: false,
            exact: false,
            large_extraction: false,
            batches: false,
        };
        assert!(client.submit(invalid).status == ffi::Admission::Invalid);
        assert!(!client.respond_password(0, 0, String::new()));
        assert!(!client.respond_password(1, 1, "x".repeat(1025)));
        let shutdown = client.shutdown();
        assert_eq!(shutdown, client.shutdown());
        assert!(!client.respond_password(1, 1, String::new()));
        let event = receiver.next_event();
        assert!(event.kind == ffi::EventKind::ShutdownReady);
        assert_eq!(event.request_id, shutdown);
        assert!(receiver.next_event().kind == ffi::EventKind::End);
    }
}
