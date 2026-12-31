//! Preserve the admitted logical stream. PKZIP offsets have already been
//! normalized by Source. Independent RAR and cabinet disks are not streams.
use super::*;
use crate::source::Source;
use std::io::{Seek, SeekFrom};

/// Output of a whole, verified split ZIP or 7z. Existing leaves are never replaced.
pub struct VolumeOutput {
    /// Explicitly selected existing folder.
    pub target: String,
    /// Portable base archive name, without the numeric suffix.
    pub name: String,
    /// Zero joins the set. Positive sizes create numbered parts.
    pub volume_bytes: u64,
    /// Freeze the selected directory across admission and execution.
    pub target_identity: Option<xdzip_io::FileIdentity>,
}
impl VolumeOutput {
    pub(crate) fn bounded(&self) -> bool {
        self.target.len() + self.name.len() < 4096
            && Path::new(&self.target).is_absolute()
            && !self.target.contains('\0')
            && self.volume_bytes <= 24 * 1024 * 1024 * 1024
            && (self.volume_bytes == 0 || self.name.len() <= 250)
            && PortablePath::parse(&self.name).is_some_and(|p| p.parts().len() == 1)
    }
    pub(crate) fn bytes(&self) -> usize {
        self.name.capacity() + self.target.capacity()
    }
    pub(crate) fn accepts(&self, format: Format) -> bool {
        self.bounded()
            && self.name.to_ascii_lowercase().ends_with(match format {
                Format::Zip => ".zip",
                Format::SevenZip => ".7z",
                _ => return false,
            })
            && creation_format(&self.name) == Some(format)
    }
    /// The logical stage was reopened and decoded by the update worker.
    /// A flat set cannot be exchanged atomically, so refuse every existing group.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn publish_edit(
        &self,
        source: &Source,
        root: &Grant,
        work: &mut xdzip_io::Workspace,
        stage: &mut Stage,
        stats: &mut Snapshot,
        start: Instant,
        control: &Control,
        publish: &mut dyn FnMut(Snapshot),
    ) -> Result<(), &'static str> {
        let size = stage
            .verification_reader()
            .map_err(OutputError::code)?
            .metadata()
            .map_err(|_| "output_io")?
            .len();
        if size == 0 || size > 24 * 1024 * 1024 * 1024 || self.volume_bytes == 0 {
            return Err("resource_limit");
        }
        publish_volumes(
            VolumePlan {
                name: &self.name,
                limit: self.volume_bytes,
                conflict: ConflictPolicy::Overwrite,
                manifest: false,
                input: VolumeInput::Edited(source),
            },
            root,
            work,
            stage,
            stats,
            size,
            start,
            control,
            publish,
        )
    }
    pub(crate) fn publish(
        &self,
        source: &mut Source,
        stats: &mut Snapshot,
        start: Instant,
        control: &Control,
        publish: &mut dyn FnMut(Snapshot),
    ) -> Result<(), &'static str> {
        let check = || control.cancel.check().map_err(|_| "cancelled");
        check()?;
        let size = source.length();
        if size == 0
            || size > 24 * 1024 * 1024 * 1024
            || (self.volume_bytes != 0 && size.div_ceil(self.volume_bytes) > 1024)
        {
            return Err("resource_limit");
        }
        let root = Grant::for_selected_creation_with_sources(
            Path::new(&self.target),
            &source.identities().map_err(|_| "source_changed")?,
        )
        .map_err(OutputError::code)?;
        root.require_identity(self.target_identity)
            .map_err(OutputError::code)?;
        stats.leftovers = root.leftover_count() as u64;
        let mut work = root.workspace(stats.id).map_err(OutputError::code)?;
        let result = (|| {
            stats.current = self.name.clone();
            stats.status = Status::Verifying;
            emit(stats, start, publish);
            // The frozen source passed the full archive check. Re-read the
            // private copy before commit and compare all logical bytes.
            let mut stage = work.stage().map_err(OutputError::code)?;
            let mut buf = vec![0; 128 << 10];
            let mut expected = vec![0; buf.len()];
            source.seek(SeekFrom::Start(0)).map_err(|_| "source_io")?;
            let mut last = Instant::now();
            while stats.written_bytes < size {
                check()?;
                let n = (size - stats.written_bytes).min(buf.len() as u64) as usize;
                source.read_exact(&mut buf[..n]).map_err(|_| "source_io")?;
                stage
                    .write_all(&buf[..n])
                    .map_err(|e| xdzip_io_failure(e).code())?;
                stats.written_bytes += n as u64;
                if last.elapsed().as_millis() >= 100 {
                    emit(stats, start, publish);
                    last = Instant::now();
                }
            }
            #[cfg(windows)]
            if self.volume_bytes == 0
                && let Some(zone) = source.origin_zone().map_err(|_| "source_changed")?
            {
                stage.preserve_origin(zone).map_err(OutputError::code)?;
            }
            let mut reader = stage.verification_reader().map_err(OutputError::code)?;
            source.seek(SeekFrom::Start(0)).map_err(|_| "source_io")?;
            let mut remaining = size;
            while remaining != 0 {
                check()?;
                let n = remaining.min(buf.len() as u64) as usize;
                source
                    .read_exact(&mut expected[..n])
                    .map_err(|_| "source_io")?;
                reader
                    .read_exact(&mut buf[..n])
                    .map_err(|_| "integrity_error")?;
                if buf[..n] != expected[..n] {
                    return Err("integrity_error");
                }
                remaining -= n as u64;
            }
            if reader.read(&mut buf[..1]).map_err(|_| "integrity_error")? != 0 {
                return Err("integrity_error");
            }
            drop(reader);
            if self.volume_bytes != 0 {
                return publish_volumes(
                    VolumePlan {
                        name: &self.name,
                        limit: self.volume_bytes,
                        conflict: ConflictPolicy::Rename,
                        manifest: false,
                        input: VolumeInput::Checked(source),
                    },
                    &root,
                    &mut work,
                    &mut stage,
                    stats,
                    size,
                    start,
                    control,
                    publish,
                );
            }
            let mut path = PortablePath::parse(&self.name).ok_or("unsafe_name")?;
            if root.existing(&path).map_err(OutputError::code)?.is_some() {
                path = fresh_name(&root, &self.name, &control.cancel)?;
            }
            source.validate().map_err(|_| "source_changed")?;
            stats.target = root
                .display_path()
                .join(path.display())
                .to_string_lossy()
                .into_owned();
            control.begin_commit()?;
            stats.status = Status::Committing;
            emit(stats, start, publish);
            // The no-replace commit also rejects a destination that appeared
            // after naming. Never rename over a source or an existing file.
            let receipt = work.commit(stage, &path, None).map_err(OutputError::code)?;
            stats.cleanup_warning |= receipt.cleanup_warning;
            stats.committed_files = stats.files;
            stats.committed_bytes = stats.declared_bytes;
            stats.output_parts = 1;
            stats.record(&path.display(), size, "completed", "");
            control.mark_terminal();
            Ok(())
        })();
        stats.cleanup_warning |= work.cleanup().is_err();
        result
    }
}
