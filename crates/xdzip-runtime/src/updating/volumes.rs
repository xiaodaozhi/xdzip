//! An edit of a plain numbered stream can only publish a separate, complete group.
use super::*;

/// Source changes authorized for a freshly named numbered output.
pub enum VolumeEdit {
    /// Add local inputs. Only explicit overwrite replaces a matching file.
    Add(Options),
    /// Remove or rename entries identified in the original session.
    Entries(EntryEditOptions),
}
impl VolumeEdit {
    pub(crate) fn bytes(&self) -> usize {
        match self {
            Self::Add(o) => o.bytes(),
            Self::Entries(o) => o.bytes(),
        }
    }
    pub(crate) fn bounded(&self) -> bool {
        match self {
            Self::Add(o) => {
                o.bounded() && matches!(o.conflict, ConflictPolicy::Ask | ConflictPolicy::Overwrite)
            }
            Self::Entries(o) => {
                o.bounded() && matches!(o.action, EntryEdit::Delete | EntryEdit::Rename(_))
            }
        }
    }
}

impl Archive {
    // Keep encrypted and split restrictions visible for ordinary in-place
    // operations. Only a new numbered copy may preserve supported protection.
    pub(crate) fn can_edit_volume_copy(&self) -> bool {
        self.volume_name().is_some()
            && (self.edit_restriction == 2
                || self.edit_restriction == 3 && protected_rewrite(self.format, &self.rows))
    }

    pub(crate) fn volume_edit_job(
        &self,
        edit: VolumeEdit,
        mut output: creation::VolumeOutput,
        selection: Option<Vec<xdzip_io::InputSelection>>,
        cancel: &Cancellation,
    ) -> Result<Job, &'static str> {
        if !self.can_edit_volume_copy()
            || !edit.bounded()
            || output.volume_bytes != 0
            || !output.accepts(self.format)
        {
            return Err("unsupported_feature");
        }
        output.volume_bytes = self.source.edit_volume_limit(cancel)?;
        if !output.bounded() {
            return Err("invalid_options");
        }
        let mut job = match edit {
            VolumeEdit::Add(options) => {
                let prefix = self.checked_prefix(&options, cancel)?;
                self.add_job(options, selection, prefix)?
            }
            VolumeEdit::Entries(options) => self.plan_entry_edit(options, cancel)?,
        };
        job.volume_output = Some(Box::new(output));
        Ok(job)
    }
}

// The session already established byte-for-byte numbered concatenation, not
// PKZIP disks. Expose the resulting seekable stream to single-archive writers.
// The original Source keeps its complete part map for reads and commit checks.
pub(super) struct Joined<'a>(pub(super) &'a mut Source);
impl Read for Joined<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.0.read(buf)
    }
}
impl std::io::Seek for Joined<'_> {
    fn seek(&mut self, pos: std::io::SeekFrom) -> std::io::Result<u64> {
        self.0.seek(pos)
    }
}
impl xdzip_codec_api::ReadSource for Joined<'_> {}
