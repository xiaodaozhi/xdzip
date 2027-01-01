//! Read-only projection shared with extraction. Nothing in a report is an output grant.
use super::{ConflictPolicy, Options, names, plan};
use crate::Archive;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use xdzip_codec_api::Cancellation;
use xdzip_domain::path::PortablePath;
use xdzip_io::{ExtractionTarget, Grant, OutputError};

/// Selection of ordinary destination files.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum WriteMode {
    /// Apply the normal conflict policy.
    #[default]
    All,
    /// Replace only existing files.
    Update,
    /// Write only absent files.
    New,
}

/// Additional rules for interactive and command-line extraction.
#[derive(Clone, Debug, Default)]
pub struct OutputRules {
    /// Destination existence filter.
    pub mode: WriteMode,
    /// Number of leading directory components to omit.
    pub strip: u8,
    /// Keep ordinary basenames only.
    pub flat: bool,
    /// Case-insensitive filename suffixes without the leading dot.
    types: BTreeSet<String>,
    include_only: bool,
    large_zip: bool,
    pub(super) batches: bool,
    pub(super) reconcile: bool,
    omitted: BTreeSet<u64>,
    pub(super) conflicts: ConflictRules,
}
/// Choices for one extraction, independent of answers to interactive prompts.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct ConflictRules {
    pub files: Conditional,
    directories: Option<ConflictPolicy>,
    restricted: Option<ConflictPolicy>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Conditional {
    #[default]
    None,
    Content,
    Newer,
}

impl ConflictRules {
    pub fn directory(self, initial: ConflictPolicy) -> ConflictPolicy {
        self.directories.unwrap_or(initial)
    }
    pub fn skip_restricted(self) -> bool {
        self.restricted == Some(ConflictPolicy::Skip)
    }
    pub fn restricted(self, initial: ConflictPolicy) -> ConflictPolicy {
        self.restricted.unwrap_or(initial)
    }
    pub fn custom(self) -> bool {
        self.files != Conditional::None || self.directories.is_some() || self.restricted.is_some()
    }
}

impl OutputRules {
    /// Per-request physical IDs are never names or saved preset data. Restricted
    /// conflicts may stop or rename, never replace a directory or protected file.
    pub fn with_review(
        mut self,
        omitted: Vec<u64>,
        files: u8,
        directories: u8,
        restricted: u8,
    ) -> Result<Self, &'static str> {
        if omitted.len() > 100_000 || omitted.contains(&0) {
            return Err("invalid_options");
        }
        self.omitted = omitted.into_iter().collect();
        self.conflicts.files = match files {
            0 => Conditional::None,
            1 => Conditional::Content,
            2 => Conditional::Newer,
            _ => return Err("invalid_options"),
        };
        self.conflicts.directories = match directories {
            0 => None,
            1 => Some(ConflictPolicy::Ask), // merge only, never grants file replacement
            2 => Some(ConflictPolicy::Rename),
            _ => return Err("invalid_options"),
        };
        self.conflicts.restricted = match restricted {
            0 => None,
            1 => Some(ConflictPolicy::Skip),
            2 => Some(ConflictPolicy::Rename),
            _ => return Err("invalid_options"),
        };
        Ok(self)
    }
    pub(super) fn omits(&self, id: u64) -> bool {
        self.omitted.contains(&id)
    }
    /// Accept comma or whitespace separated extensions, with an optional dot.
    pub fn parse(
        mode: WriteMode,
        strip: u8,
        flat: bool,
        value: &str,
    ) -> Result<Self, &'static str> {
        if strip > 63 || flat && strip != 0 || value.len() > 4096 {
            return Err("invalid_options");
        }
        let mut types = BTreeSet::new();
        for word in value
            .split(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | '，' | '；'))
            .filter(|w| !w.is_empty())
        {
            let word = word
                .strip_prefix("*.")
                .or_else(|| word.strip_prefix('.'))
                .unwrap_or(word);
            if word.len() > 64
                || word.split('.').any(str::is_empty)
                || word.contains(['/', '\\', '*', '?', ':'])
                || word.chars().any(char::is_control)
            {
                return Err("invalid_options");
            }
            types.insert(word.to_lowercase());
            if types.len() > 128 {
                return Err("invalid_options");
            }
        }
        Ok(Self {
            mode,
            strip,
            flat,
            types,
            include_only: false,
            large_zip: false,
            batches: false,
            reconcile: false,
            omitted: BTreeSet::new(),
            conflicts: ConflictRules::default(),
        })
    }
    /// Explicit restart only. Compare existing output against verified decoded
    /// bytes. Never reuse an earlier overwrite decision.
    pub fn with_reconciliation(mut self) -> Self {
        self.reconcile = true;
        self
    }
    /// Restrict extraction to matching file extensions. An empty allowlist
    /// must never accidentally expand a saved selection to the full archive.
    pub fn with_include_only(mut self, enabled: bool) -> Result<Self, &'static str> {
        if enabled && self.types.is_empty() {
            return Err("invalid_options");
        }
        self.include_only = enabled;
        Ok(self)
    }
    /// Evaluate the bounded ZIP budget. Only a fresh, explicitly confirmed
    /// extraction may execute with this policy. Reports remain read-only.
    pub fn with_large_zip(mut self) -> Self {
        self.large_zip = true;
        self
    }
    /// Execute a reviewed disk-indexed selection under a single task budget.
    pub fn with_batches(mut self) -> Self {
        self.batches = true;
        self
    }
    pub(super) fn large(&self, format: xdzip_codec_api::Format) -> bool {
        self.large_zip && format == xdzip_codec_api::Format::Zip
    }
    pub(super) fn limits(&self, format: xdzip_codec_api::Format) -> (u64, u64) {
        if self.large(format) {
            (super::LARGE_FILE_BYTES, super::LARGE_TASK_BYTES)
        } else {
            (super::MAX_FILE_BYTES, super::MAX_TASK_BYTES)
        }
    }
    pub(crate) fn bytes(&self) -> usize {
        self.types.iter().map(|s| s.capacity() + 64).sum::<usize>() + self.omitted.len() * 64
    }
    pub(super) fn is_default(&self) -> bool {
        self.strip == 0
            && !self.flat
            && self.mode == WriteMode::All
            && self.types.is_empty()
            && self.omitted.is_empty()
            && !self.conflicts.custom()
    }
    pub(super) fn excludes(&self, path: &PortablePath, dir: bool) -> bool {
        if dir || self.types.is_empty() {
            return dir && self.include_only;
        }
        let leaf = path.parts().last().expect("nonempty path").to_lowercase();
        let matched = leaf
            .match_indices('.')
            .any(|(i, _)| self.types.contains(&leaf[i + 1..]));
        matched != self.include_only
    }
    pub(super) fn apply(&self, options: &mut Options) -> Result<(), &'static str> {
        if (self.conflicts.custom() && (self.mode != WriteMode::All || self.reconcile))
            || (self.conflicts.files != Conditional::None
                && options.conflict != ConflictPolicy::Ask)
            || self.strip > 63
            || self.large_zip && options.shell_layout != 0
            || self.flat && self.strip != 0
            || (!self.is_default() && options.shell_layout != 0)
        {
            return Err("invalid_options");
        }
        options.conflict = match self.mode {
            WriteMode::All => options.conflict,
            WriteMode::Update => ConflictPolicy::Overwrite,
            WriteMode::New => ConflictPolicy::Skip,
        };
        Ok(())
    }
}

/// A projected output, or a rejected/excluded source record.
#[derive(Debug)]
pub struct OutputItem {
    /// Stable physical entry, zero for an implicit parent.
    pub id: u64,
    /// Original display name.
    pub source: String,
    /// Projected relative name, empty when excluded or rejected.
    pub path: String,
    /// True for explicit and implicit directories.
    pub directory: bool,
    /// Expected operation, before any interactive conflict answer.
    pub action: &'static str,
    /// Stable explanation of a blocking condition, empty on ordinary outcomes.
    pub reason: &'static str,
    /// An existing or earlier projected name was occupied.
    pub conflict: bool,
}
/// Advisory metadata only. A later extraction reopens and checks every target.
#[derive(Debug, Default)]
pub struct OutputPlan {
    /// User-visible destination including any archive wrapper.
    pub target: String,
    /// Total physical entries in scope before filters.
    pub entries: u64,
    /// Sum of planned writes, or unknown. Replacements include full staging bytes.
    pub required: Option<u64>,
    /// Conservative decoded demand before conflict decisions, after path filters.
    pub declared: u64,
    /// Largest individual file in the projected selection.
    pub largest: u64,
    /// Number of extraction batches, zero for ordinary previews.
    pub batches: u64,
    /// Stable reason for the capacity notice, empty within the default limits.
    pub capacity: &'static str,
    /// Available bytes on the selected volume, when supported.
    pub available: Option<u64>,
    /// Number of conflicts before policy decisions.
    pub conflicts: u64,
    /// Count of blocked path and aggregate checks.
    pub blocked: u64,
    /// Records and implicit directories in execution order.
    pub items: Vec<OutputItem>,
    /// Original metadata findings for the selected records.
    pub metadata: xdzip_extract_plan::Report,
}
impl OutputPlan {
    pub(crate) fn bytes(&self) -> usize {
        self.items.capacity() * std::mem::size_of::<OutputItem>()
            + self
                .items
                .iter()
                .map(|r| r.source.capacity() + r.path.capacity())
                .sum::<usize>()
            + self.target.capacity()
            + self.metadata.findings.capacity() * 64
    }
    /// Space estimates exclude filesystem overhead and future changes.
    pub fn insufficient(&self) -> bool {
        matches!((self.required,self.available),(Some(n),Some(free)) if n>free)
    }
    fn push(&mut self, item: OutputItem, budget: &mut usize) -> Result<(), &'static str> {
        *budget += item.path.len() + item.source.len();
        if *budget > 12 * 1024 * 1024 || self.items.len() >= xdzip_codec_api::MAX_ENTRIES {
            return Err("resource_limit");
        }
        self.conflicts += u64::from(item.conflict);
        self.blocked += u64::from(!item.reason.is_empty());
        self.items.push(item);
        Ok(())
    }
}
pub(super) fn wrapper(
    name: &str,
    options: &Options,
    isolated: bool,
    smart_wrapper: bool,
) -> Result<Option<PortablePath>, &'static str> {
    if !(isolated || options.create_folder || smart_wrapper || options.shell_layout == 2) {
        return Ok(None);
    }
    let name = PortablePath::parse(name).filter(|p| p.parts().len() == 1);
    if isolated && name.is_none() {
        return Ok(PortablePath::parse("archive"));
    }
    name.map(Some).ok_or("unsafe_folder_name")
}

// Look up each component separately. Never probe below an absent directory,
// follow a link, or ask the ordinary extraction path to create a parent.
pub(super) fn include_file(
    target: &Grant,
    path: &PortablePath,
    mode: WriteMode,
) -> Result<bool, &'static str> {
    for end in 1..=path.parts().len() {
        let part =
            PortablePath::parse_extraction(&path.parts()[..end].join("/")).ok_or("unsafe_name")?;
        let Some(kind) = target.leaf_metadata(&part).map_err(OutputError::code)? else {
            return Ok(mode == WriteMode::New);
        };
        if end == path.parts().len() {
            if !(kind.is_file() || kind.is_dir()) {
                return Err("unsafe_target");
            }
            if kind.is_dir() && mode == WriteMode::Update {
                return Err("output_conflict");
            }
            return Ok(mode == WriteMode::Update);
        }
        if !kind.is_dir() {
            return Err("output_conflict");
        }
    }
    Err("unsafe_name")
}

#[derive(Clone, Copy, PartialEq)]
enum Slot {
    Empty,
    Directory,
    File,
    Protected,
}
struct View<'a> {
    target: Option<&'a Grant>,
    prefix: String,
    occupied: BTreeMap<String, Slot>,
    folders: BTreeMap<String, (String, bool)>,
    names: names::Names,
    cancel: &'a Cancellation,
    policy: ConflictPolicy,
    conflicts: ConflictRules,
    mode: WriteMode,
    folder_bytes: usize,
}
impl View<'_> {
    fn probe(&self, p: &PortablePath, on_disk: bool) -> Result<Slot, OutputError> {
        let key = p.display();
        if let Some(slot) = self.occupied.get(&key) {
            return Ok(*slot);
        }
        let Some(target) = self.target.filter(|_| on_disk) else {
            return Ok(Slot::Empty);
        };
        let path = names::child_path(&self.prefix, &key).map_err(|_| OutputError::Limit)?;
        match target.leaf_metadata(&path)? {
            None => Ok(Slot::Empty),
            Some(k) if k.is_dir() => Ok(Slot::Directory),
            Some(k) if k.is_file() => {
                let file = target
                    .inspect_file(&path)?
                    .ok_or(OutputError::TargetChanged)?;
                Ok(if file.source_protected || !target.allows_replacement() {
                    Slot::Protected
                } else {
                    Slot::File
                })
            }
            _ => Err(OutputError::UnsafeTarget),
        }
    }
    fn resolve(
        &self,
        original: &str,
        candidate: PortablePath,
        directory: bool,
        on_disk: bool,
    ) -> Result<(PortablePath, &'static str, bool), &'static str> {
        let free =
            |path: &PortablePath| Ok((self.probe(path, on_disk)? == Slot::Empty).then_some(()));
        let slot = if names::win32_rejects(&candidate) {
            Err(OutputError::NameRejected)
        } else {
            self.probe(&candidate, on_disk)
        };
        let slot = match slot {
            Err(OutputError::NameRejected) => {
                let (safe, ()) =
                    self.names
                        .sanitized(original, &candidate, directory, self.cancel, free)?;
                return Ok((safe, "rename", false));
            }
            other => other.map_err(OutputError::code)?,
        };
        if slot == Slot::Empty {
            return Ok((
                candidate,
                if self.mode == WriteMode::Update {
                    "skip"
                } else {
                    "create"
                },
                false,
            ));
        }
        if self.mode == WriteMode::New && !directory {
            return Ok((candidate, "skip", true));
        }
        let same_type = directory == (slot == Slot::Directory);
        let restricted = !same_type || slot == Slot::Protected;
        let policy = if restricted {
            if self.conflicts.restricted == Some(ConflictPolicy::Skip) {
                return Ok((candidate, "skip", true));
            }
            self.conflicts.restricted(self.policy)
        } else if directory {
            self.conflicts.directory(self.policy)
        } else {
            self.policy
        };
        if !same_type && policy == ConflictPolicy::Overwrite {
            return Err("output_conflict");
        }
        if !same_type || policy == ConflictPolicy::Rename {
            let (next, ()) =
                self.names
                    .available(original, &candidate, directory, 1, self.cancel, free)?;
            return Ok((next, "rename", true));
        }
        let action = if directory {
            "merge"
        } else {
            match policy {
                ConflictPolicy::Ask if !restricted && self.conflicts.files != Conditional::None => {
                    "compare"
                }
                ConflictPolicy::Ask => "ask",
                ConflictPolicy::Skip => "skip",
                ConflictPolicy::Overwrite if slot == Slot::Protected => {
                    return Err("protected_source");
                }
                ConflictPolicy::Overwrite => "overwrite",
                ConflictPolicy::Rename => unreachable!(),
            }
        };
        Ok((candidate, action, true))
    }
    fn add(
        &mut self,
        p: &PortablePath,
        item: &mut OutputItem,
        report: &mut OutputPlan,
        budget: &mut usize,
    ) -> Result<(), &'static str> {
        let mut parent = String::new();
        let mut on_disk = self.target.is_some();
        let mut original = String::new();
        for (n, part) in p.parts().iter().enumerate() {
            self.cancel.check().map_err(|_| "cancelled")?;
            let last = n + 1 == p.parts().len();
            let directory = !last || item.directory;
            if n > 0 {
                original.push('/');
            }
            original.push_str(part);
            if directory && let Some((resolved, real)) = self.folders.get(&original) {
                parent = resolved.clone();
                on_disk = *real;
                if last {
                    item.action = "merge";
                    item.path = parent.clone();
                }
                continue;
            }
            let candidate = names::child_path(&parent, part)?;
            let (resolved, action, conflict) =
                self.resolve(&original, candidate, directory, on_disk)?;
            parent = resolved.display();
            if action == "skip" && directory {
                item.action = "skip";
                item.conflict = conflict;
                item.path = p.display();
                return Ok(());
            }
            if directory {
                on_disk &= action == "merge";
                self.folder_bytes += original.len() + parent.len();
                if self.folder_bytes > 8 * 1024 * 1024 {
                    return Err("resource_limit");
                }
                self.folders
                    .insert(original.clone(), (parent.clone(), on_disk));
            }
            if action != "skip" {
                self.occupied.insert(
                    parent.clone(),
                    if directory {
                        Slot::Directory
                    } else {
                        Slot::File
                    },
                );
            }
            if last {
                item.action = action;
                item.path = parent.clone();
                item.conflict = conflict;
            } else {
                report.push(
                    OutputItem {
                        id: 0,
                        source: original.clone(),
                        path: parent.clone(),
                        directory: true,
                        action,
                        reason: "",
                        conflict,
                    },
                    budget,
                )?;
            }
        }
        Ok(())
    }
}
impl Archive {
    /// Inspect a live session and its current destination, without decoding
    /// payloads, making a workspace or persisting a writable plan.
    pub fn output_plan(
        &self,
        mut options: Options,
        rules: &OutputRules,
        identity: Option<xdzip_io::FileIdentity>,
        cancel: &Cancellation,
    ) -> Result<OutputPlan, &'static str> {
        rules.apply(&mut options)?;
        if options.shell_layout != 0 || !options.bounded() {
            return Err("invalid_options");
        }
        self.source.validate().map_err(|_| "source_changed")?;
        if self.disk.is_some() {
            options.selected = self.resolve_query_selectors(&options.selected, cancel)?;
            return match self.task_view(&options.selected, options.all, &options.directory, cancel)
            {
                Err("resource_limit") if self.format == xdzip_codec_api::Format::Zip => {
                    super::batch::Batches::prepare(self, &options, rules, cancel)?
                        .review(self, &options, identity, cancel)
                }
                view => view?.output_plan(options, rules, identity, cancel),
            };
        }
        let (base, indices) = plan::selected(self, &options, cancel)?;
        let mut report = OutputPlan {
            entries: indices.len() as u64,
            required: Some(0),
            ..Default::default()
        };
        let mut planned = Vec::new();
        let mut budget = 0;
        let mut demand = plan::Demand::default();
        let mut ids = Vec::new();
        let item_for = |index: usize| {
            let e = &self.rows[index];
            OutputItem {
                id: e.id.get(),
                source: e.display_name.clone(),
                path: String::new(),
                directory: e.directory,
                action: "blocked",
                reason: "",
                conflict: false,
            }
        };
        for index in indices {
            cancel.check().map_err(|_| "cancelled")?;
            let entry = &self.rows[index];
            let mut item = item_for(index);
            match plan::project(entry, base, &options, rules, &mut demand) {
                Ok(Some(path)) => {
                    ids.push(entry.id);
                    planned.push(plan::Planned {
                        index,
                        path,
                        link_target: None,
                    });
                    continue;
                }
                Ok(None) => item.action = "excluded",
                Err(reason) => {
                    ids.push(entry.id);
                    item.reason = reason;
                    if !entry.size_known || matches!(reason, "file_quota" | "task_quota") {
                        report.required = None;
                    }
                }
            }
            report.push(item, &mut budget)?;
        }
        if !ids.is_empty() {
            report.metadata =
                xdzip_extract_plan::inspect(&self.rows, &ids, cancel).map_err(|e| match e {
                    xdzip_codec_api::ScanError::Cancelled => "cancelled",
                    _ => "resource_limit",
                })?;
        }
        let total = plan::check_total(self, &options, demand.total);
        let layout = plan::review_names(&mut planned, &self.rows, false, cancel);
        for result in [total, layout] {
            match result {
                Err("cancelled") => return Err("cancelled"),
                Err("resource_limit") => return Err("resource_limit"),
                Err(reason) => report.push(
                    OutputItem {
                        id: 0,
                        source: String::new(),
                        path: String::new(),
                        directory: false,
                        action: "blocked",
                        reason,
                        conflict: false,
                    },
                    &mut budget,
                )?,
                Ok(()) => {}
            }
        }
        let source_ids = self.source.identities().map_err(|_| "source_changed")?;
        let mut base = Path::new(&options.target);
        while std::fs::symlink_metadata(base)
            .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
        {
            if identity.is_some() {
                return Err("target_changed");
            }
            let part = base
                .file_name()
                .and_then(|s| s.to_str())
                .ok_or("unsafe_target")?;
            PortablePath::parse(part).ok_or("unsafe_target")?;
            base = base.parent().ok_or("unsafe_target")?;
        }
        let target = ExtractionTarget::inspect(base, &source_ids).map_err(OutputError::code)?;
        target
            .require_identity(identity)
            .map_err(OutputError::code)?;
        report.available = target.available_bytes();
        let has_links = planned.iter().any(|p| self.rows[p.index].link);
        let folder = wrapper(
            self.source.name(),
            &options,
            target.needs_isolated_folder(has_links),
            false,
        )?;
        let (prefix, root) = if base == Path::new(&options.target) {
            target
                .preview_folder(folder.as_ref(), false, || cancel.check().is_err())
                .map_err(OutputError::code)?
        } else {
            (folder.map(|p| p.display()).unwrap_or_default(), None)
        };
        report.target = if prefix.is_empty() {
            options.target.clone()
        } else {
            Path::new(&options.target)
                .join(&prefix)
                .to_string_lossy()
                .into_owned()
        };
        let mut view = View {
            target: root,
            prefix,
            occupied: BTreeMap::new(),
            folders: BTreeMap::new(),
            names: names::Names::from_entries(&planned, cancel)?,
            cancel,
            mode: rules.mode,
            policy: options.conflict,
            conflicts: rules.conflicts,
            folder_bytes: 0,
        };
        planned.sort_by_key(|p| self.rows[p.index].link);
        for p in planned {
            cancel.check().map_err(|_| "cancelled")?;
            let entry = &self.rows[p.index];
            let mut item = item_for(p.index);
            if let Err(reason) = view.add(&p.path, &mut item, &mut report, &mut budget) {
                if matches!(reason, "resource_limit" | "cancelled" | "target_changed") {
                    return Err(reason);
                }
                item.reason = reason;
                item.path = p.path.display();
                item.conflict = matches!(reason, "output_conflict" | "protected_source");
            }
            if !entry.directory && !matches!(item.action, "blocked" | "skip") {
                report.required = report
                    .required
                    .and_then(|bytes| bytes.checked_add(entry.size));
            }
            report.push(item, &mut budget)?;
        }
        report.declared = demand.total;
        report.largest = demand.largest;
        if demand.exceeds_default() {
            report.capacity = if !rules.large(self.format) || has_links {
                "unsupported"
            } else if demand.total > super::LARGE_TASK_BYTES
                || demand.largest > super::LARGE_FILE_BYTES
            {
                "limit"
            } else if report.blocked != 0 || report.required.is_none() {
                "blocked"
            } else {
                match plan::check_space(demand.total, report.available) {
                    Ok(()) => "confirm",
                    Err(code) => code,
                }
            };
        }
        report.items.shrink_to_fit();
        self.source.validate().map_err(|_| "source_changed")?;
        target.validate().map_err(OutputError::code)?;
        cancel.check().map_err(|_| "cancelled")?;
        Ok(report)
    }
}
