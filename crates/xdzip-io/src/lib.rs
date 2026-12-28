//! Host-only output capabilities, private staging and whole-file publication.
//! Path syntax is not authority. Every relative operation is anchored to held directories.
mod identity;
mod input;
#[cfg(test)]
mod input_tests;
#[cfg(target_os = "linux")]
mod linux_shared;
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
mod macos_shared;
#[cfg(all(test, target_os = "macos"))]
mod macos_tests;
mod private;
mod target;
#[cfg(test)]
mod tests;
mod volume;
#[cfg(windows)]
#[allow(unsafe_code)]
mod windows_extraction;
#[cfg(windows)]
#[allow(unsafe_code)]
mod windows_origin;
pub use identity::{FileIdentity, FileVersion};
pub use input::{
    InputEntry, InputError, InputReader, InputSelection, InputTree, InspectedInput, ManifestRoot,
};
pub use target::{
    ArchiveUpdate, CacheItem, CommitReceipt, ExistingFile, ExtractionTarget, Grant, ScratchSpace,
    SetCommitError, Stage, StreamDirectory, Workspace, inspect_cache,
};
pub use volume::VolumeDirectory;
#[cfg(windows)]
pub use windows_origin::OriginZone;

/// Open a source without allowing a special file to block the caller.
/// Unix uses a nonblocking classification open before normal reads.
pub fn open_regular_readonly(path: &std::path::Path) -> std::io::Result<std::fs::File> {
    open_regular(path, false)
}

/// Read fixed host metadata without following a leaf symlink or reparse point.
/// This classifies a source only; callers still own directory authorization,
/// publisher authentication, version validation and bounded reads.
pub fn open_regular_nofollow(path: &std::path::Path) -> std::io::Result<std::fs::File> {
    open_regular(path, true)
}

fn open_regular(path: &std::path::Path, nofollow: bool) -> std::io::Result<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use rustix::fs::OFlags;
        use std::os::unix::fs::OpenOptionsExt;
        let flags = OFlags::NONBLOCK
            | if nofollow {
                OFlags::NOFOLLOW
            } else {
                OFlags::empty()
            };
        options.custom_flags(flags.bits() as i32);
    }
    #[cfg(windows)]
    if nofollow {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_FLAG_OPEN_REPARSE_POINT classifies the leaf itself, never its target.
        options.custom_flags(0x00200000);
    }
    classify_regular(options.open(path)?, nofollow)
}

fn classify_regular(file: std::fs::File, nofollow: bool) -> std::io::Result<std::fs::File> {
    let metadata = file.metadata()?;
    #[cfg(windows)]
    if nofollow {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes() & 0x400 != 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "reparse point is not fixed metadata",
            ));
        }
    }
    #[cfg(not(windows))]
    let _ = nofollow;
    if !metadata.is_file() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "source is not a regular file",
        ));
    }
    Ok(file)
}

#[cfg(test)]
mod source_tests {
    use super::open_regular_readonly;

    #[test]
    fn regular_source_opens_and_directory_is_rejected() {
        let root = std::env::temp_dir().join(format!(
            "xdzip-regular-source-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&root).unwrap();
        let file = root.join("archive.bin");
        std::fs::write(&file, b"source").unwrap();
        assert!(open_regular_readonly(&file).is_ok());
        assert!(open_regular_readonly(&root).is_err());
        std::fs::remove_file(file).unwrap();
        std::fs::remove_dir(root).unwrap();
    }
}

/// Stable filesystem failures without arbitrary OS strings or user paths.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OutputError {
    /// Permissions or an ordinary filesystem operation failed.
    Io,
    /// The account cannot open or create output in the selected destination.
    AccessDenied,
    /// A conflicting open handle or lock prevented the requested operation.
    Busy,
    /// The selected destination does not exist or its redirection is broken.
    TargetMissing,
    /// The selected destination is neither an ordinary directory nor an admitted alias.
    TargetType,
    /// The destination workspace could not be cleaned up after a check.
    Cleanup,
    /// Cancellation stopped destination reservation.
    Cancelled,
    /// Disk space was exhausted.
    NoSpace,
    /// A path is a link, special object, foreign-owned or broadly writable.
    UnsafeTarget,
    /// The granted root, parent or expected leaf changed.
    TargetChanged,
    /// A destination already exists; no overwrite occurred.
    Conflict,
    /// The native filesystem rejected ordinary filename punctuation before publication.
    NameRejected,
    /// The filesystem cannot provide the required publication primitive.
    Unsupported,
    /// Transaction or name admission budget was exceeded.
    Limit,
}
impl OutputError {
    /// Stable failure identifier for host interfaces.
    pub fn code(self) -> &'static str {
        match self {
            Self::Io => "output_io",
            Self::AccessDenied => "destination_access_denied",
            Self::Busy => "file_busy",
            Self::TargetMissing => "destination_missing",
            Self::TargetType => "destination_type",
            Self::Cleanup => "cleanup_error",
            Self::Cancelled => "cancelled",
            Self::NoSpace => "disk_full",
            Self::UnsafeTarget => "unsafe_target",
            Self::TargetChanged => "target_changed",
            Self::Conflict => "output_conflict",
            Self::NameRejected => "unsafe_name",
            Self::Unsupported => "unsupported_filesystem",
            Self::Limit => "resource_limit",
        }
    }
}
impl std::fmt::Display for OutputError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.code())
    }
}
pub(crate) fn leaf_failure(error: std::io::Error, leaf: &str) -> OutputError {
    if error.kind() == std::io::ErrorKind::PermissionDenied {
        return OutputError::AccessDenied;
    }
    if error.kind() == std::io::ErrorKind::InvalidInput
        && leaf.contains(xdzip_domain::path::DESTINATION_PUNCTUATION)
    {
        return OutputError::NameRejected;
    }
    failure(error)
}
impl std::error::Error for OutputError {}
/// Only report contention if the OS identified an incompatible open or lock.
pub fn file_busy(error: &std::io::Error) -> bool {
    #[cfg(windows)]
    if matches!(error.raw_os_error(), Some(32 | 33)) {
        return true;
    }
    matches!(
        error.kind(),
        std::io::ErrorKind::ResourceBusy | std::io::ErrorKind::ExecutableFileBusy
    )
}
pub(crate) fn failure(error: std::io::Error) -> OutputError {
    if file_busy(&error) {
        return OutputError::Busy;
    }
    match error.kind() {
        std::io::ErrorKind::AlreadyExists => OutputError::Conflict,
        std::io::ErrorKind::PermissionDenied => OutputError::AccessDenied,
        std::io::ErrorKind::StorageFull => OutputError::NoSpace,
        std::io::ErrorKind::Unsupported | std::io::ErrorKind::CrossesDevices => {
            OutputError::Unsupported
        }
        _ => OutputError::Io,
    }
}
