//! Frozen, bounded, no-follow input trees. Only the host sees filesystem paths.
use crate::{FileIdentity, FileVersion};
use cap_fs_ext::{DirExt, FollowSymlinks, OpenOptionsFollowExt};
use cap_std::fs::{Dir, OpenOptions};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::SystemTime;
use unicode_normalization::UnicodeNormalization;
use xdzip_domain::path::{archive_components, components};
use xdzip_domain::pattern::{Exclusions, ProjectRules};

/// Stable source failures; paths and OS error text never enter task diagnostics.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InputError {
    /// An admitted source cannot be read.
    Io,
    /// A frozen source or directory identity changed.
    Changed,
    /// A link, reparse point or special object was encountered.
    Unsafe,
    /// A name is not valid under the portable path policy.
    Name,
    /// Several inputs claim the same archive name under the scan policy.
    Collision,
    /// A source admission budget was exceeded.
    Limit,
    /// Every selected input was removed by the archive input filters.
    Empty,
    /// A selected project rules file could not be parsed or opened.
    Rules,
    /// Cooperative cancellation was observed.
    Cancelled,
}
impl InputError {
    /// Runtime diagnostic code.
    pub fn code(self) -> &'static str {
        match self {
            Self::Io => "source_io",
            Self::Changed => "source_changed",
            Self::Unsafe => "unsafe_input",
            Self::Name => "unsafe_name",
            Self::Collision => "input_collision",
            Self::Limit => "resource_limit",
            Self::Empty => "empty_input",
            Self::Rules => "invalid_rules",
            Self::Cancelled => "cancelled",
        }
    }
}
/// Immutable format-visible information; no ambient filesystem authority.
#[derive(Clone, Debug)]
pub struct InputEntry {
    /// The archive-relative name, without a trailing directory slash.
    pub name: String,
    /// Explicit directory, including empty directories.
    pub directory: bool,
    /// Frozen ordinary-file bytes, zero for directories.
    pub size: u64,
    /// Source time, used for ZIP timestamp fields.
    pub modified: SystemTime,
    root: usize,
    relative: PathBuf,
    version: FileVersion,
}
struct Root {
    dir: Dir,
    path: PathBuf,
    identity: FileIdentity,
}
#[derive(Clone, Debug, Eq, PartialEq)]
struct Child {
    name: String,
    directory: bool,
    identity: FileIdentity,
}
struct Directory {
    root: usize,
    relative: PathBuf,
    identity: FileIdentity,
    children: Vec<Child>,
}
#[derive(Clone, Copy, Eq, PartialEq)]
enum ScanPolicy {
    Portable,
    ArchiveUpdate,
    NamedArchive,
}

#[derive(Default)]
struct Review {
    bytes: usize,
    items: BTreeMap<String, String>,
}
impl Review {
    fn add(&mut self, path: String, reason: String) -> Result<(), InputError> {
        self.bytes += path.len() + reason.len();
        if self.bytes > 16 * 1024 * 1024 || self.items.len() >= 100_000 {
            return Err(InputError::Limit);
        }
        self.items.insert(path, reason);
        Ok(())
    }
}

struct LocalRules {
    text: String,
    parsed: ProjectRules,
}

fn load_rules(dir: &Dir, name: &str, required: bool) -> Result<Option<String>, InputError> {
    match dir.symlink_metadata(name) {
        Err(e) if !required && e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Ok(m) if m.is_file() && m.len() <= 65536 => {
            #[cfg(windows)]
            {
                use cap_std::fs::MetadataExt;
                if m.file_attributes() & 0x400 != 0 {
                    return Err(InputError::Unsafe);
                }
            }
        }
        _ => return Err(InputError::Rules),
    }
    let mut text = String::new();
    file(dir, Path::new(name))?
        .take(65537)
        .read_to_string(&mut text)
        .map_err(|_| InputError::Rules)?;
    if text.len() > 65536 {
        return Err(InputError::Rules);
    }
    Ok(Some(text))
}

/// Host-owned source authority and frozen directory topology. It retains only root handles.
pub struct InputTree {
    roots: Vec<Root>,
    entries: Vec<InputEntry>,
    directories: Vec<Directory>,
    directory_index: BTreeMap<(usize, PathBuf), usize>,
    excluded: Vec<(PathBuf, FileIdentity)>,
    names: BTreeSet<String>,
    overlapping: BTreeMap<PathBuf, Vec<Child>>,
    name_bytes: usize,
    total_bytes: u64,
    visited: usize,
    policy: ScanPolicy,
    rules: Exclusions,
    review: Review,
    project: BTreeMap<String, LocalRules>,
    rule_bytes: usize,
    protected_selections: HashSet<FileIdentity>,
}
fn id(dir: &Dir) -> Result<FileIdentity, InputError> {
    FileIdentity::read(&dir.try_clone().map_err(|_| InputError::Io)?.into_std_file())
        .map_err(|_| InputError::Io)
}
fn check(stop: &dyn Fn() -> bool) -> Result<(), InputError> {
    if stop() {
        Err(InputError::Cancelled)
    } else {
        Ok(())
    }
}
// Resolve parent aliases (not the selected leaf) so /var and /private/var
// identify the same exclusions on macOS. Leaf links remain visible to nofollow.
fn parent_resolved(path: &Path) -> Result<PathBuf, InputError> {
    let parent = path.parent().ok_or(InputError::Unsafe)?;
    let leaf = path.file_name().ok_or(InputError::Unsafe)?;
    Ok(parent
        .canonicalize()
        .map_err(|_| InputError::Io)?
        .join(leaf))
}
fn file(dir: &Dir, name: &Path) -> Result<File, InputError> {
    let m = dir
        .symlink_metadata(name)
        .map_err(|_| InputError::Changed)?;
    if !m.is_file() || m.file_type().is_symlink() {
        return Err(InputError::Unsafe);
    }
    let mut options = OpenOptions::new();
    options.read(true).follow(FollowSymlinks::No);
    #[cfg(unix)]
    {
        use cap_std::fs::OpenOptionsExt;
        // A regular-file-to-FIFO race must not block the worker before classification.
        options.custom_flags(rustix::fs::OFlags::NONBLOCK.bits() as i32);
    }
    let f = dir
        .open_with(name, &options)
        .map_err(|_| InputError::Changed)?
        .into_std();
    if !f.metadata().map_err(|_| InputError::Io)?.is_file() {
        return Err(InputError::Unsafe);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if f.metadata().map_err(|_| InputError::Io)?.file_attributes() & 0x400 != 0 {
            return Err(InputError::Unsafe);
        }
    }
    Ok(f)
}

/// An explicitly selected directory for reading manifest members. Each component
/// is resolved relative to a held directory without following links.
pub struct ManifestRoot(Dir);
impl ManifestRoot {
    /// Bind the root independently of untrusted manifest names.
    pub fn open(path: &Path) -> Result<Self, InputError> {
        crate::target::open_selected_directory(path)
            .map(Self)
            .map_err(|_| InputError::Unsafe)
    }
    /// Only absence is reported as missing. Unsafe or unreadable paths fail closed.
    pub fn member(
        &self,
        path: &xdzip_domain::path::PortablePath,
    ) -> Result<Option<InputReader>, InputError> {
        let (leaf, parts) = path.parts().split_last().ok_or(InputError::Name)?;
        let mut dir = self.0.try_clone().map_err(|_| InputError::Io)?;
        for part in parts {
            dir = match dir.open_dir_nofollow(part) {
                Ok(next) => next,
                Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
                Err(_) => return Err(InputError::Unsafe),
            };
        }
        if dir
            .symlink_metadata(leaf)
            .is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
        {
            return Ok(None);
        }
        let file = file(&dir, Path::new(leaf))?;
        let expected = FileVersion::read(&file).map_err(|_| InputError::Io)?;
        Ok(Some(InputReader {
            file,
            expected,
            read: 0,
        }))
    }
}

/// Identity of a selected input and its parent before a task can be queued.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InputSelection {
    parent: FileIdentity,
    leaf: Option<FileIdentity>,
}

/// Nonrecursive metadata for a selected archive input. A covered child is
/// still bound to its original identity when the host scans the whole tree.
pub struct InspectedInput {
    /// Parent aliases are resolved, but the selected leaf is never followed.
    pub path: PathBuf,
    /// True for a selected directory.
    pub directory: bool,
    /// Ordinary file length, zero for directories.
    pub bytes: u64,
    /// Identity receipt rechecked on task execution.
    pub selection: InputSelection,
}

impl InputSelection {
    /// A filtered metadata object has no selected leaf to publish.
    pub fn identity(&self) -> Option<FileIdentity> {
        self.leaf
    }

    /// Capture selected roots within the archive command's existing path budgets.
    pub fn capture_paths(paths: &[String]) -> Result<Vec<Self>, InputError> {
        if paths.is_empty()
            || paths.len() > 100_000
            || paths
                .iter()
                .any(|p| p.len() > 4096 || !Path::new(p).is_absolute())
            || paths.iter().map(String::len).sum::<usize>() > 4 * 1024 * 1024
        {
            return Err(InputError::Limit);
        }
        paths
            .iter()
            .map(|path| Self::capture(Path::new(path)))
            .collect()
    }

    /// Capture the selected object without following a leaf link or walking a tree.
    pub fn capture(path: &Path) -> Result<Self, InputError> {
        Ok(Self::inspect(path)?.selection)
    }

    /// Inspect one selected root with the same no-follow checks as admission.
    pub fn inspect(path: &Path) -> Result<InspectedInput, InputError> {
        let path = parent_resolved(path)?;
        let name = path.file_name().ok_or(InputError::Unsafe)?;
        let parent = Dir::open_ambient_dir(
            path.parent().ok_or(InputError::Unsafe)?,
            cap_std::ambient_authority(),
        )
        .map_err(|_| InputError::Io)?;
        let metadata = parent.symlink_metadata(name).map_err(|_| InputError::Io)?;
        if metadata.file_type().is_symlink() || (!metadata.is_dir() && !metadata.is_file()) {
            return Err(InputError::Unsafe);
        }
        #[cfg(windows)]
        {
            use cap_std::fs::MetadataExt;
            if metadata.file_attributes() & 0x400 != 0 {
                return Err(InputError::Unsafe);
            }
        }
        let leaf = if InputTree::ignores_metadata(ScanPolicy::NamedArchive, name, metadata.is_dir())
        {
            None
        } else {
            Some(input_identity(&parent, name, metadata.is_dir())?)
        };
        Ok(InspectedInput {
            path,
            directory: metadata.is_dir(),
            bytes: if metadata.is_file() {
                metadata.len()
            } else {
                0
            },
            selection: Self {
                parent: id(&parent)?,
                leaf,
            },
        })
    }

    /// Carry the selection through the desktop command queue.
    pub fn encode(self) -> String {
        format!(
            "{}/{}",
            self.parent.encode(),
            self.leaf.map(FileIdentity::encode).unwrap_or_default()
        )
    }

    /// Decode an opaque selection receipt. The scan still reopens and checks it.
    pub fn decode(text: &str) -> Option<Self> {
        let (parent, leaf) = text.split_once('/')?;
        Some(Self {
            parent: FileIdentity::decode(parent)?,
            leaf: if leaf.is_empty() {
                None
            } else {
                Some(FileIdentity::decode(leaf)?)
            },
        })
    }
}

fn input_identity(
    parent: &Dir,
    name: &std::ffi::OsStr,
    directory: bool,
) -> Result<FileIdentity, InputError> {
    if directory {
        id(&parent
            .open_dir_nofollow(name)
            .map_err(|_| InputError::Changed)?)
    } else {
        FileIdentity::read(&file(parent, Path::new(name))?).map_err(|_| InputError::Io)
    }
}

impl InputTree {
    /// Freeze selected inputs, excluding only explicitly identity-bound private workspaces.
    /// Ordinary output candidates remain inputs; publication protects their identities.
    pub fn scan(
        paths: &[PathBuf],
        excluded: Vec<(PathBuf, FileIdentity)>,
        stop: &dyn Fn() -> bool,
    ) -> Result<Self, InputError> {
        Self::scan_with_policy(
            paths,
            None,
            excluded,
            stop,
            ScanPolicy::Portable,
            Exclusions::default(),
        )
    }
    /// Freeze portable archive inputs, excluding macOS metadata.
    /// Existing archives and ordinary file publication use the unfiltered scan.
    pub fn scan_for_archive(
        paths: &[PathBuf],
        excluded: Vec<(PathBuf, FileIdentity)>,
        stop: &dyn Fn() -> bool,
    ) -> Result<Self, InputError> {
        Self::scan_with_policy(
            paths,
            None,
            excluded,
            stop,
            ScanPolicy::ArchiveUpdate,
            Exclusions::default(),
        )
    }
    /// Freeze inputs to a named archive, preserving original member names.
    pub fn scan_for_named_archive(
        paths: &[PathBuf],
        excluded: Vec<(PathBuf, FileIdentity)>,
        stop: &dyn Fn() -> bool,
    ) -> Result<Self, InputError> {
        Self::scan_with_policy(
            paths,
            None,
            excluded,
            stop,
            ScanPolicy::NamedArchive,
            Exclusions::default(),
        )
    }
    /// Recheck the confirmation-time input identities while building the archive tree.
    pub fn scan_selected_for_archive(
        paths: &[PathBuf],
        selection: Option<&[InputSelection]>,
        excluded: Vec<(PathBuf, FileIdentity)>,
        stop: &dyn Fn() -> bool,
        named: bool,
        rules: Exclusions,
    ) -> Result<Self, InputError> {
        let policy = if named {
            ScanPolicy::NamedArchive
        } else {
            ScanPolicy::ArchiveUpdate
        };
        Self::scan_with_policy(paths, selection, excluded, stop, policy, rules)
    }
    fn scan_with_policy(
        paths: &[PathBuf],
        selection: Option<&[InputSelection]>,
        excluded: Vec<(PathBuf, FileIdentity)>,
        stop: &dyn Fn() -> bool,
        policy: ScanPolicy,
        rules: Exclusions,
    ) -> Result<Self, InputError> {
        if !rules.project.is_empty()
            && (rules.project.len() > 255
                || rules.project.contains(['/', '\\', ':', '\0'])
                || matches!(rules.project.as_str(), "." | "..")
                || rules.project.ends_with([' ', '.']))
        {
            return Err(InputError::Rules);
        }
        if paths.is_empty() || paths.len() > 100_000 {
            return Err(InputError::Limit);
        }
        if selection.is_some_and(|selection| selection.len() != paths.len()) {
            return Err(InputError::Changed);
        }
        let excluded = excluded
            .into_iter()
            .map(|(path, identity)| Ok((parent_resolved(&path)?, identity)))
            .collect::<Result<Vec<_>, InputError>>()?;
        let mut selected = BTreeMap::new();
        for (index, p) in paths.iter().enumerate() {
            check(stop)?;
            if !p.is_absolute() {
                return Err(InputError::Unsafe);
            }
            let p = parent_resolved(p)?;
            let name = p.file_name().ok_or(InputError::Unsafe)?;
            let parent = Dir::open_ambient_dir(
                p.parent().ok_or(InputError::Unsafe)?,
                cap_std::ambient_authority(),
            )
            .map_err(|_| InputError::Io)?;
            let m = parent.symlink_metadata(name).map_err(|_| InputError::Io)?;
            if m.file_type().is_symlink() || (!m.is_file() && !m.is_dir()) {
                return Err(InputError::Unsafe);
            }
            #[cfg(windows)]
            {
                use cap_std::fs::MetadataExt;
                if m.file_attributes() & 0x400 != 0 {
                    return Err(InputError::Unsafe);
                }
            }
            if excluded.iter().any(|(e, _)| e == &p) {
                return Err(InputError::Unsafe);
            }
            let expected = selection.map(|selection| selection[index]);
            if let Some(expected) = expected
                && id(&parent)? != expected.parent
            {
                return Err(InputError::Changed);
            }
            if Self::ignores_metadata(policy, name, m.is_dir()) {
                if expected.is_some_and(|expected| expected.leaf.is_some()) {
                    return Err(InputError::Changed);
                }
                // Retain it for overlapping input selection without opening an ignored object.
                selected.insert(p, (m.is_dir(), None));
                continue;
            }
            // Bind the first admitted object, before the sorted traversal can reopen it.
            let identity = input_identity(&parent, name, m.is_dir())?;
            if expected.is_some_and(|expected| expected.leaf != Some(identity)) {
                return Err(InputError::Changed);
            }
            if m.is_dir() && excluded.iter().any(|(_, expected)| *expected == identity) {
                return Err(InputError::Unsafe);
            }
            let admitted = (m.is_dir(), Some(identity));
            if selected
                .insert(p, admitted)
                .is_some_and(|old| old != admitted)
            {
                return Err(InputError::Changed);
            }
        }
        let mut tree = Self {
            roots: vec![],
            entries: vec![],
            directories: vec![],
            directory_index: BTreeMap::new(),
            excluded,
            names: BTreeSet::new(),
            overlapping: BTreeMap::new(),
            name_bytes: 0,
            total_bytes: 0,
            visited: 0,
            policy,
            rules,
            review: Review::default(),
            project: BTreeMap::new(),
            rule_bytes: 0,
            protected_selections: HashSet::new(),
        };
        let mut top_level = Vec::new();
        for (path, &(directory, identity)) in &selected {
            check(stop)?;
            let Some(identity) = identity else {
                if tree.rules.review && !path.ancestors().skip(1).any(|p| selected.contains_key(p))
                {
                    tree.review.add(
                        path.file_name()
                            .ok_or(InputError::Name)?
                            .to_string_lossy()
                            .into_owned(),
                        "metadata".into(),
                    )?;
                }
                continue;
            };
            let mut selected_root = path.as_path();
            let mut filtered = false;
            let mut filtered_on_walk = false;
            for ancestor in path.ancestors().skip(1) {
                filtered_on_walk |= ancestor
                    .file_name()
                    .is_some_and(|name| Self::ignores_metadata(policy, name, true))
                    || tree
                        .excluded
                        .iter()
                        .any(|(excluded, _)| excluded == ancestor);
                if let Some(&(true, ancestor_identity)) = selected.get(ancestor) {
                    selected_root = ancestor;
                    filtered = filtered_on_walk || ancestor_identity.is_none();
                }
            }
            // Use the same archive path as the recursive walk. Selecting a child
            // separately must never reintroduce it below an excluded directory.
            if !tree.rules.is_empty() {
                let base = selected_root.parent().ok_or(InputError::Name)?;
                let relative = path.strip_prefix(base).map_err(|_| InputError::Name)?;
                if relative
                    .ancestors()
                    .take_while(|p| !p.as_os_str().is_empty())
                    .any(|p| {
                        p.to_str().is_some_and(|s| {
                            tree.rules.matches(
                                &s.replace(std::path::MAIN_SEPARATOR, "/"),
                                p != relative || directory,
                            )
                        })
                    })
                {
                    if tree.rules.review && selected_root == path {
                        let name = relative.to_str().ok_or(InputError::Name)?.to_owned();
                        let why = tree.rules.reason(&name, directory).unwrap_or_default();
                        tree.review.add(name, format!("manual:{why}"))?;
                    }
                    tree.protected_selections.insert(identity);
                    continue;
                }
            }
            if selected_root != path {
                if !filtered {
                    let name = path
                        .file_name()
                        .and_then(|name| name.to_str())
                        .ok_or(InputError::Name)?
                        .to_owned();
                    tree.overlapping
                        .entry(path.parent().ok_or(InputError::Unsafe)?.into())
                        .or_default()
                        .push(Child {
                            name,
                            directory,
                            identity,
                        });
                }
            } else {
                top_level.push((path, directory, identity));
            }
        }
        let mut root_ids = BTreeMap::new();
        for (path, directory, identity) in top_level {
            check(stop)?;
            let parent = path.parent().ok_or(InputError::Unsafe)?;
            let root = if let Some(index) = root_ids.get(parent) {
                *index
            } else {
                if tree.roots.len() >= 128 {
                    return Err(InputError::Limit);
                }
                let dir = Dir::open_ambient_dir(parent, cap_std::ambient_authority())
                    .map_err(|_| InputError::Io)?;
                let identity = id(&dir)?;
                let index = tree.roots.len();
                tree.roots.push(Root {
                    dir,
                    identity,
                    path: parent.into(),
                });
                root_ids.insert(parent.to_owned(), index);
                index
            };
            let name = path
                .file_name()
                .and_then(|s| s.to_str())
                .ok_or(InputError::Name)?
                .to_owned();
            let relative = PathBuf::from(&name);
            tree.visit(root, relative, name, directory, identity, stop)?;
        }
        // A project rule may prune an ancestor before the walk reaches
        // another selection. Only accept a missing parent if that rule matches.
        for (parent, children) in std::mem::take(&mut tree.overlapping) {
            check(stop)?;
            if tree.project.is_empty()
                || !tree.roots.iter().any(|root| {
                    parent.strip_prefix(&root.path).is_ok_and(|relative| {
                        relative.ancestors().any(|p| {
                            p.to_str().is_some_and(|s| {
                                tree.project_reason(
                                    &s.replace(std::path::MAIN_SEPARATOR, "/"),
                                    true,
                                )
                                .is_some()
                            })
                        })
                    })
                })
            {
                return Err(InputError::Changed);
            }
            tree.protected_selections
                .extend(children.into_iter().map(|child| child.identity));
        }
        if tree.entries.is_empty() && !tree.rules.review {
            return Err(InputError::Empty);
        }
        tree.validate(stop)?;
        Ok(tree)
    }
    /// Excluded subtrees appear once, without reading their descendants.
    pub fn omissions(&self) -> &BTreeMap<String, String> {
        &self.review.items
    }
    /// Stable source identities and rule contents for comparison with a reviewed plan.
    pub fn plan_inputs(&self) -> impl Iterator<Item = (&str, &str)> {
        self.project
            .iter()
            .map(|(key, item)| (key.as_str(), item.text.as_str()))
    }
    /// Native identity at the given entry index.
    pub fn plan_identity(&self, index: usize) -> FileIdentity {
        self.entries[index].version.identity
    }

    fn rule_file(&self, dir: &Dir, name: &str) -> Result<Option<String>, InputError> {
        let file = &self.rules.project;
        if file.is_empty() || (file != ".gitignore" && name.contains('/')) {
            return Ok(None);
        }
        load_rules(dir, file, file != ".gitignore")
    }
    fn project_reason(&self, path: &str, directory: bool) -> Option<String> {
        let mut prefix = path;
        while let Some((base, _)) = prefix.rsplit_once('/') {
            if let Some(rules) = self.project.get(base)
                && let Some((exclude, line)) =
                    rules.parsed.decision(&path[base.len() + 1..], directory)
            {
                return exclude.then(|| format!("{base}/{}:{line}", self.rules.project));
            }
            prefix = base;
        }
        None
    }
    /// Ordered, immutable format-visible records.
    pub fn entries(&self) -> &[InputEntry] {
        &self.entries
    }
    /// Exact total ordinary-file input bytes after scanning.
    pub fn total_bytes(&self) -> u64 {
        self.total_bytes
    }
    /// Whether a publication candidate has one of the frozen source identities.
    pub fn contains_identity(&self, identity: FileIdentity) -> bool {
        self.protected_selections.contains(&identity)
            || self.entries.iter().any(|e| e.version.identity == identity)
    }
    fn open_dir(&self, root: usize, relative: &Path) -> Result<Dir, InputError> {
        let mut dir = self.roots[root]
            .dir
            .try_clone()
            .map_err(|_| InputError::Io)?;
        let mut prefix = PathBuf::new();
        for part in relative.components() {
            prefix.push(part.as_os_str());
            dir = dir
                .open_dir_nofollow(part.as_os_str())
                .map_err(|_| InputError::Changed)?;
            if let Some(index) = self.directory_index.get(&(root, prefix.clone()))
                && id(&dir)? != self.directories[*index].identity
            {
                return Err(InputError::Changed);
            }
        }
        Ok(dir)
    }
    fn ignores_metadata(policy: ScanPolicy, name: &std::ffi::OsStr, directory: bool) -> bool {
        policy != ScanPolicy::Portable
            && ((!directory && name == ".DS_Store")
                || (directory && (name == "__MACOSX" || name == "_MACOSX")))
    }
    fn children(
        &self,
        root: usize,
        relative: &Path,
        dir: &Dir,
        stop: &dyn Fn() -> bool,
        mut review: Option<&mut Review>,
    ) -> Result<(Vec<Child>, bool, PathBuf), InputError> {
        let mut children = Vec::new();
        let mut filtered = false;
        let archive_dir = relative
            .to_str()
            .ok_or(InputError::Name)?
            .replace(std::path::MAIN_SEPARATOR, "/");
        let absolute = self.roots[root]
            .path
            .join(relative)
            .canonicalize()
            .map_err(|_| InputError::Changed)?;
        let resolved = Dir::open_ambient_dir(&absolute, cap_std::ambient_authority())
            .map_err(|_| InputError::Changed)?;
        if id(&resolved)? != id(dir)? || id(&self.open_dir(root, relative)?)? != id(dir)? {
            return Err(InputError::Changed);
        }
        for (index, item) in dir.entries().map_err(|_| InputError::Io)?.enumerate() {
            check(stop)?;
            if children.len() >= 100_000 || (!self.rules.is_empty() && index >= 100_000) {
                return Err(InputError::Limit);
            }
            let name = item.map_err(|_| InputError::Io)?.file_name();
            let absolute = absolute.join(&name);
            if let Some((_, expected)) = self.excluded.iter().find(|(p, _)| p == &absolute) {
                let excluded = dir
                    .open_dir_nofollow(&name)
                    .map_err(|_| InputError::Changed)?;
                if id(&excluded)? != *expected {
                    return Err(InputError::Changed);
                }
                continue;
            }
            let name = name.to_str().ok_or(InputError::Name)?.to_owned();
            let m = dir
                .symlink_metadata(&name)
                .map_err(|_| InputError::Changed)?;
            if m.file_type().is_symlink() || (!m.is_dir() && !m.is_file()) {
                return Err(InputError::Unsafe);
            }
            #[cfg(windows)]
            {
                use cap_std::fs::MetadataExt;
                if m.file_attributes() & 0x400 != 0 {
                    return Err(InputError::Unsafe);
                }
            }
            if !self.rules.is_empty()
                || Self::ignores_metadata(self.policy, std::ffi::OsStr::new(&name), m.is_dir())
            {
                let member = format!("{archive_dir}/{name}");
                let reason =
                    if Self::ignores_metadata(self.policy, std::ffi::OsStr::new(&name), m.is_dir())
                    {
                        Some("metadata".into())
                    } else if let Some(rule) = self.rules.reason(&member, m.is_dir()) {
                        Some(format!("manual:{rule}"))
                    } else if !self.project.is_empty() {
                        self.project_reason(&member, m.is_dir())
                    } else {
                        None
                    };
                if let Some(reason) = reason {
                    if let Some(report) = review.as_deref_mut() {
                        report.add(member, reason)?
                    }
                    filtered = true;
                    continue;
                }
            }
            let identity = if m.is_dir() {
                id(&dir
                    .open_dir_nofollow(&name)
                    .map_err(|_| InputError::Changed)?)?
            } else {
                FileIdentity::read(&file(dir, Path::new(&name))?).map_err(|_| InputError::Io)?
            };
            children.push(Child {
                name,
                directory: m.is_dir(),
                identity,
            });
        }
        children.sort_by(|a, b| a.name.cmp(&b.name));
        Ok((children, filtered, absolute))
    }
    fn visit(
        &mut self,
        root: usize,
        relative: PathBuf,
        name: String,
        directory: bool,
        expected: FileIdentity,
        stop: &dyn Fn() -> bool,
    ) -> Result<bool, InputError> {
        check(stop)?;
        if self.visited >= 100_000 {
            return Err(InputError::Limit);
        }
        self.visited += 1;
        let exact = self.policy == ScanPolicy::NamedArchive;
        let parse = if exact {
            archive_components
        } else {
            components
        };
        parse(name.as_bytes(), false).ok_or(InputError::Name)?;
        self.name_bytes = self
            .name_bytes
            .checked_add(name.len())
            .ok_or(InputError::Limit)?;
        if self.name_bytes > 16 * 1024 * 1024 {
            return Err(InputError::Limit);
        }
        let key = if exact {
            name.clone()
        } else {
            name.nfc().collect::<String>().to_lowercase()
        };
        if !self.names.insert(key.clone()) {
            return Err(InputError::Collision);
        }
        let parent = self.open_dir(root, relative.parent().ok_or(InputError::Name)?)?;
        let leaf = relative.file_name().ok_or(InputError::Name)?;
        let f = if directory {
            parent
                .open_dir_nofollow(leaf)
                .map_err(|_| InputError::Changed)?
                .into_std_file()
        } else {
            file(&parent, Path::new(leaf))?
        };
        let version = FileVersion::read(&f).map_err(|_| InputError::Io)?;
        if version.identity != expected {
            return Err(InputError::Changed);
        }
        let size = if directory { 0 } else { version.length };
        self.total_bytes = self
            .total_bytes
            .checked_add(size)
            .ok_or(InputError::Limit)?;
        if size > 8 * 1024 * 1024 * 1024 || self.total_bytes > 20 * 1024 * 1024 * 1024 {
            return Err(InputError::Limit);
        }
        let entry_index = self.entries.len();
        self.entries.push(InputEntry {
            name: name.clone(),
            directory,
            size,
            modified: version.modified,
            root,
            relative: relative.clone(),
            version,
        });
        if directory {
            let dir = self.open_dir(root, &relative)?;
            let identity = id(&dir)?;
            if identity != expected {
                return Err(InputError::Changed);
            }
            if let Some(text) = self.rule_file(&dir, &name)? {
                self.rule_bytes += text.len() + name.len();
                if self.rule_bytes > 1024 * 1024 || self.project.len() >= 4096 {
                    return Err(InputError::Limit);
                }
                let parsed = ProjectRules::parse(&text).ok_or(InputError::Rules)?;
                self.project
                    .insert(name.clone(), LocalRules { text, parsed });
            }
            let mut review = std::mem::take(&mut self.review);
            let (children, filtered, absolute) = self.children(
                root,
                &relative,
                &dir,
                stop,
                self.rules.review.then_some(&mut review),
            )?;
            self.review = review;

            if let Some(mut selected) = self.overlapping.remove(&absolute) {
                if !self.project.is_empty() {
                    // Filtering may remove a separately selected child. Preserve
                    // its overwrite protection without resurrecting it.
                    let mut kept = Vec::new();
                    for child in selected {
                        if self
                            .project_reason(&format!("{name}/{}", child.name), child.directory)
                            .is_some()
                        {
                            self.protected_selections.insert(child.identity);
                        } else {
                            kept.push(child);
                        }
                    }
                    selected = kept;
                }
                verify_selected_children(&dir, &children, selected, stop)?;
            }
            self.directory_index
                .insert((root, relative.clone()), self.directories.len());
            self.directories.push(Directory {
                root,
                relative: relative.clone(),
                identity,
                children: children.clone(),
            });
            // Keep truly empty directories. A directory made empty only by
            // input filtering is pruned, including its now-empty ancestors.
            let mut retained = children.is_empty() && !filtered;
            for child in children {
                retained |= self.visit(
                    root,
                    relative.join(&child.name),
                    format!("{name}/{}", child.name),
                    child.directory,
                    child.identity,
                    stop,
                )?;
            }
            if !retained {
                if self.rules.review {
                    self.review.add(name, "empty".into())?;
                }
                self.entries.truncate(entry_index);
                self.names.remove(&key);
                return Ok(false);
            }
        }
        Ok(true)
    }
    /// Recheck roots, directory membership and all file versions. No recursive rediscovery occurs.
    pub fn validate(&self, stop: &dyn Fn() -> bool) -> Result<(), InputError> {
        for root in &self.roots {
            check(stop)?;
            let current = Dir::open_ambient_dir(&root.path, cap_std::ambient_authority())
                .map_err(|_| InputError::Changed)?;
            if id(&current)? != root.identity {
                return Err(InputError::Changed);
            }
        }
        for node in &self.directories {
            check(stop)?;
            let dir = self.open_dir(node.root, &node.relative)?;
            let name = node
                .relative
                .to_str()
                .ok_or(InputError::Name)?
                .replace(std::path::MAIN_SEPARATOR, "/");
            if id(&dir)? != node.identity
                || self.rule_file(&dir, &name)?.as_deref()
                    != self.project.get(&name).map(|r| r.text.as_str())
                || self
                    .children(node.root, &node.relative, &dir, stop, None)?
                    .0
                    != node.children
            {
                return Err(InputError::Changed);
            }
        }
        for index in 0..self.entries.len() {
            if !self.entries[index].directory {
                check(stop)?;
                let _ = self.open(index)?;
            }
        }
        Ok(())
    }
    /// Open one frozen ordinary file, verifying every directory identity and leaf version.
    pub fn open(&self, index: usize) -> Result<InputReader, InputError> {
        let entry = self.entries.get(index).ok_or(InputError::Name)?;
        if entry.directory {
            return Err(InputError::Unsafe);
        }
        let parent = self.open_dir(entry.root, entry.relative.parent().ok_or(InputError::Name)?)?;
        let f = file(
            &parent,
            Path::new(entry.relative.file_name().ok_or(InputError::Name)?),
        )?;
        if FileVersion::read(&f).map_err(|_| InputError::Io)? != entry.version {
            return Err(InputError::Changed);
        }
        Ok(InputReader {
            file: f,
            expected: entry.version.clone(),
            read: 0,
        })
    }
}

fn verify_selected_children(
    dir: &Dir,
    children: &[Child],
    selected: Vec<Child>,
    stop: &dyn Fn() -> bool,
) -> Result<(), InputError> {
    let mut identities = None;
    for expected in selected {
        check(stop)?;
        if let Ok(index) = children.binary_search_by(|child| child.name.cmp(&expected.name)) {
            if children[index] != expected {
                return Err(InputError::Changed);
            }
            continue;
        }
        // Native lookup can admit an alternate spelling for a directory entry.
        // Confirm that spelling against the same parent and frozen walk.
        let listed = identities.get_or_insert_with(|| {
            children
                .iter()
                .map(|child| (child.directory, child.identity))
                .collect::<HashSet<_>>()
        });
        if !listed.contains(&(expected.directory, expected.identity)) {
            return Err(InputError::Changed);
        }
        let identity = if expected.directory {
            id(&dir
                .open_dir_nofollow(&expected.name)
                .map_err(|_| InputError::Changed)?)?
        } else {
            FileIdentity::read(&file(dir, Path::new(&expected.name))?)
                .map_err(|_| InputError::Io)?
        };
        if identity != expected.identity {
            return Err(InputError::Changed);
        }
    }
    Ok(())
}
/// Read-only stream that checks the frozen version on EOF.
pub struct InputReader {
    file: File,
    expected: FileVersion,
    read: u64,
}
#[cfg(windows)]
impl InputReader {
    /// Read the origin marker attached to the already verified input handle.
    pub fn origin_zone(&self) -> std::io::Result<Option<crate::OriginZone>> {
        crate::OriginZone::read(&self.file)
    }
}
impl InputReader {
    /// Read mode bits from the held POSIX source handle after version validation.
    /// Publication must still strip special and writable group/other bits.
    #[cfg(unix)]
    pub fn portable_mode(&self) -> Result<u32, InputError> {
        use std::os::unix::fs::PermissionsExt;
        if FileVersion::read(&self.file).map_err(|_| InputError::Changed)? != self.expected {
            return Err(InputError::Changed);
        }
        Ok(self
            .file
            .metadata()
            .map_err(|_| InputError::Io)?
            .permissions()
            .mode())
    }
}
impl Read for InputReader {
    fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
        let n = self.file.read(output)?;
        self.read += n as u64;
        if self.read > self.expected.length
            || (n == 0
                && !output.is_empty()
                && (self.read != self.expected.length
                    || FileVersion::read(&self.file)? != self.expected))
        {
            return Err(io::Error::other("source_changed"));
        }
        Ok(n)
    }
}
