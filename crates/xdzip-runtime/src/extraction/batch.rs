//! One immutable physical selection. Pages bound the decoder's working set, while
//! the destination, quotas and conflict decisions belong to the entire job.
use super::{Options, OutputPlan, OutputRules, output_plan, plan};
use crate::{Archive, disk_index::DiskIndex};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    sync::Arc,
};
use xdzip_codec_api::{Cancellation, Entry, Format, MAX_ENTRIES, ScanError};
use xdzip_domain::path::PortablePath;
use xdzip_io::{ExtractionTarget, OutputError};

pub(crate) struct Batches {
    pub disk: Arc<DiskIndex>,
    pub ids: Vec<u64>,
    sizes: Vec<u64>,
    pub ends: Vec<usize>,
    base: Vec<u8>,
    demand: plan::Demand,
    duplicates: u64,
}
impl Batches {
    pub fn bytes(&self) -> usize {
        self.disk.retained_bytes()
            + self.base.capacity()
            + 8 * (self.ids.capacity() + self.sizes.capacity() + self.ends.capacity())
    }
    pub fn totals(&self, done: usize) -> (u64, u64) {
        self.sizes[done..]
            .iter()
            .filter(|&&n| n != u64::MAX)
            .fold((0, 0), |(files, total), n| (files + 1, total + n))
    }
    pub fn page(&self, at: usize, cancel: &Cancellation) -> Result<Vec<Entry>, &'static str> {
        self.disk
            .physical_page(at, xdzip_codec_zip::CHECK_PAGE, cancel)
            .map_err(|e| {
                if e == ScanError::Cancelled {
                    "cancelled"
                } else {
                    "source_io"
                }
            })
    }
    pub fn project(
        &self,
        entry: &Entry,
        options: &Options,
        rules: &OutputRules,
    ) -> Result<PortablePath, &'static str> {
        plan::project(entry, &self.base, options, rules, &mut Default::default())?
            .ok_or("source_changed")
    }
    pub fn prepare(
        archive: &Archive,
        options: &Options,
        rules: &OutputRules,
        cancel: &Cancellation,
    ) -> Result<Self, &'static str> {
        if archive.format != Format::Zip
            || archive.source.is_split()
            || !options.bounded()
            || options.shell_layout != 0
        {
            return Err("resource_limit");
        }
        let disk = archive.disk.as_ref().ok_or("invalid_selection")?.clone();
        let mut chosen = BTreeSet::new();
        let mut prefixes = BTreeSet::new();
        if !options.all {
            for selector in &options.selected {
                cancel.check().map_err(|_| "cancelled")?;
                if selector.starts_with('d') {
                    prefixes.insert(
                        archive
                            .index_prefix(selector)
                            .map_err(|_| "invalid_selection")?,
                    );
                } else {
                    let id = selector.parse().map_err(|_| "invalid_selection")?;
                    let row = disk.get(id).map_err(|_| "invalid_selection")?;
                    chosen.insert(id);
                    if row.directory {
                        prefixes.insert(row.name_bytes().to_vec());
                    }
                }
            }
        }
        let base = if options.all {
            Vec::new()
        } else {
            archive
                .index_prefix(&options.directory)
                .map_err(|_| "invalid_selection")?
        };
        let mut batch = Self {
            disk,
            ids: Vec::new(),
            sizes: Vec::new(),
            ends: Vec::new(),
            base,
            demand: Default::default(),
            duplicates: 0,
        };
        let mut names = BTreeMap::new();
        let (mut start, mut path_bytes, mut key_bytes, mut global) = (0, 0, 0, 0);
        for offset in (0..batch.disk.len()).step_by(xdzip_codec_zip::CHECK_PAGE) {
            for entry in batch.page(offset, cancel)? {
                if !prefixes.is_empty()
                    && entry.name_encoding == xdzip_codec_api::names::NameEncoding::Unresolved
                {
                    return Err("unresolved_filename_encoding");
                }
                let raw = entry.name_bytes();
                if !options.all
                    && !chosen.contains(&entry.id.get())
                    && !raw
                        .iter()
                        .enumerate()
                        .any(|(at, &b)| b == b'/' && prefixes.contains(&raw[..=at]))
                {
                    continue;
                }
                if entry.link {
                    return Err("unsupported_link");
                }
                let Some(path) =
                    plan::project(&entry, &batch.base, options, rules, &mut batch.demand)?
                else {
                    continue;
                };
                let mut spelling = String::new();
                let mut charge = 0;
                for (i, part) in path.parts().iter().enumerate() {
                    if i != 0 {
                        spelling.push('/');
                    }
                    spelling.push_str(part);
                    let dir = entry.directory || i + 1 < path.parts().len();
                    charge += 2 * spelling.len();
                    if let Some(&old) = names.get(&spelling) {
                        if old != dir {
                            return Err("ambiguous_name");
                        }
                        if !dir {
                            batch.duplicates += 1;
                        }
                    } else {
                        global += spelling.len() + 80;
                        if global > 128 * 1024 * 1024 {
                            return Err("resource_limit");
                        }
                        names.insert(spelling.clone(), dir);
                    }
                }
                if charge > 8 * 1024 * 1024 {
                    return Err("resource_limit");
                }
                if batch.ids.len() - start >= MAX_ENTRIES
                    || path_bytes + spelling.len() > 4 * 1024 * 1024
                    || key_bytes + charge > 8 * 1024 * 1024
                {
                    start = batch.ids.len();
                    batch.ends.push(start);
                    path_bytes = 0;
                    key_bytes = 0;
                }
                path_bytes += spelling.len();
                key_bytes += charge;
                batch.ids.push(entry.id.get());
                batch.sizes.push(if entry.directory {
                    u64::MAX
                } else {
                    entry.size
                });
            }
        }
        if batch.ids.is_empty() {
            return Err("invalid_selection");
        }
        if rules.batches && rules.large(archive.format) && !batch.demand.exceeds_default() {
            return Err("invalid_options");
        }
        batch.ends.push(batch.ids.len());
        archive.source.validate().map_err(|_| "source_changed")?;
        Ok(batch)
    }

    pub fn review(
        &self,
        archive: &Archive,
        options: &Options,
        identity: Option<xdzip_io::FileIdentity>,
        cancel: &Cancellation,
    ) -> Result<OutputPlan, &'static str> {
        let ids = archive.source.identities().map_err(|_| "source_changed")?;
        let target = ExtractionTarget::inspect(Path::new(&options.target), &ids)
            .map_err(OutputError::code)?;
        target
            .require_identity(identity)
            .map_err(OutputError::code)?;
        let folder = output_plan::wrapper(
            archive.source.name(),
            options,
            target.needs_isolated_folder(false),
            false,
        )?;
        let (prefix, _) = target
            .preview_folder(folder.as_ref(), false, || cancel.check().is_err())
            .map_err(OutputError::code)?;
        let available = target.available_bytes();
        target.validate().map_err(OutputError::code)?;
        archive.source.validate().map_err(|_| "source_changed")?;
        cancel.check().map_err(|_| "cancelled")?;
        Ok(OutputPlan {
            target: if prefix.is_empty() {
                options.target.clone()
            } else {
                Path::new(&options.target)
                    .join(prefix)
                    .to_string_lossy()
                    .into_owned()
            },
            entries: self.ids.len() as u64,
            batches: self.ends.len() as u64,
            conflicts: self.duplicates,
            declared: self.demand.total,
            largest: self.demand.largest,
            required: Some(self.demand.total),
            available,
            capacity: match plan::check_space(self.demand.total, available) {
                Err(code) => code,
                Ok(()) if self.demand.exceeds_default() => "confirm",
                Ok(()) => "batch",
            },
            ..Default::default()
        })
    }
}
