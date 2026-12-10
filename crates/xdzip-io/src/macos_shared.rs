//! Native operations for explicitly selected shared APFS destinations.
use crate::{
    FileIdentity, OutputError, failure, private,
    target::{directory_file, extraction_failure, open_selected_directory},
};
use cap_fs_ext::DirExt;
use cap_std::{ambient_authority, fs::Dir};
use std::ffi::CString;
use std::fs::File;
use std::io;
use std::mem::MaybeUninit;
use std::os::fd::AsRawFd;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Component, Path, PathBuf};

pub(crate) fn open(path: &Path) -> io::Result<Dir> {
    // The system exposes these two fixed aliases for paths used by file pickers
    // and temporary directories. Resolve all other components without links.
    let path = if let Ok(rest) = path.strip_prefix("/var") {
        Path::new("/private/var").join(rest)
    } else if let Ok(rest) = path.strip_prefix("/tmp") {
        Path::new("/private/tmp").join(rest)
    } else {
        std::path::absolute(path)?
    };
    let mut dir = Dir::open_ambient_dir("/", ambient_authority())?;
    for part in path.components() {
        match part {
            Component::RootDir => {}
            Component::Normal(name) => dir = dir.open_dir_nofollow(name)?,
            _ => return Err(io::ErrorKind::InvalidInput.into()),
        }
    }
    Ok(dir)
}

pub(crate) fn check_target(file: &File) -> Result<(), OutputError> {
    let metadata = file.metadata().map_err(failure)?;
    let uid = rustix::process::geteuid().as_raw();
    if !metadata.is_dir() || (metadata.uid() != uid && metadata.uid() != 0) {
        return Err(OutputError::UnsafeTarget);
    }
    let mut info = MaybeUninit::<libc::statfs>::uninit();
    // SAFETY: the borrowed descriptor stays open and fstatfs initializes the
    // entire output struct on success.
    if unsafe { libc::fstatfs(file.as_raw_fd(), info.as_mut_ptr()) } != 0 {
        return Err(extraction_failure(io::Error::last_os_error()));
    }
    let info = unsafe { info.assume_init() };
    let apfs = info
        .f_fstypename
        .starts_with(&[b'a' as _, b'p' as _, b'f' as _, b's' as _, 0]);
    if !apfs
        || info.f_flags & libc::MNT_LOCAL as u32 == 0
        || info.f_flags & libc::MNT_IGNORE_OWNERSHIP as u32 != 0
    {
        return Err(OutputError::Unsupported);
    }
    // SAFETY: "." is NUL-terminated and resolves through the borrowed
    // descriptor. Effective access is a preflight; publication still uses the
    // actual filesystem operation and can fail independently.
    if unsafe {
        libc::faccessat(
            file.as_raw_fd(),
            c".".as_ptr(),
            libc::W_OK | libc::X_OK,
            libc::AT_EACCESS,
        )
    } != 0
    {
        return Err(extraction_failure(io::Error::last_os_error()));
    }
    Ok(())
}

/// Keep temporary plaintext in the user's private directory on the target volume.
pub(crate) struct StagingBase {
    pub(crate) dir: Dir,
    pub(crate) path: PathBuf,
    identity: FileIdentity,
}

impl StagingBase {
    pub(crate) fn select(_target: &Path, destination: &File) -> Result<Self, OutputError> {
        let path = std::path::absolute(std::env::temp_dir()).map_err(extraction_failure)?;
        let dir = open_selected_directory(&path).map_err(extraction_failure)?;
        let file = directory_file(&dir)?;
        private::check_confidential(&file, true)?;
        if destination.metadata().map_err(failure)?.dev() != file.metadata().map_err(failure)?.dev()
        {
            return Err(OutputError::Unsupported);
        }
        let identity = FileIdentity::read(&file).map_err(failure)?;
        Ok(Self {
            dir,
            path,
            identity,
        })
    }

    pub(crate) fn validate(&self) -> Result<(), OutputError> {
        let dir = open_selected_directory(&self.path).map_err(|_| OutputError::TargetChanged)?;
        let file = directory_file(&dir)?;
        if FileIdentity::read(&file).map_err(failure)? != self.identity {
            return Err(OutputError::TargetChanged);
        }
        private::check_confidential(&file, true)
    }
}

pub(crate) fn check_archive(file: &File) -> Result<(), OutputError> {
    let metadata = file.metadata().map_err(failure)?;
    if !metadata.is_file()
        || metadata.uid() != rustix::process::geteuid().as_raw()
        || metadata.nlink() != 1
    {
        return Err(OutputError::UnsafeTarget);
    }
    Ok(())
}

pub(crate) fn preserve_access(source: &File, stage: &File) -> Result<(), OutputError> {
    let metadata = source.metadata().map_err(failure)?;
    // SAFETY: both descriptors stay open. Only the new staging file changes;
    // an unavailable group or ACL copy stops before the archive is swapped.
    if metadata.gid() != stage.metadata().map_err(failure)?.gid()
        && unsafe { libc::fchown(stage.as_raw_fd(), !0, metadata.gid()) } != 0
    {
        return Err(extraction_failure(io::Error::last_os_error()));
    }
    stage
        .set_permissions(std::fs::Permissions::from_mode(metadata.mode() & 0o777))
        .map_err(extraction_failure)?;
    crate::private::preserve_archive_acl(source, stage)?;
    stage.sync_all().map_err(failure)
}

pub(crate) fn rename(from: &Dir, old: &str, to: &Dir, new: &str, exchange: bool) -> io::Result<()> {
    let old = CString::new(old).map_err(|_| io::ErrorKind::InvalidInput)?;
    let new = CString::new(new).map_err(|_| io::ErrorKind::InvalidInput)?;
    let operation = if exchange {
        libc::RENAME_SWAP
    } else {
        libc::RENAME_EXCL
    };
    // sys/stdio.h, available on the supported macOS versions.
    const RENAME_NOFOLLOW_ANY: libc::c_uint = 0x10;
    // SAFETY: both descriptors stay open, and the callers supply validated
    // single-component names. No links are traversed. APFS either performs
    // the requested atomic operation or leaves the two names unchanged.
    if unsafe {
        libc::renameatx_np(
            from.as_raw_fd(),
            old.as_ptr(),
            to.as_raw_fd(),
            new.as_ptr(),
            operation | RENAME_NOFOLLOW_ANY,
        )
    } == 0
    {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}
