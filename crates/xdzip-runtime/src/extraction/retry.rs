//! A checkpoint describes the validated plan, never a write grant. Extraction is
//! serial, so each commit receipt or deliberate skip advances exactly one slot.
use super::{
    Job, Options, OutputRules, Snapshot, Status,
    names::{Claims, Names},
};
use crate::{Archive, source::SourceVersion};
use std::{path::PathBuf, sync::Arc};
use xdzip_codec_api::Cancellation;
use xdzip_io::{FileIdentity, Grant};

#[derive(Clone)]
pub(super) struct Destination {
    pub path: String,
    pub identity: FileIdentity,
    pub directories: Claims,
}

pub(crate) struct Retry {
    versions: Vec<SourceVersion>,
    source: PathBuf,
    encoding: Option<&'static str>,
    format: xdzip_codec_api::Format,
    ids: Vec<u64>,
    done: usize,
    options: Options,
    rules: OutputRules,
    base_identity: Option<FileIdentity>,
    destination: Option<Destination>,
    bytes: usize,
}
impl std::fmt::Debug for Retry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Retry")
            .field("remaining", &self.remaining())
            .finish_non_exhaustive()
    }
}
impl Job {
    pub(super) fn first_pending(&self) -> usize {
        self.resume.as_ref().map_or(0, |r| r.done)
    }
    pub(super) fn previous_target(&self) -> Option<&Destination> {
        self.resume
            .as_ref()
            .filter(|r| r.options.target == self.options.target)
            .and_then(|r| r.destination.as_ref())
    }
}
impl Retry {
    pub(crate) fn bytes(&self) -> usize {
        self.bytes
    }
    pub(crate) fn remaining(&self) -> usize {
        self.ids.len() - self.done
    }

    pub(super) fn capture(
        job: &Job,
        stats: &Snapshot,
        done: usize,
        grant: Option<&Grant>,
        names: Option<Names>,
    ) -> Option<Arc<Self>> {
        // A larger budget is one-shot, including when changing the retry target.
        if job.rules.large(job.format) || !matches!(stats.status, Status::Failed | Status::Cancelled)
            || stats.outcome_uncertain || stats.error == "source_changed"
            || job.temporary.is_some() || !job.open_path.is_empty()
            || done >= job.planned.len()
            // Link targets depend on the verified, complete output graph.
            || job.planned.iter().any(|p| job.rows[p.index].link)
        {
            return None;
        }
        let destination = match grant {
            Some(grant) => Some(Destination {
                path: stats.target.clone(),
                identity: grant.identity(),
                directories: names.map(|n| n.directories).unwrap_or_default(),
            }),
            None => job.previous_target().cloned(),
        };
        let versions = job.source.retry_versions();
        let source = job.source.display_path().to_owned();
        let ids = job
            .planned
            .iter()
            .map(|p| job.rows[p.index].id.get())
            .collect::<Vec<_>>();
        let bytes = size_of::<Self>()
            + ids.capacity() * size_of::<u64>()
            + versions.capacity() * size_of::<SourceVersion>()
            + source.capacity()
            + job.options.bytes()
            + job.rules.bytes()
            + destination.as_ref().map_or(0, |d| {
                d.path.capacity()
                    + d.directories
                        .iter()
                        .map(|(key, (path, _))| {
                            key.capacity()
                                + 160
                                + path
                                    .parts()
                                    .iter()
                                    .map(|s| size_of::<String>() + s.capacity())
                                    .sum::<usize>()
                        })
                        .sum::<usize>()
            });
        Some(Arc::new(Self {
            versions,
            source,
            encoding: job.source.retry_encoding(),
            format: job.format,
            ids,
            done,
            options: job.options.clone(),
            rules: job.rules.clone(),
            base_identity: job.target_identity,
            destination,
            bytes,
        }))
    }

    pub(crate) fn prepare(
        self: &Arc<Self>,
        archive: &Archive,
        target: String,
        identity: Option<FileIdentity>,
        cancel: &Cancellation,
    ) -> Result<Job, &'static str> {
        archive.source.validate().map_err(|_| "source_changed")?;
        if archive.format != self.format
            || archive.source.display_path() != self.source
            || archive.source.retry_encoding() != self.encoding
            || archive.source.retry_versions() != self.versions
        {
            return Err("source_changed");
        }
        let mut options = self.options.clone();
        if !target.is_empty() && self.destination.as_ref().is_none_or(|d| d.path != target) {
            options.target = target;
        }
        let same = self.options.target == options.target;
        let mut job = archive.extraction_with_rules(options, cancel, false, &self.rules)?;
        if job
            .planned
            .iter()
            .map(|p| job.rows[p.index].id.get())
            .ne(self.ids.iter().copied())
        {
            return Err("source_changed");
        }
        // A folder picked for retry can change while this job waits behind
        // another extraction. Bind the checked directory now and reopen it
        // again on the task worker before making any output.
        job.target_identity = if same {
            self.base_identity.or(identity)
        } else {
            let sources = archive.source.identities().map_err(|_| "source_changed")?;
            let root = xdzip_io::ExtractionTarget::inspect(
                std::path::Path::new(&job.options.target),
                &sources,
            )
            .map_err(xdzip_io::OutputError::code)?;
            root.require_identity(identity)
                .map_err(xdzip_io::OutputError::code)?;
            Some(root.identity())
        };
        job.resume = Some(Arc::clone(self));
        Ok(job)
    }
}
