#[cfg(target_os = "linux")]
use crate::linux_shared as unix_shared;
#[cfg(target_os = "macos")]
use crate::macos_shared as unix_shared;
use crate::{FileIdentity, FileVersion, OutputError, failure, private};
use cap_fs_ext::{DirExt, FollowSymlinks, OpenOptionsFollowExt, OpenOptionsMaybeDirExt};
use cap_std::fs::{Dir, DirBuilder, OpenOptions};
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use xdzip_domain::path::PortablePath;

#[path = "cache_inventory.rs"]
mod inventory;
pub use inventory::{CacheItem, inspect_cache};

/// User-selected directory object. Output paths are resolved only below its held handle.
pub struct Grant {
    dir: Dir,
    path: PathBuf,
    identity: FileIdentity,
    source: Arc<[FileIdentity]>,
    created_directories: Arc<AtomicU64>,
    parent_grant: Option<Arc<Grant>>,
    #[cfg(windows)]
    selected: Option<Arc<crate::windows_extraction::Selected>>,
    #[cfg(windows)]
    shared_target: Option<SharedTarget>,
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    unix_shared: Option<UnixShared>,
    _temporary_lock: Option<File>,
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
struct UnixShared {
    staging: Arc<unix_shared::StagingBase>,
    archive_update: bool,
}

#[cfg(windows)]
#[derive(Clone, Copy)]
enum SharedTarget {
    Creation,
    Extraction,
    Update,
}

/// The selected destination, before applying the requested archive layout.
pub struct ExtractionTarget {
    grant: Arc<Grant>,
}

impl ExtractionTarget {
    /// Bind the selected location and protect the supplied input identities.
    pub fn open(path: &Path, sources: &[FileIdentity]) -> Result<Self, OutputError> {
        Self::bind(path, sources, true)
    }
    /// Inspect an existing destination without a write-permission probe.
    pub fn inspect(path: &Path, sources: &[FileIdentity]) -> Result<Self, OutputError> {
        Self::bind(path, sources, false)
    }
    /// Recheck the selected directory after a potentially long enumeration.
    pub fn validate(&self) -> Result<(), OutputError> {
        self.grant.validate()
    }
    fn bind(path: &Path, sources: &[FileIdentity], _probe: bool) -> Result<Self, OutputError> {
        if sources.len() > 1024 {
            return Err(OutputError::UnsafeTarget);
        }
        let sources: Arc<[FileIdentity]> = Arc::from(sources);
        let grant = match Grant::authorize(path, Arc::clone(&sources)) {
            #[cfg(windows)]
            Err(OutputError::UnsafeTarget | OutputError::Io) => {
                Grant::selected_windows_target(path, sources, SharedTarget::Extraction)
            }
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            Err(error) if can_use_shared_target(&error) => {
                Grant::unix_shared(path, sources, false, _probe)
            }
            result => result,
        }?;
        Ok(Self { grant })
    }

    /// Identity of the selected directory, before choosing any child layout.
    pub fn identity(&self) -> FileIdentity {
        self.grant.identity()
    }

    /// Require the same directory that was checked for this request.
    pub fn require_identity(&self, expected: Option<FileIdentity>) -> Result<(), OutputError> {
        self.grant.require_identity(expected)
    }

    /// Available bytes on the selected output and staging volume.
    pub fn available_bytes(&self) -> Option<u64> {
        self.grant.available_bytes()
    }

    /// Inspect the wrapper without creating or claiming it. None represents a
    /// new subtree, whose children have no existing occupants.
    pub fn preview_folder(
        &self,
        folder: Option<&PortablePath>,
        unique: bool,
        cancelled: impl Fn() -> bool,
    ) -> Result<(String, Option<&Grant>), OutputError> {
        let Some(folder) = folder else {
            return Ok((String::new(), Some(&self.grant)));
        };
        let [base] = folder.parts() else {
            return Err(OutputError::UnsafeTarget);
        };
        for i in 0..10_000 {
            if cancelled() {
                return Err(OutputError::Cancelled);
            }
            let name = numbered_folder(base, i);
            let path = PortablePath::parse(&name).ok_or(OutputError::Limit)?;
            match self.grant.leaf_metadata(&path)? {
                None => return Ok((name, None)),
                Some(_) if unique || !self.grant.allows_replacement() => continue,
                Some(kind) if kind.is_dir() => {
                    self.grant.existing_directory(&path, None)?;
                    return Ok((name, Some(&self.grant)));
                }
                _ => return Err(OutputError::Conflict),
            }
        }
        Err(OutputError::Limit)
    }

    /// Count possible leftovers without creating a test workspace.
    pub fn leftover_count(&self) -> usize {
        self.grant.leftover_count()
    }

    /// Unix link publication needs a private directory for the complete link tree.
    pub fn needs_isolated_folder(&self, contains_links: bool) -> bool {
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        return contains_links && self.grant.unix_shared.is_some();
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        {
            let _ = contains_links;
            false
        }
    }

    /// A shared directory changes how we publish, never the requested layout.
    pub fn output(
        self,
        folder: Option<&PortablePath>,
        unique: bool,
        check_cancelled: impl Fn() -> bool,
    ) -> Result<Arc<Grant>, OutputError> {
        if check_cancelled() {
            return Err(OutputError::Cancelled);
        }
        match folder {
            None => Ok(self.grant),
            Some(name) if unique || !self.grant.allows_replacement() => {
                self.grant.reserve_subdirectory(name, check_cancelled)
            }
            Some(name) => self.grant.subdirectory(name),
        }
    }

    /// Create one explicitly requested missing CLI component using this parent.
    pub fn create_requested_child(self, name: &PortablePath) -> Result<Self, OutputError> {
        Ok(Self {
            grant: self.grant.create_subdirectory(name)?,
        })
    }
}

pub(crate) fn extraction_failure(error: io::Error) -> OutputError {
    match error.kind() {
        io::ErrorKind::PermissionDenied => OutputError::AccessDenied,
        io::ErrorKind::NotFound => OutputError::TargetMissing,
        _ => failure(error),
    }
}
struct Parent {
    dir: Dir,
    identities: Vec<FileIdentity>,
    // Keep every opened Windows ancestor pinned through pathname-based publication.
    #[cfg(windows)]
    _ancestors: Vec<Dir>,
}
impl Drop for Grant {
    fn drop(&mut self) {
        // Release a temporary lease before directory/parent handles are torn
        // down. Do not depend on platform-specific last-handle close ordering.
        if let Some(lease) = &self._temporary_lock {
            let _ = lease.unlock();
        }
    }
}
/// Current leaf fingerprint for one explicit overwrite decision.
#[derive(Clone, Debug)]
pub struct ExistingFile {
    /// Handle-based identity, length and mtime; never a content CAS guarantee.
    pub version: FileVersion,
    /// The selected archive itself can be renamed around, but cannot be overwritten.
    pub source_protected: bool,
    #[cfg(windows)]
    encrypted: bool,
}

/// Explicit authority to replace exactly one existing archive version. Ordinary
/// creation/extraction grants retain their independent source-protection policy.
pub struct ArchiveUpdate {
    grant: Arc<Grant>,
    path: PortablePath,
    expected: ExistingFile,
}
impl ArchiveUpdate {
    /// Available bytes on the selected output and staging volume.
    pub fn available_bytes(&self) -> Option<u64> {
        self.grant.available_bytes()
    }

    /// Bind an explicit edit intent to a single-link ordinary file. Windows local
    /// NTFS permits shared access while keeping staging private and checking identity.
    pub fn open(path: &Path, source: FileIdentity) -> Result<Self, OutputError> {
        let parent = path.parent().ok_or(OutputError::UnsafeTarget)?;
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or(OutputError::UnsafeTarget)?;
        let relative = PortablePath::parse(name).ok_or(OutputError::UnsafeTarget)?;
        if relative.parts().len() != 1 {
            return Err(OutputError::UnsafeTarget);
        }
        #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
        let grant = Grant::for_archive_update(parent)?;
        #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
        let grant = Grant::for_creation(parent)?;
        let expected = grant
            .existing(&relative)?
            .ok_or(OutputError::TargetChanged)?;
        #[cfg(windows)]
        if expected.encrypted {
            return Err(OutputError::UnsafeTarget);
        }
        if expected.version.identity != source {
            return Err(OutputError::TargetChanged);
        }
        Ok(Self {
            grant,
            path: relative,
            expected,
        })
    }
    /// Rename only this ordinary leaf within its authorized parent. Never copy,
    /// replace or follow a link. Unix rechecks immediately before exclusive rename,
    /// which has no source identity CAS against concurrent directory changes.
    pub fn rename_new(&self, leaf: &str) -> Result<(), OutputError> {
        let name = PortablePath::parse(leaf)
            .filter(|p| p.parts().len() == 1)
            .ok_or(OutputError::UnsafeTarget)?;
        self.grant.validate()?;
        if self.grant.existing(&name)?.is_some() {
            return Err(OutputError::Conflict);
        }
        let old = &self.path.parts()[0];
        if self
            .grant
            .existing(&self.path)?
            .is_none_or(|f| f.version != self.expected.version)
        {
            return Err(OutputError::TargetChanged);
        }
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        {
            unix_shared::rename(&self.grant.dir, old, &self.grant.dir, leaf, false).map_err(failure)
        }
        #[cfg(windows)]
        {
            use cap_std::fs::OpenOptionsExt;
            use windows_sys::Win32::Storage::FileSystem::{
                DELETE, FILE_READ_ATTRIBUTES, FILE_SHARE_READ, SYNCHRONIZE,
            };
            let mut options = OpenOptions::new();
            options
                .follow(FollowSymlinks::No)
                .access_mode(DELETE | FILE_READ_ATTRIBUTES | SYNCHRONIZE)
                .share_mode(FILE_SHARE_READ);
            let file = self
                .grant
                .dir
                .open_with(old, &options)
                .map_err(failure)?
                .into_std();
            if FileVersion::read(&file).map_err(failure)? != self.expected.version {
                return Err(OutputError::TargetChanged);
            }
            crate::windows_extraction::rename_new(&file, &directory_file(&self.grant.dir)?, leaf)
        }
        #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
        {
            Err(OutputError::Unsupported)
        }
    }
    /// Create a same-volume private workspace under this authorized parent.
    pub fn workspace(&self, task: u64) -> Result<Workspace, OutputError> {
        self.grant.allocate_workspace(task, cfg!(windows))
    }
    /// The one source version that this edit is authorized to replace.
    pub fn version(&self) -> &FileVersion {
        &self.expected.version
    }
    /// Publish only in the workspace attached to this capability and only over
    /// the original version. Failures never truncate or delete the old archive.
    pub fn commit(
        &self,
        workspace: &mut Workspace,
        stage: Stage,
    ) -> Result<CommitReceipt, OutputError> {
        if !Arc::ptr_eq(&workspace.grant, &self.grant) {
            return Err(OutputError::UnsafeTarget);
        }
        workspace.commit(stage, &self.path, Some(&self.expected))
    }
}
impl Grant {
    /// Read the user's available space. Failure is an unknown estimate, never zero.
    pub fn available_bytes(&self) -> Option<u64> {
        #[cfg(unix)]
        {
            let file = directory_file(&self.dir).ok()?;
            let info = rustix::fs::fstatvfs(file).ok()?;
            info.f_bavail.checked_mul(info.f_frsize)
        }
        #[cfg(windows)]
        {
            use std::os::windows::ffi::OsStrExt;
            let path: Vec<u16> = self
                .display_path()
                .as_os_str()
                .encode_wide()
                .chain([0])
                .collect();
            let mut value = 0;
            // SAFETY: the terminated UTF-16 buffer and output live through this
            // synchronous query. Both omitted counters are optional. Failure
            // leaves the estimate unknown and never authorizes publication.
            #[allow(unsafe_code)]
            let ok = unsafe {
                windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(
                    path.as_ptr(),
                    &mut value,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                )
            };
            (ok != 0).then_some(value)
        }
    }

    /// The identity bound to this target after opening and checking its actual object.
    pub fn identity(&self) -> FileIdentity {
        self.identity
    }

    /// Verify that the grant still denotes the previously selected directory.
    pub fn require_identity(&self, expected: Option<FileIdentity>) -> Result<(), OutputError> {
        if expected.is_some_and(|identity| identity != self.identity) {
            return Err(OutputError::TargetChanged);
        }
        Ok(())
    }

    /// Authorize an existing directory chosen by the host. Broadly writable or linked roots fail.
    pub fn open(path: &Path, source: FileIdentity) -> Result<Arc<Self>, OutputError> {
        Self::open_sources(path, &[source])
    }
    /// Protect every source volume against replacement through an output alias.
    pub fn open_sources(path: &Path, sources: &[FileIdentity]) -> Result<Arc<Self>, OutputError> {
        if sources.is_empty() || sources.len() > 1024 {
            return Err(OutputError::UnsafeTarget);
        }
        Self::authorize(path, Arc::from(sources))
    }
    /// Authorize a directory under the ordinary private-output policy.
    pub fn for_creation(path: &Path) -> Result<Arc<Self>, OutputError> {
        Self::authorize(path, Arc::from([]))
    }

    /// Authorize a user-selected directory for publishing new files. The
    /// caller must protect any frozen input identities. Shared Windows
    /// creation accepts only flat names.
    pub fn for_selected_creation(path: &Path) -> Result<Arc<Self>, OutputError> {
        Self::for_selected_creation_with_sources(path, &[])
    }

    /// Authorize a user-selected directory while protecting source identities
    /// that must never be published over.
    pub fn for_selected_creation_with_sources(
        path: &Path,
        sources: &[FileIdentity],
    ) -> Result<Arc<Self>, OutputError> {
        if sources.len() > 1024 {
            return Err(OutputError::UnsafeTarget);
        }
        let sources: Arc<[FileIdentity]> = Arc::from(sources);
        let grant = Self::authorize(path, Arc::clone(&sources));
        #[cfg(windows)]
        if matches!(grant, Err(OutputError::UnsafeTarget | OutputError::Io)) {
            return Self::selected_windows_target(path, sources, SharedTarget::Creation);
        }
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        return Self::selected_unix_target(grant, path, sources, false);
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        grant
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    fn for_archive_update(path: &Path) -> Result<Arc<Self>, OutputError> {
        Self::selected_unix_target(Self::for_creation(path), path, Arc::from([]), true)
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    fn selected_unix_target(
        grant: Result<Arc<Self>, OutputError>,
        path: &Path,
        sources: Arc<[FileIdentity]>,
        archive_update: bool,
    ) -> Result<Arc<Self>, OutputError> {
        match grant {
            Err(error) if can_use_shared_target(&error) => {
                Self::unix_shared(path, sources, archive_update, true)
            }
            result => result,
        }
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    fn unix_shared(
        path: &Path,
        source: Arc<[FileIdentity]>,
        archive_update: bool,
        _probe: bool,
    ) -> Result<Arc<Self>, OutputError> {
        let path = std::path::absolute(path).map_err(extraction_failure)?;
        let dir = unix_shared::open(&path).map_err(|error| match error.kind() {
            io::ErrorKind::NotFound | io::ErrorKind::PermissionDenied => extraction_failure(error),
            _ => OutputError::UnsafeTarget,
        })?;
        let file = directory_file(&dir)?;
        #[cfg(target_os = "macos")]
        unix_shared::check_target(&file)?;
        let staging = Arc::new(unix_shared::StagingBase::select(&path, &file, _probe)?);
        let grant = Arc::new(Self {
            identity: FileIdentity::read(&file).map_err(failure)?,
            dir,
            path,
            source,
            created_directories: Arc::new(AtomicU64::new(0)),
            parent_grant: None,
            unix_shared: Some(UnixShared {
                staging,
                archive_update,
            }),
            _temporary_lock: None,
        });
        grant.validate()?;
        Ok(grant)
    }

    #[cfg(windows)]
    fn selected_windows_target(
        path: &Path,
        source: Arc<[FileIdentity]>,
        purpose: SharedTarget,
    ) -> Result<Arc<Self>, OutputError> {
        let selected = crate::windows_extraction::Selected::open(path)?;
        let shared = match private::check(selected.file(), true) {
            Ok(()) => None,
            Err(OutputError::UnsafeTarget) => Some(purpose),
            Err(error) => return Err(error),
        };
        Self::from_selected(selected, source, shared)
    }
    fn authorize(path: &Path, source: Arc<[FileIdentity]>) -> Result<Arc<Self>, OutputError> {
        // Ignore syntactic trailing separators and "." before inspecting the leaf.
        let path: PathBuf = path.components().collect();
        let m = std::fs::symlink_metadata(&path).map_err(failure)?;
        if m.file_type().is_symlink() || !m.is_dir() {
            return Err(OutputError::UnsafeTarget);
        }
        let dir = open_selected_directory(&path).map_err(failure)?;
        let file = directory_file(&dir)?;
        private::check(&file, true)?;
        let identity = FileIdentity::read(&file).map_err(failure)?;
        let grant = Arc::new(Self {
            dir,
            path,
            identity,
            source,
            created_directories: Arc::new(AtomicU64::new(0)),
            parent_grant: None,
            #[cfg(windows)]
            selected: None,
            #[cfg(windows)]
            shared_target: None,
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            unix_shared: None,
            _temporary_lock: None,
        });
        grant.validate()?;
        Ok(grant)
    }
    #[cfg(windows)]
    fn for_archive_update(path: &Path) -> Result<Arc<Self>, OutputError> {
        let selected = match crate::windows_extraction::Selected::open(path) {
            Ok(selected) => selected,
            Err(OutputError::Unsupported) => return Self::for_creation(path),
            Err(error) => return Err(error),
        };
        Self::from_selected(selected, Arc::from([]), Some(SharedTarget::Update))
    }
    #[cfg(windows)]
    fn from_selected(
        selected: crate::windows_extraction::Selected,
        source: Arc<[FileIdentity]>,
        shared_target: Option<SharedTarget>,
    ) -> Result<Arc<Self>, OutputError> {
        let file = selected.file().try_clone().map_err(extraction_failure)?;
        Ok(Arc::new(Self {
            dir: Dir::from_std_file(file),
            path: selected.resolved().to_path_buf(),
            identity: selected.identity(),
            source,
            created_directories: Arc::new(AtomicU64::new(0)),
            parent_grant: None,
            selected: Some(Arc::new(selected)),
            shared_target,
            _temporary_lock: None,
        }))
    }
    /// Human-visible location only; codecs never receive this path.
    pub fn display_path(&self) -> &Path {
        &self.path
    }
    /// A new shared output can claim a free name without replacing a changed occupant.
    pub fn allows_replacement(&self) -> bool {
        #[cfg(windows)]
        if matches!(
            self.shared_target,
            Some(SharedTarget::Creation | SharedTarget::Extraction)
        ) {
            return false;
        }
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        if let Some(shared) = &self.unix_shared {
            return shared.archive_update;
        }
        true
    }
    fn roll_back_file(&self, name: &str, identity: FileIdentity) -> Result<(), OutputError> {
        self.validate()?;
        #[cfg(windows)]
        if matches!(self.shared_target, Some(SharedTarget::Creation)) {
            use cap_std::fs::OpenOptionsExt;
            use windows_sys::Win32::Storage::FileSystem::{
                DELETE, FILE_READ_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE,
            };

            let mut options = OpenOptions::new();
            options
                .follow(FollowSymlinks::No)
                .access_mode(DELETE | FILE_READ_ATTRIBUTES)
                .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE);
            let file = match self.dir.open_with(name, &options) {
                Ok(file) => file.into_std(),
                Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
                Err(error) => return Err(extraction_failure(error)),
            };
            if FileIdentity::read(&file).map_err(extraction_failure)? != identity {
                return Err(OutputError::TargetChanged);
            }
            return crate::windows_extraction::unlink_open_file(file);
        }
        remove_known(&self.dir, name, identity)
    }
    /// Check that the selected pathname still denotes the granted directory object.
    pub fn validate(&self) -> Result<(), OutputError> {
        if let Some(parent) = &self.parent_grant {
            parent.validate()?;
        }
        #[cfg(windows)]
        if let Some(selected) = &self.selected {
            selected.validate()?;
        }
        let m = std::fs::symlink_metadata(&self.path).map_err(|_| OutputError::TargetChanged)?;
        if m.file_type().is_symlink() || !m.is_dir() {
            return Err(OutputError::TargetChanged);
        }
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        let pending = if self.unix_shared.is_some() {
            unix_shared::open(&self.path)
        } else {
            open_selected_directory(&self.path)
        };
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        let pending = open_selected_directory(&self.path);
        let current = pending.map_err(|_| OutputError::TargetChanged)?;
        let file = directory_file(&current).map_err(|_| OutputError::TargetChanged)?;
        if FileIdentity::read(&file).map_err(|_| OutputError::TargetChanged)? != self.identity {
            return Err(OutputError::TargetChanged);
        }
        #[cfg(windows)]
        if self.shared_target.is_some() {
            return Ok(());
        }
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        if self.unix_shared.is_some() {
            #[cfg(target_os = "macos")]
            return unix_shared::check_target(&file);
            #[cfg(target_os = "linux")]
            return Ok(());
        }
        private::check(&file, true)
    }
    fn check_output_directory(&self, file: &File) -> Result<(), OutputError> {
        #[cfg(windows)]
        if matches!(self.shared_target, Some(SharedTarget::Extraction)) {
            return crate::windows_extraction::check_ordinary(file);
        }
        private::check(file, true)
    }
    fn mkdir(&self, dir: &Dir, leaf: &str) -> Result<Option<FileIdentity>, OutputError> {
        #[cfg(windows)]
        if matches!(self.shared_target, Some(SharedTarget::Extraction)) {
            let parent = directory_file(dir)?;
            let child = crate::windows_extraction::create_protected_directory(&parent, leaf)?;
            return FileIdentity::read(&child)
                .map(Some)
                .map_err(extraction_failure);
        }
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        if let Some(shared) = &self.unix_shared
            && FileIdentity::read(&directory_file(dir)?).map_err(failure)? == self.identity
        {
            let base = &shared.staging;
            base.validate()?;
            let temporary = random_name(".xdzip-directory-")?;
            base.dir
                .create_dir_with(&temporary, &private_builder())
                .map_err(extraction_failure)?;
            // Move a protected, empty directory onto the chosen volume's
            // public namespace without inheriting an ACL from that namespace.
            let result = (|| {
                let prepared = base.dir.open_dir_nofollow(&temporary).map_err(failure)?;
                let file = directory_file(&prepared)?;
                private::check_confidential(&file, true)?;
                let identity = FileIdentity::read(&file).map_err(failure)?;
                self.validate()?;
                unix_shared::rename(&base.dir, &temporary, dir, leaf, false)
                    .map_err(|error| crate::leaf_failure(error, leaf))?;
                Ok(Some(identity))
            })();
            if result.is_err() {
                base.dir
                    .remove_dir(&temporary)
                    .map_err(|_| OutputError::Cleanup)?;
            }
            return result;
        }
        dir.create_dir_with(leaf, &private_builder())
            .map(|()| None)
            .map_err(|error| crate::leaf_failure(error, leaf))
    }
    fn create_or_keep_directory(
        &self,
        dir: &Dir,
        leaf: &str,
    ) -> Result<Option<FileIdentity>, OutputError> {
        match self.mkdir(dir, leaf) {
            Ok(expected) => {
                self.created_directories.fetch_add(1, Ordering::Relaxed);
                Ok(expected)
            }
            Err(OutputError::Conflict) => Ok(None),
            Err(error) => Err(error),
        }
    }
    fn parent(&self, path: &PortablePath, create: bool) -> Result<Parent, OutputError> {
        self.validate()?;
        #[cfg(windows)]
        if matches!(
            self.shared_target,
            Some(SharedTarget::Creation | SharedTarget::Update)
        ) && path.parts().len() != 1
        {
            return Err(OutputError::UnsafeTarget);
        }
        let mut dir = self.dir.try_clone().map_err(failure)?;
        let mut identities = Vec::new();
        #[cfg(windows)]
        let mut ancestors = Vec::new();
        for part in &path.parts()[..path.parts().len() - 1] {
            let expected = if create {
                self.create_or_keep_directory(&dir, part)?
            } else {
                None
            };
            let next = dir.open_dir_nofollow(part).map_err(|e| {
                if e.kind() == io::ErrorKind::NotFound {
                    OutputError::TargetChanged
                } else {
                    OutputError::UnsafeTarget
                }
            })?;
            let file = directory_file(&next)?;
            self.check_output_directory(&file)?;
            identities.push(require_directory_identity(&file, expected)?);
            #[cfg(windows)]
            if matches!(self.shared_target, Some(SharedTarget::Extraction)) {
                ancestors.push(dir);
            }
            dir = next;
        }
        Ok(Parent {
            dir,
            identities,
            #[cfg(windows)]
            _ancestors: ancestors,
        })
    }
    fn revalidate_parent(&self, path: &PortablePath, parent: &Parent) -> Result<(), OutputError> {
        let current = self.parent(path, false)?;
        if current.identities != parent.identities {
            Err(OutputError::TargetChanged)
        } else {
            Ok(())
        }
    }
    fn output_parent(
        &self,
        path: &PortablePath,
        claimed: Option<FileIdentity>,
    ) -> Result<Parent, OutputError> {
        let parent = self.parent(path, claimed.is_none())?;
        if claimed.is_some_and(|id| parent.identities.last() != Some(&id)) {
            return Err(OutputError::TargetChanged);
        }
        Ok(parent)
    }
    /// Create only verified ordinary parent directories. Existing directories are never replaced.
    pub fn ensure_directory(&self, path: &PortablePath) -> Result<(), OutputError> {
        self.ensure_directory_identity(path).map(|_| ())
    }
    fn ensure_directory_identity(&self, path: &PortablePath) -> Result<FileIdentity, OutputError> {
        let parent = self.parent(path, true)?;
        let leaf = path.parts().last().expect("PortablePath is nonempty");
        let expected = self.create_or_keep_directory(&parent.dir, leaf)?;
        self.checked_directory(path, &parent, leaf, expected)
    }
    /// Claim a new directory using the actual parent's name lookup rules. Never reuse a leaf.
    pub fn claim_directory(
        &self,
        path: &PortablePath,
        parent_identity: Option<FileIdentity>,
    ) -> Result<FileIdentity, OutputError> {
        let parent = self.output_parent(path, parent_identity)?;
        let leaf = path.parts().last().expect("validated leaf");
        let expected = self.mkdir(&parent.dir, leaf)?;
        self.created_directories.fetch_add(1, Ordering::Relaxed);
        self.checked_directory(path, &parent, leaf, expected)
    }
    /// Reuse an ordinary directory through the same checked parent as a new claim.
    pub fn existing_directory(
        &self,
        path: &PortablePath,
        parent_identity: Option<FileIdentity>,
    ) -> Result<FileIdentity, OutputError> {
        let parent = self.parent(path, false)?;
        if parent_identity.is_some_and(|id| parent.identities.last() != Some(&id)) {
            return Err(OutputError::TargetChanged);
        }
        let leaf = path.parts().last().expect("validated leaf");
        self.checked_directory(path, &parent, leaf, None)
    }
    /// Reopen a claimed directory without following links and verify its recorded identity.
    pub fn check_claimed_directory(
        &self,
        path: &PortablePath,
        identity: FileIdentity,
    ) -> Result<(), OutputError> {
        let parent = self.parent(path, false)?;
        let leaf = path.parts().last().expect("validated leaf");
        self.checked_directory(path, &parent, leaf, Some(identity))
            .map(|_| ())
    }
    fn checked_directory(
        &self,
        path: &PortablePath,
        parent: &Parent,
        leaf: &str,
        expected: Option<FileIdentity>,
    ) -> Result<FileIdentity, OutputError> {
        let dir = parent
            .dir
            .open_dir_nofollow(leaf)
            .map_err(|_| OutputError::UnsafeTarget)?;
        let file = directory_file(&dir)?;
        self.check_output_directory(&file)?;
        self.revalidate_parent(path, parent)?;
        require_directory_identity(&file, expected)
    }
    /// Look up a leaf without following it or creating missing parent directories.
    pub fn leaf_metadata(
        &self,
        path: &PortablePath,
    ) -> Result<Option<cap_std::fs::FileType>, OutputError> {
        let parent = self.parent(path, false)?;
        let leaf = path.parts().last().expect("validated leaf");
        let kind = match parent.dir.symlink_metadata(leaf) {
            Ok(m) => Some(m.file_type()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(crate::leaf_failure(e, leaf)),
        };
        self.revalidate_parent(path, &parent)?;
        Ok(kind)
    }
    /// Read an occupant under an existing parent without creating ancestors.
    pub fn inspect_file(&self, path: &PortablePath) -> Result<Option<ExistingFile>, OutputError> {
        let parent = self.parent(path, false)?;
        let existing = self.existing_at(&parent, path.parts().last().expect("validated leaf"))?;
        self.revalidate_parent(path, &parent)?;
        Ok(existing)
    }
    /// Number of visible directories actually created through this grant tree.
    pub fn created_directories(&self) -> u64 {
        self.created_directories.load(Ordering::Relaxed)
    }
    /// Derive one named child authority while retaining its authorized parent.
    pub fn subdirectory(self: &Arc<Self>, name: &PortablePath) -> Result<Arc<Grant>, OutputError> {
        if name.parts().len() != 1 {
            return Err(OutputError::UnsafeTarget);
        }
        let expected = self.ensure_directory_identity(name)?;
        self.open_child_directory(&name.parts()[0], Some(expected))
    }
    fn open_child_directory(
        self: &Arc<Self>,
        leaf: &str,
        expected: Option<FileIdentity>,
    ) -> Result<Arc<Grant>, OutputError> {
        let dir = self.dir.open_dir_nofollow(leaf).map_err(failure)?;
        let identity = require_directory_identity(&directory_file(&dir)?, expected)?;
        let child = Arc::new(Self {
            dir,
            path: self.path.join(leaf),
            identity,
            source: Arc::clone(&self.source),
            created_directories: Arc::clone(&self.created_directories),
            parent_grant: Some(Arc::clone(self)),
            #[cfg(windows)]
            selected: None,
            #[cfg(windows)]
            shared_target: None,
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            unix_shared: None,
            _temporary_lock: None,
        });
        child.validate()?;
        Ok(child)
    }
    /// Reserve a new child exclusively; an existing directory is never reused.
    /// The authorized parent stays pinned and every acquired child is revalidated.
    pub fn unique_subdirectory(
        self: &Arc<Self>,
        name: &PortablePath,
    ) -> Result<Arc<Grant>, OutputError> {
        self.reserve_subdirectory(name, || false)
    }
    fn reserve_subdirectory(
        self: &Arc<Self>,
        name: &PortablePath,
        check_cancelled: impl Fn() -> bool,
    ) -> Result<Arc<Grant>, OutputError> {
        if name.parts().len() != 1 {
            return Err(OutputError::UnsafeTarget);
        }
        let base = &name.parts()[0];
        for index in 0..10_000 {
            if check_cancelled() {
                return Err(OutputError::Cancelled);
            }
            let text = numbered_folder(base, index);
            let candidate = PortablePath::parse(&text).ok_or(OutputError::Limit)?;
            match self.create_subdirectory(&candidate) {
                Err(OutputError::Conflict) => continue,
                result => return result,
            }
        }
        Err(OutputError::Limit)
    }
    fn create_subdirectory(
        self: &Arc<Self>,
        name: &PortablePath,
    ) -> Result<Arc<Self>, OutputError> {
        let [leaf] = name.parts() else {
            return Err(OutputError::UnsafeTarget);
        };
        self.validate()?;
        let expected = self.mkdir(&self.dir, leaf)?;
        self.created_directories.fetch_add(1, Ordering::Relaxed);
        self.open_child_directory(leaf, expected)
    }
    /// Examine an existing ordinary leaf, refusing links, special objects and hard links.
    pub fn existing(&self, path: &PortablePath) -> Result<Option<ExistingFile>, OutputError> {
        self.existing_with_parent(path, None)
    }
    /// Refuse to create or reuse a different parent when its claimed identity is supplied.
    pub fn existing_with_parent(
        &self,
        path: &PortablePath,
        parent_identity: Option<FileIdentity>,
    ) -> Result<Option<ExistingFile>, OutputError> {
        let parent = self.output_parent(path, parent_identity)?;
        let result = self.existing_at(&parent, path.parts().last().expect("validated leaf"))?;
        self.revalidate_parent(path, &parent)?;
        Ok(result)
    }
    fn existing_at(
        &self,
        parent: &Parent,
        leaf: &str,
    ) -> Result<Option<ExistingFile>, OutputError> {
        match parent.dir.symlink_metadata(leaf) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(crate::leaf_failure(e, leaf)),
            Ok(m) if m.file_type().is_symlink() || !m.is_file() => {
                return Err(OutputError::UnsafeTarget);
            }
            Ok(_) => {}
        }
        let file = self
            .open_existing_leaf(&parent.dir, leaf)
            .map_err(|_| OutputError::TargetChanged)?;
        #[cfg(windows)]
        if self.shared_target.is_some() {
            private::check_archive_edit_file(&file)?;
        } else {
            private::check(&file, false)?;
        }
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        if self
            .unix_shared
            .as_ref()
            .is_some_and(|shared| shared.archive_update)
        {
            unix_shared::check_archive(&file)?;
        } else if self.unix_shared.is_some() {
            if !file.metadata().map_err(failure)?.is_file() {
                return Err(OutputError::UnsafeTarget);
            }
        } else {
            private::check(&file, false)?;
        }
        #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
        private::check(&file, false)?;
        let version = FileVersion::read(&file).map_err(failure)?;
        Ok(Some(ExistingFile {
            source_protected: self.source.contains(&version.identity),
            version,
            #[cfg(windows)]
            encrypted: private::archive_edit_encrypted(&file)?,
        }))
    }

    /// Read through the same confined parent as conflict inspection. A recovery
    /// record never grants read access or authorizes an overwrite.
    pub fn verification_input(
        &self,
        path: &PortablePath,
        parent_identity: Option<FileIdentity>,
        expected: &ExistingFile,
    ) -> Result<File, OutputError> {
        if expected.source_protected {
            return Err(OutputError::UnsafeTarget);
        }
        let parent = self.output_parent(path, parent_identity)?;
        let mut options = OpenOptions::new();
        options.read(true).follow(FollowSymlinks::No);
        #[cfg(unix)]
        {
            use cap_std::fs::OpenOptionsExt;
            options.custom_flags(libc::O_NONBLOCK);
        }
        let file = parent
            .dir
            .open_with(path.parts().last().expect("validated leaf"), &options)
            .map_err(|_| OutputError::TargetChanged)?
            .into_std();
        if FileVersion::read(&file).map_err(failure)? != expected.version {
            return Err(OutputError::TargetChanged);
        }
        self.revalidate_parent(path, &parent)?;
        Ok(file)
    }
    fn open_existing_leaf(&self, dir: &Dir, leaf: &str) -> io::Result<File> {
        #[cfg(target_os = "linux")]
        if self.unix_shared.is_some() {
            return unix_shared::open_metadata(dir, leaf);
        }
        let mut options = OpenOptions::new();
        options.read(true).follow(FollowSymlinks::No);
        #[cfg(unix)]
        {
            use cap_std::fs::OpenOptionsExt;
            options.custom_flags(libc::O_NONBLOCK);
        }
        dir.open_with(leaf, &options).map(|file| file.into_std())
    }
    /// Create a cryptographically random, exclusively created private workspace under this grant.
    pub fn workspace(self: &Arc<Self>, task: u64) -> Result<Workspace, OutputError> {
        self.allocate_workspace(task, false)
    }

    fn allocate_workspace(
        self: &Arc<Self>,
        task: u64,
        confidential: bool,
    ) -> Result<Workspace, OutputError> {
        self.validate()?;
        let nonce = random_name("")?;
        let prefix = workspace_prefix(&self.path);
        let name = format!("{prefix}{nonce}");
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        let staging = self
            .unix_shared
            .as_ref()
            .map(|shared| Arc::clone(&shared.staging));
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        if let Some(base) = &staging {
            base.validate()?;
        }
        #[cfg(windows)]
        let dir = if self.shared_target.is_some() {
            let (_, file) = self
                .selected
                .as_ref()
                .ok_or(OutputError::UnsafeTarget)?
                .create_child(&name)?;
            Dir::from_std_file(file)
        } else {
            self.dir
                .create_dir_with(&name, &private_builder())
                .map_err(extraction_failure)?;
            self.dir.open_dir_nofollow(&name).map_err(failure)?
        };
        #[cfg(not(windows))]
        let dir = {
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            let base = staging.as_ref().map_or(&self.dir, |base| &base.dir);
            #[cfg(not(any(target_os = "linux", target_os = "macos")))]
            let base = &self.dir;
            base.create_dir_with(&name, &private_builder())
                .map_err(extraction_failure)?;
            base.open_dir_nofollow(&name).map_err(failure)?
        };
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        let confidential = confidential || staging.is_some();
        let file = directory_file(&dir)?;
        private::check(&file, true)?;
        let id = FileIdentity::read(&file).map_err(failure)?;
        let mut workspace = Workspace {
            grant: Arc::clone(self),
            dir: Some(Arc::new(dir)),
            identity: id,
            name,
            journal: None,
            journal_identity: None,
            ordinal: 0,
            confidential,
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            staging,
            #[cfg(test)]
            before_publish: None,
        };
        if confidential {
            #[cfg(windows)]
            secure_workspace(workspace.dir())?;
            private::check_confidential(&directory_file(workspace.dir())?, true)?;
        }
        let mut options = private_options();
        options.write(true).create_new(true);
        let journal = workspace
            .dir()
            .open_with("transaction", &options)
            .map_err(failure)?
            .into_std();
        workspace.journal_identity = Some(FileIdentity::read(&journal).map_err(failure)?);
        workspace.journal = Some(journal);
        workspace.record(&format!("xdzip-transaction 1 {task} {nonce}\n"))?;
        Ok(workspace)
    }
    /// Enumerate leaf names relative to the authorized directory handle.
    pub fn names(
        &self,
    ) -> Result<impl Iterator<Item = Result<std::ffi::OsString, OutputError>>, OutputError> {
        self.validate()?;
        Ok(self
            .dir
            .entries()
            .map_err(failure)?
            .map(|entry| entry.map(|item| item.file_name()).map_err(failure)))
    }
    /// Leftovers are advisory. A large or unlistable directory can still accept writes.
    pub fn leftover_count(&self) -> usize {
        #[cfg(windows)]
        if self.shared_target.is_some() {
            return 0;
        }
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        if self.unix_shared.is_some() {
            return 0;
        }
        let Ok(entries) = self.dir.entries() else {
            return 0;
        };
        entries
            .take(100_000)
            .flatten()
            .filter(|item| {
                let name = item.file_name();
                let name = name.to_string_lossy();
                name.starts_with(".xdzip-work-") || name.starts_with("xdzip-work-")
            })
            .count()
    }
    /// Allocate a private persistent temporary output. Expired unlocked outputs
    /// are swept only below an authorized application cache, never a user target.
    /// The seven-day grace period accommodates asynchronous external readers.
    pub fn temporary(path: &Path, sources: &[FileIdentity]) -> Result<Arc<Self>, OutputError> {
        let root = Self::open_sources(path, sources)?;
        let now = std::time::SystemTime::now();
        let mut count = 0usize;
        for item in root.dir.entries().map_err(failure)? {
            count += 1;
            if count > 4096 {
                return Err(OutputError::Limit);
            }
            let item = item.map_err(failure)?;
            let name = item.file_name();
            let Some(text) = name.to_str() else {
                continue;
            };
            let Some(hex) = text.strip_prefix("open-") else {
                continue;
            };
            if hex.len() != 32 || !hex.bytes().all(|c| c.is_ascii_hexdigit()) {
                continue;
            }
            let Ok(dir) = root.dir.open_dir_nofollow(&name) else {
                continue;
            };
            if private::check(&directory_file(&dir)?, true).is_err() {
                continue;
            }
            let mut options = private_options();
            options.read(true).write(true);
            let Ok(mut file) = dir.open_with("lease", &options).map(|f| f.into_std()) else {
                continue;
            };
            let marker_private = private::check(&file, false).is_ok();
            if !marker_private || file.metadata().map_err(failure)?.len() != 16 {
                #[cfg(test)]
                eprintln!("cache marker private={marker_private}");
                continue;
            }
            let mut marker = [0u8; 16];
            if file.read_exact(&mut marker).is_err()
                || marker
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect::<String>()
                    != hex
            {
                continue;
            }
            let expired = file
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| now.duration_since(t).ok())
                .is_some_and(|age| age.as_secs() > 7 * 24 * 60 * 60);
            if !expired {
                continue;
            }
            if let Err(error) = file.try_lock() {
                #[cfg(test)]
                eprintln!("expired cache lease unavailable: {error:?}");
                #[cfg(not(test))]
                let _ = error;
                continue;
            }
            // cap-std's removal stays below this directory and does not traverse
            // symlinks. Private ownership is rechecked before mutating the cache.
            root.validate()?;
            drop(file);
            drop(dir);
            match root.dir.remove_dir_all(&name) {
                Ok(()) => count -= 1,
                Err(error) => {
                    #[cfg(test)]
                    eprintln!("expired cache cleanup: {:?}", error.kind());
                    #[cfg(not(test))]
                    let _ = error;
                }
            }
        }
        if count >= 256 {
            return Err(OutputError::Limit);
        }
        let mut nonce = [0u8; 16];
        getrandom::fill(&mut nonce).map_err(|_| OutputError::Io)?;
        let name = format!(
            "open-{}",
            nonce.iter().map(|b| format!("{b:02x}")).collect::<String>()
        );
        root.dir
            .create_dir_with(&name, &private_builder())
            .map_err(failure)?;
        let dir = root.dir.open_dir_nofollow(&name).map_err(failure)?;
        #[cfg(windows)]
        {
            use cap_std::fs::OpenOptionsExt;
            use windows_sys::Win32::Storage::FileSystem::{FILE_GENERIC_READ, WRITE_DAC};
            let mut options = OpenOptions::new();
            options
                .read(true)
                .maybe_dir(true)
                .follow(FollowSymlinks::No)
                .access_mode(FILE_GENERIC_READ | WRITE_DAC);
            let handle = dir.open_with(".", &options).map_err(failure)?.into_std();
            private::secure_temporary_directory(&handle)?;
        }
        private::check_confidential(&directory_file(&dir)?, true)?;
        let mut options = private_options();
        options.write(true).read(true).create_new(true);
        let mut lease = dir
            .open_with("lease", &options)
            .map_err(failure)?
            .into_std();
        lease.write_all(&nonce).map_err(failure)?;
        lease.lock().map_err(failure)?;
        let identity = FileIdentity::read(&directory_file(&dir)?).map_err(failure)?;
        let grant = Arc::new(Self {
            dir,
            path: root.path.join(&name),
            identity,
            source: Arc::clone(&root.source),
            created_directories: Arc::new(AtomicU64::new(0)),
            parent_grant: Some(root),
            #[cfg(windows)]
            selected: None,
            #[cfg(windows)]
            shared_target: None,
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            unix_shared: None,
            _temporary_lock: Some(lease),
        });
        let child =
            grant.subdirectory(&PortablePath::parse("payload").expect("fixed portable name"))?;
        child.validate()?;
        private::check_confidential(&directory_file(&child.dir)?, true)?;
        Ok(child)
    }
}

fn numbered_folder(base: &str, index: usize) -> String {
    if index == 0 {
        base.to_owned()
    } else {
        format!("{base} ({})", index + 1)
    }
}

fn random_name(prefix: &str) -> Result<String, OutputError> {
    let mut random = [0u8; 16];
    getrandom::fill(&mut random).map_err(|_| OutputError::Io)?;
    let suffix = random
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    Ok(format!("{prefix}{suffix}"))
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn can_use_shared_target(error: &OutputError) -> bool {
    matches!(error, OutputError::UnsafeTarget)
        || (cfg!(target_os = "linux") && matches!(error, OutputError::Io))
}

pub(crate) fn open_selected_directory(path: &Path) -> io::Result<Dir> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ,
            FILE_SHARE_WRITE,
        };
        options
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE);
    }
    // The selected directory can be openable even when its parent is traverse-only.
    let file = options.open(path)?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
        let metadata = file.metadata()?;
        if !metadata.is_dir() || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "not a plain directory",
            ));
        }
    }
    Ok(Dir::from_std_file(file))
}

fn workspace_prefix(path: &Path) -> &'static str {
    #[cfg(target_os = "linux")]
    {
        if std::env::var_os("SNAP").is_some()
            && std::env::var_os("SNAP_REAL_HOME")
                .as_deref()
                .is_some_and(|home| Path::new(home) == path)
        {
            return "xdzip-work-";
        }
    }
    let _ = path;
    ".xdzip-work-"
}
pub(crate) fn directory_file(dir: &Dir) -> Result<File, OutputError> {
    let mut options = OpenOptions::new();
    options
        .read(true)
        .maybe_dir(true)
        .follow(FollowSymlinks::No);
    dir.open_with(".", &options)
        .map(|f| f.into_std())
        .map_err(failure)
}
fn require_directory_identity(
    file: &File,
    expected: Option<FileIdentity>,
) -> Result<FileIdentity, OutputError> {
    let identity = FileIdentity::read(file).map_err(failure)?;
    if expected.is_some_and(|expected| expected != identity) {
        return Err(OutputError::TargetChanged);
    }
    Ok(identity)
}
fn private_builder() -> DirBuilder {
    let builder = DirBuilder::new();
    #[cfg(unix)]
    {
        use cap_std::fs::DirBuilderExt;
        let mut builder = builder;
        builder.mode(0o700);
        builder
    }
    #[cfg(not(unix))]
    {
        builder
    }
}
fn private_options() -> OpenOptions {
    let mut options = OpenOptions::new();
    #[cfg(unix)]
    {
        use cap_std::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.follow(FollowSymlinks::No);
    options
}

#[cfg(windows)]
fn secure_workspace(dir: &Dir) -> Result<(), OutputError> {
    use cap_std::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::{FILE_GENERIC_READ, WRITE_DAC};
    let mut options = private_options();
    options
        .read(true)
        .maybe_dir(true)
        .access_mode(FILE_GENERIC_READ | WRITE_DAC);
    let handle = dir.open_with(".", &options).map_err(failure)?.into_std();
    private::secure_temporary_directory(&handle)
}

/// Private transaction owner. Cleanup targets only known objects with matching identities.
pub struct Workspace {
    grant: Arc<Grant>,
    dir: Option<Arc<Dir>>,
    identity: FileIdentity,
    name: String,
    journal: Option<File>,
    journal_identity: Option<FileIdentity>,
    ordinal: u64,
    confidential: bool,
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    staging: Option<Arc<unix_shared::StagingBase>>,
    #[cfg(test)]
    before_publish: Option<Box<dyn FnOnce()>>,
}
/// Whole-file publication receipt. Post-publication cleanup/log failures cannot undo a commit.
#[derive(Debug)]
pub struct CommitReceipt {
    /// A private staging link or journal update could not be cleaned; content is already published.
    pub cleanup_warning: bool,
}
/// Set publication failure with an explicit identity-safe rollback outcome.
#[derive(Debug)]
pub struct SetCommitError {
    /// Original failure class without paths.
    pub error: OutputError,
    /// Some newly linked parts may remain; existing files were never replaced.
    pub rollback_failed: bool,
}
impl Workspace {
    /// Publish a plan-validated relative symbolic link target, exclusively, under a held
    /// no-follow parent. The target may contain normalized `.` or `..` components, but the
    /// caller must have resolved it against the frozen output graph first. This never opens
    /// its target or replaces an existing object; Windows link privileges are not assumed.
    pub fn commit_symlink(
        &mut self,
        path: &PortablePath,
        target: &str,
    ) -> Result<CommitReceipt, OutputError> {
        self.commit_symlink_with_parent(path, target, None)
    }
    /// Publish a validated link while checking the identity of its assigned parent.
    pub fn commit_symlink_with_parent(
        &mut self,
        path: &PortablePath,
        target: &str,
        parent_identity: Option<FileIdentity>,
    ) -> Result<CommitReceipt, OutputError> {
        #[cfg(not(unix))]
        {
            let _ = (path, target, parent_identity);
            Err(OutputError::Unsupported)
        }
        #[cfg(unix)]
        {
            let parent = self.grant.output_parent(path, parent_identity)?;
            let leaf = path.parts().last().ok_or(OutputError::UnsafeTarget)?;
            self.grant.revalidate_parent(path, &parent)?;
            // symlink itself is an atomic create-if-absent operation, including dangling leaves.
            self.record(&format!("prepared-link {}\n", path.display()))?;
            #[cfg(test)]
            if let Some(change) = self.before_publish.take() {
                change();
            }
            self.grant.revalidate_parent(path, &parent)?;
            parent
                .dir
                .symlink(target, leaf)
                .map_err(|error| crate::leaf_failure(error, leaf))?;
            let recorded = self.record(&format!("committed-link {}\n", path.display()));
            Ok(CommitReceipt {
                cleanup_warning: recorded.is_err(),
            })
        }
    }
    /// Exact private directory excluded from a creation input scan, with its identity.
    pub fn input_exclusion(&self) -> (PathBuf, FileIdentity) {
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        if let Some(staging) = &self.staging {
            return (staging.path.join(&self.name), self.identity);
        }
        (self.grant.path.join(&self.name), self.identity)
    }
    fn base_directory(&self) -> &Dir {
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        if let Some(staging) = &self.staging {
            return &staging.dir;
        }
        &self.grant.dir
    }
    fn dir(&self) -> &Dir {
        self.dir.as_ref().expect("workspace already cleaned")
    }
    fn record(&mut self, text: &str) -> Result<(), OutputError> {
        let file = self.journal.as_mut().ok_or(OutputError::Io)?;
        file.write_all(text.as_bytes()).map_err(failure)?;
        file.flush().map_err(failure)
    }
    /// Allocate an ordinary exclusively created temporary file, not an archive-supplied name.
    pub fn stage(&mut self) -> Result<Stage, OutputError> {
        self.ordinal = self.ordinal.checked_add(1).ok_or(OutputError::Limit)?;
        let name = format!("{}.part", self.ordinal);
        let mut options = private_options();
        options.write(true).read(true).create_new(true);
        let file = self
            .dir()
            .open_with(&name, &options)
            .map_err(failure)?
            .into_std();
        let identity = FileIdentity::read(&file).map_err(failure)?;
        let stage = Stage {
            file: Some(file),
            // Closed volume stages share one held directory instead of each
            // retaining a separate directory descriptor (macOS limits are low).
            dir: Arc::clone(self.dir.as_ref().expect("workspace live")),
            identity,
            name,
            published: false,
            sealed: None,
        };
        if self.confidential {
            private::check_confidential(stage.file.as_ref().expect("new stage has a file"), false)?;
        }
        Ok(stage)
    }
    #[cfg(windows)]
    fn preserve_archive_access(
        &self,
        stage: &Stage,
        parent: &Parent,
        leaf: &str,
        expected: &ExistingFile,
    ) -> Result<(), OutputError> {
        use cap_std::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{FILE_GENERIC_READ, WRITE_DAC};

        if !self.confidential || !Arc::ptr_eq(&stage.dir, self.dir.as_ref().ok_or(OutputError::Io)?)
        {
            return Err(OutputError::UnsafeTarget);
        }
        let mut options = private_options();
        options.read(true);
        let source = parent
            .dir
            .open_with(leaf, &options)
            .map_err(failure)?
            .into_std();
        if private::archive_edit_encrypted(&source)? {
            return Err(OutputError::UnsafeTarget);
        }
        if matches!(self.grant.shared_target, Some(SharedTarget::Update)) {
            private::check_archive_edit_file(&source)?;
        } else {
            private::check(&source, false)?;
        }
        if FileVersion::read(&source).map_err(failure)? != expected.version {
            return Err(OutputError::TargetChanged);
        }
        options.access_mode(FILE_GENERIC_READ | WRITE_DAC);
        let destination = self
            .dir()
            .open_with(&stage.name, &options)
            .map_err(failure)?
            .into_std();
        if FileIdentity::read(&destination).map_err(failure)? != stage.identity {
            return Err(OutputError::TargetChanged);
        }
        private::preserve_archive_access(&source, &destination)
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    fn exchange_archive(
        &self,
        stage: &mut Stage,
        parent: &Parent,
        path: &PortablePath,
        leaf: &str,
        expected: &ExistingFile,
    ) -> Result<bool, OutputError> {
        let source = open_shared_leaf(&parent.dir, leaf).map_err(extraction_failure)?;
        unix_shared::check_archive(&source)?;
        if FileVersion::read(&source).map_err(failure)? != expected.version {
            return Err(OutputError::TargetChanged);
        }
        let destination = open_shared_leaf(self.dir(), &stage.name).map_err(extraction_failure)?;
        if FileIdentity::read(&destination).map_err(failure)? != stage.identity {
            return Err(OutputError::TargetChanged);
        }
        unix_shared::preserve_access(&source, &destination)?;
        self.grant.revalidate_parent(path, parent)?;
        self.validate_stage(stage)?;
        unix_shared::rename(self.dir(), &stage.name, &parent.dir, leaf, true)
            .map_err(|error| crate::leaf_failure(error, leaf))?;

        // The displaced inode remains in the private workspace. Check which
        // file the filesystem actually exchanged before permitting deletion. If anything
        // changed, restore only while our replacement is still at the target.
        let displaced = open_shared_leaf(self.dir(), &stage.name).and_then(|file| {
            let version = FileVersion::read(&file)?;
            Ok((file, version))
        });
        let replacement_is_current = || {
            open_shared_leaf(&parent.dir, leaf)
                .and_then(|file| FileIdentity::read(&file))
                .is_ok_and(|identity| identity == stage.identity)
        };
        if displaced.as_ref().is_ok_and(|(file, version)| {
            version == &expected.version && unix_shared::check_archive(file).is_ok()
        }) && self.grant.revalidate_parent(path, parent).is_ok()
            && replacement_is_current()
        {
            stage.published = true;
            return Ok(remove_known(self.dir(), &stage.name, expected.version.identity).is_err());
        }
        if replacement_is_current()
            && unix_shared::rename(self.dir(), &stage.name, &parent.dir, leaf, true).is_ok()
        {
            return Err(OutputError::TargetChanged);
        }
        // An unknown displaced object is retained for recovery, never unlinked.
        Err(OutputError::Cleanup)
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    fn roll_back_shared_file(&self, leaf: &str, stage: &Stage) -> Result<(), OutputError> {
        self.grant.validate()?;
        let displaced = format!("rollback-{}", stage.name);
        match unix_shared::rename(&self.grant.dir, leaf, self.dir(), &displaced, false) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(extraction_failure(error)),
        }
        if open_shared_leaf(self.dir(), &displaced)
            .and_then(|file| FileIdentity::read(&file))
            .is_ok_and(|identity| identity == stage.identity)
        {
            return remove_known(self.dir(), &displaced, stage.identity);
        }
        // If a different file occupied the name, return it without replacing
        // any new occupant. Keep it for recovery if the name was taken again.
        unix_shared::rename(self.dir(), &displaced, &self.grant.dir, leaf, false)
            .map_err(extraction_failure)?;
        Err(OutputError::TargetChanged)
    }

    /// Publish verified data. Caller owns the task's commit permit. No-overwrite uses
    /// atomic hard-link creation; replacement uses same-volume rename, never truncation.
    /// Filesystems lacking the primitive fail without a copy/delete fallback.
    pub fn commit(
        &mut self,
        mut stage: Stage,
        path: &PortablePath,
        overwrite: Option<&ExistingFile>,
    ) -> Result<CommitReceipt, OutputError> {
        self.commit_with_parent(&mut stage, path, overwrite, None)
    }
    /// Publish through an already claimed parent, failing if its native identity changed.
    /// A rejected name leaves the sealed stage available for a fresh destination.
    pub fn commit_with_parent(
        &mut self,
        stage: &mut Stage,
        path: &PortablePath,
        overwrite: Option<&ExistingFile>,
        parent_identity: Option<FileIdentity>,
    ) -> Result<CommitReceipt, OutputError> {
        if overwrite.is_some() && !self.grant.allows_replacement() {
            return Err(OutputError::Conflict);
        }
        stage.finish()?;
        self.validate_stage(stage)?;
        let parent = self.grant.output_parent(path, parent_identity)?;
        let leaf = path.parts().last().expect("validated leaf");
        self.grant.revalidate_parent(path, &parent)?;
        let existing = self.grant.existing_at(&parent, leaf)?;
        match (existing.as_ref(), overwrite) {
            (None, None) => {}
            (Some(current), Some(expected))
                if !current.source_protected && current.version == expected.version => {}
            (Some(current), _) if current.source_protected => {
                return Err(OutputError::UnsafeTarget);
            }
            (_, Some(_)) => return Err(OutputError::TargetChanged),
            _ => return Err(OutputError::Conflict),
        }
        self.record(&format!("prepared {} {}\n", stage.name, path.display()))?;
        #[cfg(test)]
        if let Some(change) = self.before_publish.take() {
            change();
        }
        self.grant.revalidate_parent(path, &parent)?;
        self.validate_stage(stage)?;
        if let Some(expected) = overwrite {
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            if self.grant.unix_shared.is_some() {
                let cleanup_warning =
                    self.exchange_archive(stage, &parent, path, leaf, expected)?;
                let recorded =
                    self.record(&format!("committed {} {}\n", stage.name, path.display()));
                return Ok(CommitReceipt {
                    cleanup_warning: cleanup_warning || recorded.is_err(),
                });
            }
            // Identity check is best effort; ordinary rename has no content-CAS
            // guarantee against a same-account editor between this check and commit.
            if self
                .grant
                .existing_at(&parent, leaf)?
                .as_ref()
                .map(|f| &f.version)
                != Some(&expected.version)
            {
                return Err(OutputError::TargetChanged);
            }
            #[cfg(windows)]
            if self.confidential {
                self.preserve_archive_access(stage, &parent, leaf, expected)?;
                self.grant.revalidate_parent(path, &parent)?;
            }
            self.dir()
                .rename(&stage.name, &parent.dir, leaf)
                .map_err(|error| crate::leaf_failure(error, leaf))?;
            stage.published = true;
        } else {
            self.dir()
                .hard_link(&stage.name, &parent.dir, leaf)
                .map_err(|error| crate::leaf_failure(error, leaf))?;
        }
        let clean = stage.remove_known();
        let recorded = self.record(&format!("committed {} {}\n", stage.name, path.display()));
        Ok(CommitReceipt {
            cleanup_warning: clean.is_err() || recorded.is_err(),
        })
    }
    /// Publish a verified flat volume set without replacing existing leaves.
    /// Multiple files cannot appear atomically: check all names first, then roll
    /// back only matching newly linked identities after any publication failure.
    /// The host must already own the task's non-cancellable commit permit.
    pub fn commit_set(
        &mut self,
        stages: Vec<Stage>,
        paths: &[PortablePath],
    ) -> Result<CommitReceipt, SetCommitError> {
        self.commit_set_checked(stages, paths, || Ok(()))
    }
    /// Run a final group-level check while the published identities can still be rolled back.
    pub fn commit_set_checked(
        &mut self,
        mut stages: Vec<Stage>,
        paths: &[PortablePath],
        check: impl FnOnce() -> Result<(), OutputError>,
    ) -> Result<CommitReceipt, SetCommitError> {
        let mut linked = Vec::new();
        let result = (|| -> Result<(), OutputError> {
            if stages.is_empty()
                || stages.len() != paths.len()
                || stages.len() > 1024
                || paths.iter().any(|p| p.parts().len() != 1)
                || paths
                    .iter()
                    .map(PortablePath::display)
                    .collect::<std::collections::HashSet<_>>()
                    .len()
                    != paths.len()
            {
                return Err(OutputError::Limit);
            }
            self.grant.validate()?;
            for (stage, path) in stages.iter_mut().zip(paths) {
                stage.finish()?;
                self.validate_stage(stage)?;
                if self.grant.existing(path)?.is_some() {
                    return Err(OutputError::Conflict);
                }
                self.record(&format!("prepared {} {}\n", stage.name, path.display()))?;
            }
            #[cfg(test)]
            if let Some(change) = self.before_publish.take() {
                change();
            }
            for (index, (stage, path)) in stages.iter().zip(paths).enumerate() {
                self.grant.validate()?;
                self.validate_stage(stage)?;
                let leaf = &path.parts()[0];
                self.dir()
                    .hard_link(&stage.name, &self.grant.dir, leaf)
                    .map_err(|error| crate::leaf_failure(error, leaf))?;
                linked.push(index);
            }
            check()
        })();
        if let Err(error) = result {
            let mut rollback_failed = false;
            for index in linked.into_iter().rev() {
                #[cfg(any(target_os = "linux", target_os = "macos"))]
                if self.grant.unix_shared.is_some() {
                    rollback_failed |= self
                        .roll_back_shared_file(&paths[index].parts()[0], &stages[index])
                        .is_err();
                    continue;
                }
                rollback_failed |= self
                    .grant
                    .roll_back_file(&paths[index].parts()[0], stages[index].identity)
                    .is_err();
            }
            return Err(SetCommitError {
                error,
                rollback_failed,
            });
        }
        let mut cleanup_warning = false;
        for (stage, path) in stages.iter_mut().zip(paths) {
            cleanup_warning |= stage.remove_known().is_err();
            cleanup_warning |= self
                .record(&format!("committed {} {}\n", stage.name, path.display()))
                .is_err();
        }
        Ok(CommitReceipt { cleanup_warning })
    }
    fn validate_stage(&self, stage: &Stage) -> Result<(), OutputError> {
        if FileIdentity::read(&directory_file(&stage.dir)?).map_err(failure)? != self.identity {
            return Err(OutputError::UnsafeTarget);
        }
        let mut options = private_options();
        options.read(true);
        let file = stage
            .dir
            .open_with(&stage.name, &options)
            .map_err(failure)?
            .into_std();
        let version = FileVersion::read(&file).map_err(failure)?;
        if version.identity != stage.identity || stage.sealed.as_ref() != Some(&version) {
            return Err(OutputError::TargetChanged);
        }
        Ok(())
    }
    /// Finish private cleanup; preserve unknown or replaced objects for explicit recovery.
    pub fn cleanup(mut self) -> Result<(), OutputError> {
        self.clean()
    }
    fn clean(&mut self) -> Result<(), OutputError> {
        if self.dir.is_none() {
            return Ok(());
        }
        self.journal.take();
        // An unremoved staging file or unknown object requires recovery evidence.
        // Keep the journal and never recursively delete an unfamiliar tree.
        for item in self.dir().entries().map_err(failure)? {
            if item.map_err(failure)?.file_name() != "transaction" {
                return Err(OutputError::Io);
            }
        }
        if let Some(identity) = self.journal_identity.take() {
            remove_known(self.dir(), "transaction", identity)?;
        }
        let current = self
            .base_directory()
            .open_dir_nofollow(&self.name)
            .map_err(failure)?;
        if FileIdentity::read(&directory_file(&current)?).map_err(failure)? != self.identity {
            return Err(OutputError::TargetChanged);
        }
        // Windows capability directories intentionally omit FILE_SHARE_DELETE.
        // Close both handles before removing this verified empty private directory.
        drop(current);
        let dir = self.dir.take().expect("workspace live");
        let dir = Arc::try_unwrap(dir).map_err(|_| OutputError::Io)?;
        #[cfg(windows)]
        {
            dir.remove_open_dir().map_err(failure)
        }
        #[cfg(not(windows))]
        {
            drop(dir);
            self.base_directory()
                .remove_dir(&self.name)
                .map_err(failure)
        }
    }
}
impl Drop for Workspace {
    fn drop(&mut self) {
        let _ = self.clean();
    }
}

/// Ephemeral host metadata storage anchored below a held system-temporary directory.
/// Files are private capabilities and never published. Drop removes only known files
/// and the verified empty directory; unfamiliar objects are retained on cleanup failure.
pub struct ScratchSpace {
    dir: Option<Arc<Dir>>,
    parent: Dir,
    name: String,
    identity: FileIdentity,
    ordinal: u64,
    lease: Option<File>,
    lease_identity: FileIdentity,
}
impl ScratchSpace {
    /// Allocate a fresh unpredictable directory; no archive-controlled path is accepted.
    pub fn new() -> Result<Self, OutputError> {
        let parent = Dir::open_ambient_dir(std::env::temp_dir(), cap_std::ambient_authority())
            .map_err(failure)?;
        Self::new_in(parent)
    }
    fn new_in(parent: Dir) -> Result<Self, OutputError> {
        Self::reap(&parent, std::time::Duration::from_secs(7 * 24 * 60 * 60))?;
        let mut random = [0; 16];
        getrandom::fill(&mut random).map_err(|_| OutputError::Io)?;
        let name = format!(
            "xdzip-index-{}",
            random
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
        );
        parent
            .create_dir_with(&name, &private_builder())
            .map_err(failure)?;
        let dir = parent.open_dir_nofollow(&name).map_err(failure)?;
        #[cfg(windows)]
        {
            use cap_std::fs::OpenOptionsExt;
            use windows_sys::Win32::Storage::FileSystem::{FILE_GENERIC_READ, WRITE_DAC};
            let mut options = OpenOptions::new();
            options
                .read(true)
                .maybe_dir(true)
                .follow(FollowSymlinks::No)
                .access_mode(FILE_GENERIC_READ | WRITE_DAC);
            private::secure_temporary_directory(
                &dir.open_with(".", &options).map_err(failure)?.into_std(),
            )?;
        }
        let file = directory_file(&dir)?;
        private::check_confidential(&file, true)?;
        let identity = FileIdentity::read(&file).map_err(failure)?;
        let mut options = private_options();
        options.read(true).write(true).create_new(true);
        let mut lease = dir
            .open_with("lease", &options)
            .map_err(failure)?
            .into_std();
        private::check_confidential(&lease, false)?;
        lease.write_all(&random).map_err(failure)?;
        lease.try_lock().map_err(|_| OutputError::Io)?;
        let lease_identity = FileIdentity::read(&lease).map_err(failure)?;
        Ok(Self {
            dir: Some(Arc::new(dir)),
            parent,
            name,
            identity,
            ordinal: 0,
            lease: Some(lease),
            lease_identity,
        })
    }
    fn reap(parent: &Dir, age: std::time::Duration) -> Result<(), OutputError> {
        let mut count = 0;
        for item in parent.entries().map_err(failure)?.take(4096) {
            let Ok(item) = item else {
                continue;
            };
            let name = item.file_name();
            let Some(hex) = name.to_str().and_then(|s| s.strip_prefix("xdzip-index-")) else {
                continue;
            };
            if hex.len() != 32 || !hex.bytes().all(|c| c.is_ascii_hexdigit()) {
                continue;
            }
            let Ok(dir) = parent.open_dir_nofollow(&name) else {
                continue;
            };
            let Ok(handle) = directory_file(&dir) else {
                continue;
            };
            if private::check_confidential(&handle, true).is_err() {
                continue;
            }
            count += 1;
            let mut options = private_options();
            options.read(true).write(true);
            let Ok(mut lease) = dir.open_with("lease", &options).map(|f| f.into_std()) else {
                continue;
            };
            if private::check_confidential(&lease, false).is_err()
                || lease.metadata().map_or(true, |m| m.len() != 16)
                || !lease
                    .metadata()
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| std::time::SystemTime::now().duration_since(t).ok())
                    .is_some_and(|elapsed| elapsed >= age)
                || lease.try_lock().is_err()
            {
                continue;
            }
            let mut marker = [0; 16];
            if lease.read_exact(&mut marker).is_err()
                || marker
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect::<String>()
                    != hex
            {
                continue;
            }
            let mut files = Vec::new();
            let mut known = true;
            for file in dir.entries().map_err(failure)?.take(130) {
                let Ok(file) = file else {
                    known = false;
                    break;
                };
                let filename = file.file_name();
                if filename == "lease" {
                    continue;
                }
                if filename
                    .to_str()
                    .and_then(|s| s.strip_suffix(".part"))
                    .and_then(|s| s.parse::<u64>().ok())
                    .is_none()
                {
                    known = false;
                    break;
                }
                let Ok(file) = dir.open_with(&filename, &options).map(|f| f.into_std()) else {
                    known = false;
                    break;
                };
                if private::check_confidential(&file, false).is_err() {
                    known = false;
                    break;
                }
                files.push((
                    filename.to_string_lossy().into_owned(),
                    FileIdentity::read(&file).map_err(failure)?,
                ));
            }
            if !known || files.len() > 128 {
                continue;
            }
            let lease_id = FileIdentity::read(&lease).map_err(failure)?;
            for (filename, identity) in files {
                remove_known(&dir, &filename, identity)?;
            }
            drop(lease);
            remove_known(&dir, "lease", lease_id)?;
            drop(handle);
            #[cfg(windows)]
            dir.remove_open_dir().map_err(failure)?;
            #[cfg(not(windows))]
            {
                drop(dir);
                parent.remove_dir(&name).map_err(failure)?;
            }
            count -= 1;
        }
        if count >= 256 {
            return Err(OutputError::Limit);
        }
        Ok(())
    }
    /// Create a private read/write scratch file. The owner must outlive these stages.
    pub fn file(&mut self) -> Result<Stage, OutputError> {
        self.ordinal = self.ordinal.checked_add(1).ok_or(OutputError::Limit)?;
        stream_file(
            self.dir.as_ref().ok_or(OutputError::Io)?,
            &format!("{}.part", self.ordinal),
            true,
        )
    }
    /// Remove the verified empty scratch directory after its files have been dropped.
    pub fn cleanup(mut self) -> Result<(), OutputError> {
        self.clean()
    }
    fn clean(&mut self) -> Result<(), OutputError> {
        let Some(dir) = self.dir.as_ref() else {
            return Ok(());
        };
        if Arc::strong_count(dir) != 1 {
            return Err(OutputError::Io);
        }
        let current = self.parent.open_dir_nofollow(&self.name).map_err(failure)?;
        if FileIdentity::read(&directory_file(&current)?).map_err(failure)? != self.identity {
            return Err(OutputError::TargetChanged);
        }
        drop(current);
        self.lease.take();
        remove_known(dir, "lease", self.lease_identity)?;
        let dir = Arc::try_unwrap(self.dir.take().ok_or(OutputError::Io)?)
            .map_err(|_| OutputError::Io)?;
        #[cfg(windows)]
        {
            dir.remove_open_dir().map_err(failure)
        }
        #[cfg(not(windows))]
        {
            drop(dir);
            self.parent.remove_dir(&self.name).map_err(failure)
        }
    }
}
impl Drop for ScratchSpace {
    fn drop(&mut self) {
        let _ = self.clean();
    }
}
/// A private single-file staging directory for seekable CLI streams.
/// Payload names are isolated from the scratch lease and its cleanup metadata.
pub struct StreamDirectory {
    dir: Option<Arc<Dir>>,
    identity: FileIdentity,
    space: ScratchSpace,
}
impl StreamDirectory {
    /// Create an empty child under a fresh, access-restricted lease.
    pub fn new() -> Result<Self, OutputError> {
        let space = ScratchSpace::new()?;
        let parent = space.dir.as_ref().ok_or(OutputError::Io)?;
        parent
            .create_dir_with("data", &private_builder())
            .map_err(failure)?;
        let dir = parent.open_dir_nofollow("data").map_err(failure)?;
        let file = directory_file(&dir)?;
        private::check_confidential(&file, true)?;
        let identity = FileIdentity::read(&file).map_err(failure)?;
        Ok(Self {
            dir: Some(Arc::new(dir)),
            identity,
            space,
        })
    }
    /// Recheck the private directory identity before passing a path to a path-based reader.
    /// Keep the lease alive until the reader has closed its source.
    pub fn path(&self) -> Result<PathBuf, OutputError> {
        let path = std::path::absolute(std::env::temp_dir().join(&self.space.name).join("data"))
            .map_err(failure)?;
        let dir = Dir::open_ambient_dir(&path, cap_std::ambient_authority()).map_err(failure)?;
        let handle = directory_file(&dir)?;
        require_directory_identity(&handle, Some(self.identity))?;
        private::check_confidential(&handle, true)?;
        Ok(path)
    }

    /// Create a private, single-component input. The caller seals it before opening by path.
    pub fn named_file(&self, name: &str) -> Result<Stage, OutputError> {
        stream_file(self.dir.as_ref().ok_or(OutputError::Io)?, name, true)
    }

    /// Adopt one newly committed regular output for reading and identity-checked cleanup.
    /// The caller must have requested that exact leaf in this fresh scratch directory.
    pub fn take_output(&self, name: &str) -> Result<Stage, OutputError> {
        stream_file(self.dir.as_ref().ok_or(OutputError::Io)?, name, false)
    }

    /// Release the payload directory and its lease, reporting cleanup failures.
    pub fn cleanup(mut self) -> Result<(), OutputError> {
        self.clean()?;
        self.space.clean()
    }
    fn clean(&mut self) -> Result<(), OutputError> {
        let Some(dir) = self.dir.take() else {
            return Ok(());
        };
        let dir = Arc::try_unwrap(dir).map_err(|_| OutputError::Io)?;
        let parent = self.space.dir.as_ref().ok_or(OutputError::Io)?;
        let current = parent.open_dir_nofollow("data").map_err(failure)?;
        require_directory_identity(&directory_file(&current)?, Some(self.identity))?;
        drop(current);
        #[cfg(windows)]
        {
            dir.remove_open_dir().map_err(failure)
        }
        #[cfg(not(windows))]
        {
            drop(dir);
            parent.remove_dir("data").map_err(failure)
        }
    }
}
impl Drop for StreamDirectory {
    fn drop(&mut self) {
        let _ = self.clean();
    }
}

fn stream_file(dir: &Arc<Dir>, name: &str, create: bool) -> Result<Stage, OutputError> {
    if !PortablePath::parse(name).is_some_and(|path| path.parts().len() == 1) {
        return Err(OutputError::UnsafeTarget);
    }
    private::check_confidential(&directory_file(dir)?, true)?;
    let name = name.to_owned();
    let mut options = private_options();
    options.read(true).write(create).create_new(create);
    let file = dir.open_with(&name, &options).map_err(failure)?.into_std();
    if create {
        private::check_confidential(&file, false)?;
    } else {
        // Extracted files may retain read bits inside this private directory.
        private::check(&file, false)?;
    }
    let identity = FileIdentity::read(&file).map_err(failure)?;
    Ok(Stage {
        file: Some(file),
        dir: Arc::clone(dir),
        identity,
        name,
        published: false,
        sealed: None,
    })
}
/// One private ordinary file. Dropping it never removes a published destination.
pub struct Stage {
    file: Option<File>,
    dir: Arc<Dir>,
    identity: FileIdentity,
    name: String,
    published: bool,
    sealed: Option<FileVersion>,
}
impl Stage {
    /// Attach a Windows origin zone to the private file before it can be published.
    #[cfg(windows)]
    pub fn preserve_origin(&mut self, zone: crate::OriginZone) -> Result<(), OutputError> {
        zone.write(self.file.as_ref().ok_or(OutputError::Io)?)
            .map_err(failure)
    }

    /// Borrow a read handle for post-write verification. Writing has finished before this call.
    /// A duplicated handle may share its cursor; this method is deliberately sequential.
    pub fn verification_reader(&mut self) -> Result<File, OutputError> {
        use std::io::{Seek, SeekFrom};
        self.flush().map_err(failure)?;
        let mut reader = self
            .file
            .as_ref()
            .ok_or(OutputError::Io)?
            .try_clone()
            .map_err(failure)?;
        reader.seek(SeekFrom::Start(0)).map_err(failure)?;
        Ok(reader)
    }
    /// Restore only ordinary ZIP read/execute bits plus owner read/write. Privileged,
    /// group/other write and file-type bits never reach the OS. Applied by held file handle
    /// before publication; failure leaves the destination untouched.
    pub fn restore_mode(&mut self, mode: u32) -> Result<(), OutputError> {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let file = self.file.as_ref().ok_or(OutputError::Io)?;
            file.set_permissions(std::fs::Permissions::from_mode(0o600 | (mode & 0o155)))
                .map_err(failure)?;
        }
        #[cfg(not(unix))]
        let _ = mode;
        Ok(())
    }
    /// Synchronize verified file data before publication, detecting delayed I/O failures.
    pub fn finish(&mut self) -> Result<(), OutputError> {
        if let Some(mut file) = self.file.take() {
            file.flush().map_err(failure)?;
            file.sync_all().map_err(failure)?;
            if FileIdentity::read(&file).map_err(failure)? != self.identity {
                return Err(OutputError::TargetChanged);
            }
            self.sealed = Some(FileVersion::read(&file).map_err(failure)?);
        }
        Ok(())
    }
    fn remove_known(&mut self) -> Result<(), OutputError> {
        self.file.take();
        if self.published {
            return Ok(());
        }
        remove_known(&self.dir, &self.name, self.identity)?;
        self.published = true;
        Ok(())
    }
}
impl std::io::Seek for Stage {
    fn seek(&mut self, position: std::io::SeekFrom) -> io::Result<u64> {
        if self.sealed.is_some() {
            return Err(io::Error::other("sealed stage"));
        }
        self.file
            .as_mut()
            .ok_or_else(|| io::Error::other("closed stage"))?
            .seek(position)
    }
}
impl Read for Stage {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        self.file
            .as_mut()
            .ok_or_else(|| io::Error::other("closed stage"))?
            .read(bytes)
    }
}
impl Write for Stage {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.file
            .as_mut()
            .ok_or_else(|| io::Error::other("stage_closed"))?
            .write(bytes)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.file
            .as_mut()
            .ok_or_else(|| io::Error::other("stage_closed"))?
            .flush()
    }
}
impl Drop for Stage {
    fn drop(&mut self) {
        let _ = self.remove_known();
    }
}
fn remove_known(dir: &Dir, name: &str, identity: FileIdentity) -> Result<(), OutputError> {
    let mut options = OpenOptions::new();
    options.read(true).follow(FollowSymlinks::No);
    let file = match dir.open_with(name, &options) {
        Ok(file) => file.into_std(),
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(failure(e)),
    };
    if FileIdentity::read(&file).map_err(failure)? != identity {
        return Err(OutputError::TargetChanged);
    }
    dir.remove_file(name).map_err(failure)
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn open_shared_leaf(dir: &Dir, name: &str) -> io::Result<File> {
    use cap_std::fs::OpenOptionsExt;
    let mut options = OpenOptions::new();
    options
        .read(true)
        .follow(FollowSymlinks::No)
        .custom_flags(libc::O_NONBLOCK);
    let file = dir.open_with(name, &options)?.into_std();
    if !file.metadata()?.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    Ok(file)
}

#[cfg(test)]
mod race_tests {
    use super::*;
    use crate::tests::Owned;
    use std::fs;
    fn link_directory(target: &Path, link: &Path) {
        #[cfg(unix)]
        std::os::unix::fs::symlink(target, link).unwrap();
        #[cfg(windows)]
        {
            // Native junction creation does not need symlink developer mode.
            let result = std::process::Command::new("cmd")
                .args(["/C", "mklink", "/J"])
                .arg(link)
                .arg(target)
                .output()
                .unwrap();
            assert!(
                result.status.success(),
                "native junction fixture creation failed"
            );
        }
    }
    #[test]
    fn parent_replaced_with_link_between_prepare_and_publish_does_not_escape() {
        let root = Owned::new();
        let outside = Owned::new();
        fs::write(outside.0.join("important.txt"), b"external original").unwrap();
        let grant = root.grant();
        let target = PortablePath::parse("safe/important.txt").unwrap();
        fs::create_dir(root.0.join("safe")).unwrap();
        let mut workspace = grant.workspace(9).unwrap();
        let mut stage = workspace.stage().unwrap();
        stage.write_all(b"verified replacement").unwrap();
        let from = root.0.join("safe");
        let moved = root.0.join("old-safe");
        let external = outside.0.clone();
        let blocked = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let seen = Arc::clone(&blocked);
        workspace.before_publish = Some(Box::new(move || {
            match fs::rename(&from, &moved) {
                Ok(()) => link_directory(&external, &from),
                #[cfg(windows)]
                Err(e) if e.raw_os_error() == Some(32) => {
                    seen.store(true, Ordering::Relaxed);
                }
                Err(e) => panic!("parent attack fixture failed: {e}"),
            }
            #[cfg(not(windows))]
            let _ = seen;
        }));
        let commit = workspace.commit(stage, &target, None);
        if blocked.load(Ordering::Relaxed) {
            assert!(commit.is_ok());
            assert_eq!(
                fs::read(root.0.join("safe/important.txt")).unwrap(),
                b"verified replacement"
            );
        } else {
            assert!(commit.is_err());
        }
        assert_eq!(
            fs::read(outside.0.join("important.txt")).unwrap(),
            b"external original"
        );
        assert!(!root.0.join("old-safe/important.txt").exists());
        workspace.cleanup().unwrap();
    }
    #[test]
    fn destination_created_after_prepare_is_never_overwritten_by_no_replace() {
        let root = Owned::new();
        let grant = root.grant();
        let mut workspace = grant.workspace(10).unwrap();
        let mut stage = workspace.stage().unwrap();
        stage.write_all(b"new file").unwrap();
        let target = root.0.join("racing.txt");
        workspace.before_publish = Some(Box::new(move || {
            fs::write(target, b"concurrent editor").unwrap()
        }));
        assert!(matches!(
            workspace.commit_with_parent(
                &mut stage,
                &PortablePath::parse("racing.txt").unwrap(),
                None,
                None
            ),
            Err(OutputError::Conflict)
        ));
        assert_eq!(
            fs::read(root.0.join("racing.txt")).unwrap(),
            b"concurrent editor"
        );
        workspace
            .commit_with_parent(
                &mut stage,
                &PortablePath::parse("other.txt").unwrap(),
                None,
                None,
            )
            .unwrap();
        assert_eq!(fs::read(root.0.join("other.txt")).unwrap(), b"new file");
        drop(stage);
        workspace.cleanup().unwrap();
    }
    #[test]
    fn late_volume_conflict_rolls_back_only_new_parts() {
        let root = Owned::new();
        check_late_volume_conflict(&root, root.grant());
    }
    #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
    #[test]
    fn late_shared_volume_conflict_rolls_back_only_new_parts() {
        let root = Owned::new();
        #[cfg(windows)]
        crate::tests::set_acl(&root.0, "/grant:r", "*S-1-1-0:(OI)(CI)(M,DC)");
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&root.0, fs::Permissions::from_mode(0o770)).unwrap();
        }
        let grant = Grant::for_selected_creation(&root.0).unwrap();
        assert!(!grant.allows_replacement());
        check_late_volume_conflict(&root, grant);
    }
    fn check_late_volume_conflict(root: &Owned, grant: Arc<Grant>) {
        let mut workspace = grant.workspace(12).unwrap();
        let mut first = workspace.stage().unwrap();
        first.write_all(b"first part").unwrap();
        let mut second = workspace.stage().unwrap();
        second.write_all(b"second part").unwrap();
        first.finish().unwrap();
        second.finish().unwrap();
        let concurrent = root.0.join("a.zip.002");
        workspace.before_publish = Some(Box::new(move || {
            std::fs::write(concurrent, b"other editor").unwrap()
        }));
        let result = workspace.commit_set(
            vec![first, second],
            &[
                PortablePath::parse("a.zip.001").unwrap(),
                PortablePath::parse("a.zip.002").unwrap(),
            ],
        );
        let failure = result.unwrap_err();
        assert_eq!(failure.error, OutputError::Conflict);
        assert!(!failure.rollback_failed);
        assert!(!root.0.join("a.zip.001").exists());
        assert_eq!(
            std::fs::read(root.0.join("a.zip.002")).unwrap(),
            b"other editor"
        );
        workspace.cleanup().unwrap();
    }
    #[test]
    fn a_stage_from_another_transaction_is_never_published() {
        let root = Owned::new();
        let grant = root.grant();
        let mut first = grant.workspace(13).unwrap();
        let mut second = grant.workspace(14).unwrap();
        let mut foreign = first.stage().unwrap();
        foreign.write_all(b"foreign data").unwrap();
        let result = second.commit_set(
            vec![foreign],
            &[PortablePath::parse("foreign.zip.001").unwrap()],
        );
        assert_eq!(result.unwrap_err().error, OutputError::UnsafeTarget);
        assert!(!root.0.join("foreign.zip.001").exists());
        first.cleanup().unwrap();
        second.cleanup().unwrap();
    }
    #[test]
    fn unknown_staging_objects_preserve_journal_instead_of_recursive_deletion() {
        let root = Owned::new();
        let grant = root.grant();
        let workspace = grant.workspace(11).unwrap();
        let name = workspace.name.clone();
        fs::write(root.0.join(&name).join("unfamiliar"), b"do not delete").unwrap();
        assert_eq!(workspace.cleanup(), Err(OutputError::Io));
        assert!(root.0.join(&name).join("transaction").is_file());
        assert_eq!(
            fs::read(root.0.join(name).join("unfamiliar")).unwrap(),
            b"do not delete"
        );
    }
}

#[cfg(all(test, unix))]
mod link_tests {
    use super::*;
    use crate::tests::Owned;
    use std::fs;
    #[test]
    fn link_publication_is_exclusive_and_never_follows_an_existing_leaf() {
        let root = Owned::new();
        let outside = Owned::new();
        let sentinel = outside.0.join("sentinel");
        fs::write(&sentinel, b"unchanged").unwrap();
        let grant = root.grant();
        let mut work = grant.workspace(1).unwrap();
        std::os::unix::fs::symlink(&sentinel, root.0.join("link")).unwrap();
        assert!(
            work.commit_symlink(&PortablePath::parse("link").unwrap(), "safe")
                .is_err()
        );
        assert_eq!(fs::read(sentinel).unwrap(), b"unchanged");
        work.cleanup().unwrap();
    }
    #[test]
    fn parent_replacement_cannot_publish_link_into_an_external_directory() {
        let root = Owned::new();
        let outside = Owned::new();
        fs::create_dir(root.0.join("safe")).unwrap();
        let grant = root.grant();
        let mut work = grant.workspace(1).unwrap();
        let base = root.0.clone();
        let external = outside.0.clone();
        work.before_publish = Some(Box::new(move || {
            fs::rename(base.join("safe"), base.join("old-safe")).unwrap();
            std::os::unix::fs::symlink(external, base.join("safe")).unwrap();
        }));
        assert!(
            work.commit_symlink(&PortablePath::parse("safe/link").unwrap(), "file")
                .is_err()
        );
        assert_eq!(fs::read_dir(&outside.0).unwrap().count(), 0);
        assert_eq!(fs::read_dir(root.0.join("old-safe")).unwrap().count(), 0);
        work.cleanup().unwrap();
    }
}

#[cfg(test)]
mod scratch_tests {
    use super::*;
    #[test]
    fn stream_names_cannot_overwrite_the_lease_or_escape_the_private_directory() {
        let stream = StreamDirectory::new().unwrap();
        let root = stream.path().unwrap();
        let lease = root.parent().unwrap().join("lease");
        assert!(stream.named_file("../lease").is_err());
        assert!(stream.take_output("../lease").is_err());
        let mut input = stream.named_file("lease").unwrap();
        input.write_all(b"payload").unwrap();
        input.finish().unwrap();
        assert!(stream.named_file("lease").is_err());
        assert_eq!(std::fs::read(root.join("lease")).unwrap(), b"payload");
        drop(input);
        assert!(lease.exists());
        assert!(!root.join("lease").exists());
        stream.cleanup().unwrap();
        assert!(!root.parent().unwrap().exists());
    }

    #[test]
    fn leases_protect_live_indexes_and_reclaim_only_verified_crash_files() {
        const CHILD_ROOT: &str = "XDZIP_SCRATCH_CRASH_FIXTURE";
        if let Some(root) = std::env::var_os(CHILD_ROOT) {
            let root = PathBuf::from(root);
            let parent = Dir::open_ambient_dir(&root, cap_std::ambient_authority()).unwrap();
            let mut space = ScratchSpace::new_in(parent).unwrap();
            let mut file = space.file().unwrap();
            file.write_all(b"owned metadata").unwrap();
            space
                .lease
                .as_ref()
                .unwrap()
                .set_times(std::fs::FileTimes::new().set_modified(std::time::UNIX_EPOCH))
                .unwrap();
            std::fs::write(root.join("pending"), &space.name).unwrap();
            std::fs::rename(root.join("pending"), root.join("ready")).unwrap();
            let mut signal = [0];
            std::io::stdin().read_exact(&mut signal).unwrap();
            // The owned child exits without dropping its scratch owner or stage.
            std::process::exit(73);
        }
        let root = std::env::temp_dir().join(format!(
            "xdzip-scratch-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&root).unwrap();
        let parent = Dir::open_ambient_dir(&root, cap_std::ambient_authority()).unwrap();
        let minimum_age = std::time::Duration::from_secs(60);
        let expired = std::fs::FileTimes::new().set_modified(std::time::UNIX_EPOCH);
        struct ChildGuard(std::process::Child);
        impl Drop for ChildGuard {
            fn drop(&mut self) {
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }
        let mut child = ChildGuard(
            std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "target::scratch_tests::leases_protect_live_indexes_and_reclaim_only_verified_crash_files",
                    "--quiet",
                ])
                .env(CHILD_ROOT, &root)
                .stdin(std::process::Stdio::piped())
                .spawn()
                .unwrap(),
        );
        let start = std::time::Instant::now();
        while !root.join("ready").is_file() {
            assert!(
                child.0.try_wait().unwrap().is_none(),
                "crash fixture exited early"
            );
            assert!(
                start.elapsed() < std::time::Duration::from_secs(10),
                "crash fixture did not become ready"
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let name = std::fs::read_to_string(root.join("ready")).unwrap();
        ScratchSpace::reap(&parent, minimum_age).unwrap();
        assert!(parent.open_dir_nofollow(&name).is_ok());
        child.0.stdin.take().unwrap().write_all(b"x").unwrap();
        assert_eq!(child.0.wait().unwrap().code(), Some(73));
        ScratchSpace::reap(&parent, minimum_age).unwrap();
        if let Ok(remaining) = parent.open_dir_nofollow(&name) {
            let mut options = private_options();
            options.read(true).write(true);
            let lease = remaining.open_with("lease", &options).map(|f| f.into_std());
            let details = match lease {
                Ok(mut lease) => {
                    let age = lease
                        .metadata()
                        .and_then(|m| m.modified())
                        .ok()
                        .and_then(|t| std::time::SystemTime::now().duration_since(t).ok());
                    let private = private::check_confidential(&lease, false).is_ok();
                    let mut marker = [0; 16];
                    let marker_matches = lease.read_exact(&mut marker).is_ok()
                        && name.strip_prefix("xdzip-index-").is_some_and(|hex| {
                            marker
                                .iter()
                                .map(|b| format!("{b:02x}"))
                                .collect::<String>()
                                == hex
                        });
                    let lock = lease.try_lock();
                    format!(
                        "lease age={age:?}, private={private}, marker_matches={marker_matches}, lock={lock:?}"
                    )
                }
                Err(error) => format!("lease open failed: {error}"),
            };
            panic!("expired scratch directory was not reclaimed: {details}");
        }
        let mut space = ScratchSpace::new_in(parent.try_clone().unwrap()).unwrap();
        let name = space.name.clone();
        let dir = space.dir.as_ref().unwrap();
        let mut options = private_options();
        options.write(true).create_new(true);
        let unknown = dir.open_with("keep-unknown", &options).unwrap().into_std();
        let identity = FileIdentity::read(&unknown).unwrap();
        drop(unknown);
        space.lease.as_ref().unwrap().set_times(expired).unwrap();
        space.lease.take().unwrap().unlock().unwrap();
        ScratchSpace::reap(&parent, minimum_age).unwrap();
        assert!(parent.open_dir_nofollow(&name).is_ok());
        remove_known(space.dir.as_ref().unwrap(), "keep-unknown", identity).unwrap();
        space.cleanup().unwrap();
        std::fs::remove_file(root.join("ready")).unwrap();
        drop(parent);
        std::fs::remove_dir(root).unwrap();
    }
}
