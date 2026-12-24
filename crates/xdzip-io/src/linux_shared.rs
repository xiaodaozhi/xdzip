//! Native operations for explicitly selected shared Linux destinations.
use crate::{FileIdentity, OutputError, failure, target::extraction_failure};
use cap_fs_ext::DirExt;
use cap_std::{ambient_authority, fs::Dir};
use rustix::fs::{self, Mode, OFlags, RenameFlags, XattrFlags};
use rustix::io::Errno;
use std::fs::{File, Permissions};
use std::io;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Component, Path, PathBuf};

pub(crate) fn open(path: &Path) -> io::Result<Dir> {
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

/// Exercise the kernel's file-creation permission without leaving a name in
/// the selected directory. When unnamed files are unavailable, publication
/// itself determines whether this filesystem and name admit the write.
pub(crate) fn probe(dir: &Dir) -> Result<(), OutputError> {
    match fs::openat(
        dir,
        ".",
        OFlags::TMPFILE | OFlags::WRONLY | OFlags::CLOEXEC,
        Mode::RUSR | Mode::WUSR,
    ) {
        Ok(_) | Err(Errno::OPNOTSUPP | Errno::INVAL | Errno::NOSYS) => Ok(()),
        Err(Errno::ROFS) => Err(OutputError::AccessDenied),
        Err(error) => Err(extraction_failure(error.into())),
    }
}

/// Conflict checks need an identity even when the occupant's contents are
/// private to another account. Opening only the path also avoids opening a
/// device for I/O if the name changes after classification.
pub(crate) fn open_metadata(dir: &Dir, name: &str) -> io::Result<File> {
    fs::openat(
        dir,
        name,
        OFlags::PATH | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map(File::from)
    .map_err(Into::into)
}

/// A same-volume directory in which other users cannot move our staging
/// entries. Each actual workspace below it is independently private.
pub(crate) struct StagingBase {
    pub(crate) dir: Dir,
    pub(crate) path: PathBuf,
    identity: FileIdentity,
}

impl StagingBase {
    pub(crate) fn select(
        target: &Path,
        file: &File,
        check_write: bool,
    ) -> Result<Self, OutputError> {
        let device = file.metadata().map_err(failure)?.dev();
        let temp = std::path::absolute(std::env::temp_dir()).map_err(extraction_failure)?;
        for path in target
            .ancestors()
            .skip(1)
            .chain(std::iter::once(temp.as_path()))
        {
            let Ok(dir) = open(path) else { continue };
            let file = crate::target::directory_file(&dir)?;
            let metadata = file.metadata().map_err(failure)?;
            if metadata.dev() == device
                && protects_children(&metadata)
                && (!check_write || probe(&dir).is_ok())
            {
                return Ok(Self {
                    dir,
                    path: path.to_owned(),
                    identity: FileIdentity::read(&file).map_err(failure)?,
                });
            }
        }
        Err(OutputError::Unsupported)
    }

    pub(crate) fn validate(&self) -> Result<(), OutputError> {
        let current = open(&self.path).map_err(|_| OutputError::TargetChanged)?;
        let file = crate::target::directory_file(&current)?;
        if FileIdentity::read(&file).map_err(failure)? != self.identity
            || !protects_children(&file.metadata().map_err(failure)?)
        {
            return Err(OutputError::TargetChanged);
        }
        Ok(())
    }
}

fn protects_children(metadata: &std::fs::Metadata) -> bool {
    let uid = rustix::process::geteuid().as_raw();
    let owner = metadata.uid();
    let mode = metadata.mode();
    (owner == uid && mode & 0o022 == 0)
        || ((owner == uid || owner == 0) && mode & libc::S_ISVTX != 0)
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
    const ACL: &str = "system.posix_acl_access";
    let metadata = source.metadata().map_err(failure)?;
    if metadata.gid() != stage.metadata().map_err(failure)?.gid() {
        fs::fchown(
            stage,
            None,
            Some(rustix::process::Gid::from_raw(metadata.gid())),
        )
        .map_err(|error| extraction_failure(error.into()))?;
    }
    stage
        .set_permissions(Permissions::from_mode(metadata.mode() & 0o777))
        .map_err(extraction_failure)?;
    // Linux xattrs are at most 64 KiB. Copy the current ACL as one value and
    // remove any inherited staging ACL when the source has none.
    let mut bytes = vec![0; 65536];
    match fs::fgetxattr(source, ACL, &mut bytes[..]) {
        Ok(length) => fs::fsetxattr(stage, ACL, &bytes[..length], XattrFlags::empty())
            .map_err(|error| extraction_failure(error.into()))?,
        Err(Errno::NODATA | Errno::OPNOTSUPP) => match fs::fremovexattr(stage, ACL) {
            Ok(()) | Err(Errno::NODATA | Errno::OPNOTSUPP) => {}
            Err(error) => return Err(extraction_failure(error.into())),
        },
        Err(error) => return Err(extraction_failure(error.into())),
    }
    stage.sync_all().map_err(failure)
}

pub(crate) fn rename(from: &Dir, old: &str, to: &Dir, new: &str, exchange: bool) -> io::Result<()> {
    let flags = if exchange {
        RenameFlags::EXCHANGE
    } else {
        RenameFlags::NOREPLACE
    };
    fs::renameat_with(from, old, to, new, flags).map_err(Into::into)
}
