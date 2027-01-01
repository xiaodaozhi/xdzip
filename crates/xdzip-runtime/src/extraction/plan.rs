use super::{MAX_FILE_BYTES, MAX_TASK_BYTES, Options};
use crate::{Archive, source::Source};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use unicode_normalization::UnicodeNormalization;
use xdzip_codec_api::{Cancellation, Entry};
use xdzip_domain::path::PortablePath;

pub(crate) struct Planned {
    pub index: usize,
    pub path: PortablePath,
    pub(super) link_target: Option<super::links::LinkTarget>,
}
pub(crate) struct Job {
    pub source: Source,
    pub password: Option<super::Password>,
    pub format: xdzip_codec_api::Format,
    pub rows: Arc<Vec<Entry>>,
    pub subset: bool,
    pub batches: Option<super::batch::Batches>,
    pub planned: Vec<Planned>,
    pub options: Options,
    pub rules: super::OutputRules,
    pub resume: Option<Arc<super::Retry>>,
    pub session: u64,
    pub links_pending: bool,
    pub temporary: Option<Arc<xdzip_io::Grant>>,
    pub target_identity: Option<xdzip_io::FileIdentity>,
    pub open_path: String,
}
/// Conservative key for fixed-name consumers and for protecting original names from suffixes.
pub(super) fn key(value: &str) -> String {
    value.nfd().flat_map(char::to_lowercase).collect()
}
pub(crate) fn prepare(
    archive: &Archive,
    options: &Options,
    cancel: &Cancellation,
    fixed_names: bool,
) -> Result<Vec<Planned>, &'static str> {
    prepare_with(
        archive,
        options,
        cancel,
        fixed_names,
        &super::OutputRules::default(),
    )
}
pub(super) fn selected<'a>(
    archive: &'a Archive,
    options: &Options,
    cancel: &Cancellation,
) -> Result<(&'a [u8], Vec<usize>), &'static str> {
    let mut resolved = options.clone();
    resolved.selected = archive.resolve_query_selectors(&options.selected, cancel)?;
    let options = &resolved;
    if archive.disk.is_some() {
        return Err("resource_limit");
    }
    if !options.bounded() {
        return Err("invalid_options");
    }
    let base = if options.all {
        &[][..]
    } else {
        archive
            .directory_prefix(&options.directory)
            .map_err(|_| "invalid_selection")?
    };
    let indices = member_indices(archive, &options.selected, options.all, cancel)?;
    Ok((base, indices))
}

pub(crate) fn member_indices(
    archive: &Archive,
    selectors: &[String],
    all: bool,
    cancel: &Cancellation,
) -> Result<Vec<usize>, &'static str> {
    let mut selected = BTreeSet::new();
    let mut prefixes = Vec::new();
    if !all {
        for id in selectors {
            cancel.check().map_err(|_| "cancelled")?;
            if id.starts_with('d') {
                prefixes.push(
                    archive
                        .directory_prefix(id)
                        .map_err(|_| "invalid_selection")?,
                );
            } else {
                let number = id.parse::<u64>().map_err(|_| "invalid_selection")?;
                let entry = archive
                    .rows
                    .binary_search_by_key(&number, |e| e.id.get())
                    .ok()
                    .and_then(|n| archive.rows.get(n))
                    .filter(|e| e.id.get() == number)
                    .ok_or("invalid_selection")?;
                selected.insert(entry.id);
                if entry.directory {
                    prefixes.push(entry.name_bytes());
                }
            }
        }
    }
    // An unresolved declaration can hide a descendant whose raw prefix differs
    // from a decoded directory. Refuse uncertain directory expansion, rather
    // than report success after silently omitting that record. Explicit files
    // remain selectable independently; no output grant has been acquired here.
    if !prefixes.is_empty()
        && archive
            .rows
            .iter()
            .any(|entry| entry.name_encoding == xdzip_codec_api::names::NameEncoding::Unresolved)
    {
        return Err("unresolved_filename_encoding");
    }
    // Prefix membership never scans 100,000 selectors for every physical row.
    let mut prefix_keys = BTreeSet::new();
    for prefix in prefixes {
        prefix_keys.insert(prefix);
    }
    let mut indices = Vec::new();
    for (index, entry) in archive.rows.iter().enumerate() {
        cancel.check().map_err(|_| "cancelled")?;
        let descendant = entry
            .name_bytes()
            .iter()
            .enumerate()
            .filter(|(_, b)| **b == b'/')
            .any(|(at, _)| prefix_keys.contains(&entry.name_bytes()[..=at]));
        if !all && !selected.contains(&entry.id) && !descendant {
            continue;
        }
        indices.push(index);
    }
    Ok(indices)
}
#[derive(Default)]
pub(super) struct Demand {
    pub total: u64,
    pub largest: u64,
}
impl Demand {
    pub fn exceeds_default(&self) -> bool {
        self.largest > MAX_FILE_BYTES || self.total > MAX_TASK_BYTES
    }
}
// Count even files that might be skipped. The conflict decision and
// destination contents may change between preview and the actual write.
pub(super) fn check_space(required: u64, available: Option<u64>) -> Result<(), &'static str> {
    match available {
        None => Err("space_unknown"),
        Some(free) if free < required => Err("disk_full"),
        Some(_) => Ok(()),
    }
}
pub(super) fn project(
    entry: &Entry,
    base: &[u8],
    options: &Options,
    rules: &super::OutputRules,
    demand: &mut Demand,
) -> Result<Option<PortablePath>, &'static str> {
    if rules.omits(entry.id.get()) {
        return Ok(None);
    }
    // Preserve the archive rejection reason before interpreting or stripping any name.
    let supported_link = (entry.format == xdzip_codec_api::Format::Zip
        && entry.unix_mode & 0o170000 == 0o120000)
        || (entry.format.descriptor().container == "tar" && entry.details.link_target.is_some());
    if entry.link && (!cfg!(unix) || !supported_link) {
        return Err("unsupported_link");
    }
    if entry.link && !rules.is_default() {
        return Err("unsupported_link");
    }
    if let Some(reason) = crate::task_interaction::entry_rejection(entry) {
        return Err(reason);
    }
    if !entry.size_known {
        return Err("unknown_size");
    }
    if entry.warning || (!entry.directory && !entry.payload_supported()) {
        return Err("unsupported_entry");
    }
    let relative = entry
        .name_bytes()
        .strip_prefix(base)
        .ok_or("invalid_selection")?;
    if relative.is_empty() && entry.directory {
        return Ok(None);
    }
    let text = std::str::from_utf8(relative).map_err(|_| "unsafe_name")?;
    let text = if entry.directory {
        text.strip_suffix('/').ok_or("unsafe_name")?
    } else {
        text
    };
    let path = PortablePath::parse_extraction(text).ok_or("unsafe_name")?;
    // Check the full untrusted spelling before dropping any component.
    if rules.excludes(&path, entry.directory) {
        return Ok(None);
    }
    let remove = if rules.flat {
        if entry.directory {
            return Ok(None);
        }
        path.parts().len() - 1
    } else {
        usize::from(rules.strip)
    };
    if remove >= path.parts().len() || (entry.directory && rules.mode == super::WriteMode::Update) {
        return Ok(None);
    }
    let path = if remove == 0 {
        path
    } else {
        PortablePath::parse_extraction(&path.parts()[remove..].join("/")).ok_or("unsafe_name")?
    };
    if !entry.directory {
        let (file_limit, task_limit) = rules.limits(entry.format);
        demand.largest = demand.largest.max(entry.size);
        demand.total = demand.total.saturating_add(entry.size);
        if entry.size > file_limit {
            return Err("file_quota");
        }
        if demand.total > task_limit {
            return Err("task_quota");
        }
        let format = entry.format.descriptor();
        let has_packed_size = entry.format == xdzip_codec_api::Format::Zip
            || (format.container == "single-file" && !format.filters.is_empty());
        if has_packed_size
            && !options.allow_high_ratio
            && entry.size > entry.packed_size.saturating_mul(1000)
            && entry.size > 1024 * 1024
        {
            return Err("high_ratio");
        }
    }
    Ok(Some(path))
}
pub(super) fn check_total(
    archive: &Archive,
    options: &Options,
    declared: u64,
) -> Result<(), &'static str> {
    // GZIP has no per-entry compressed sizes. Use the immutable whole-source
    // size for a conservative selected-output ratio gate; work quotas still apply.
    if (archive.format.descriptor().container == "tar"
        && !archive.format.descriptor().filters.is_empty()
        || matches!(
            archive.format,
            xdzip_codec_api::Format::TarGzip
                | xdzip_codec_api::Format::SevenZip
                | xdzip_codec_api::Format::Rar
                | xdzip_codec_api::Format::Cab
                | xdzip_codec_api::Format::Iso
                | xdzip_codec_api::Format::Udf
                | xdzip_codec_api::Format::Wim
                | xdzip_codec_api::Format::Vhd
                | xdzip_codec_api::Format::Vhdx
                | xdzip_codec_api::Format::Gho
        ))
        && !options.allow_high_ratio
        && declared > 1024 * 1024
        && declared > archive.source.length().saturating_mul(1000)
    {
        return Err("high_ratio");
    }
    Ok(())
}
pub(super) fn prepare_with(
    archive: &Archive,
    options: &Options,
    cancel: &Cancellation,
    fixed_names: bool,
    rules: &super::OutputRules,
) -> Result<Vec<Planned>, &'static str> {
    let (base, indices) = selected(archive, options, cancel)?;
    let mut result = Vec::new();
    let mut bytes = 0usize;
    let mut demand = Demand::default();
    for index in indices {
        cancel.check().map_err(|_| "cancelled")?;
        let Some(path) =
            project(&archive.rows[index], base, options, rules, &mut demand).map_err(|e| {
                if e == "unknown_size" {
                    "unsupported_entry"
                } else {
                    e
                }
            })?
        else {
            continue;
        };
        let display = path.display();
        bytes = bytes
            .checked_add(display.len())
            .filter(|n| *n <= 4 * 1024 * 1024)
            .ok_or("resource_limit")?;
        result.push(Planned {
            index,
            link_target: None,
            path,
        });
    }
    review_names(&mut result, &archive.rows, fixed_names, cancel)?;
    check_total(archive, options, demand.total)?;
    if rules.large(archive.format)
        && (fixed_names
            || !demand.exceeds_default()
            || result.iter().any(|p| archive.rows[p.index].link))
    {
        return Err("invalid_options");
    }
    // Encrypted link targets require an interactive task. Keep the whole graph private
    // until Preparing can authenticate all targets before any output capability is used.
    if !result
        .iter()
        .any(|p| archive.rows[p.index].link && archive.rows[p.index].encrypted)
    {
        super::links::prepare(archive, &mut result, cancel)?;
    }
    // No subsequent filesystem write may traverse an archive-created link.
    result.sort_by_key(|p| archive.rows[p.index].link);
    Ok(result)
}

pub(super) fn review_names(
    result: &mut [Planned],
    rows: &[Entry],
    fixed_names: bool,
    cancel: &Cancellation,
) -> Result<(), &'static str> {
    let mut mapped: BTreeMap<String, (String, bool)> = BTreeMap::new();
    let mut key_bytes = 0usize;
    for planned in result {
        cancel.check().map_err(|_| "cancelled")?;
        let parts = planned.path.parts();
        let mut spelling = String::new();
        for (at, part) in parts.iter().enumerate() {
            if at != 0 {
                spelling.push('/');
            }
            spelling.push_str(part);
            let canonical = if fixed_names {
                key(&spelling)
            } else {
                spelling.clone()
            };
            let directory = at + 1 < parts.len() || rows[planned.index].directory;
            if let Some((previous, was_dir)) = mapped.get(&canonical) {
                if *was_dir != directory || (directory && previous != &spelling) {
                    return Err("ambiguous_name");
                }
                if fixed_names && !directory && previous != &spelling {
                    spelling = previous.clone();
                }
            } else {
                key_bytes = key_bytes
                    .checked_add(canonical.len() + spelling.len())
                    .filter(|n| *n <= 8 * 1024 * 1024)
                    .ok_or("resource_limit")?;
                mapped.insert(canonical, (spelling.clone(), directory));
            }
        }
        if fixed_names {
            planned.path = PortablePath::parse(&spelling).ok_or("unsafe_name")?;
        }
    }
    Ok(())
}

impl Job {
    pub(super) fn ids(&self) -> impl Iterator<Item = u64> + '_ {
        self.batches
            .iter()
            .flat_map(|b| b.ids.iter().copied())
            .chain(self.planned.iter().map(|p| self.rows[p.index].id.get()))
    }
    pub(crate) fn retained_bytes(&self) -> usize {
        // Charge the full immutable snapshot conservatively even when Arc shares it.
        self.batches.as_ref().map_or(0, |b| b.bytes())
            + self
                .rows
                .iter()
                .map(|e| std::mem::size_of::<Entry>() + e.metadata_capacity())
                .sum::<usize>()
            + self
                .planned
                .iter()
                .map(|p| {
                    std::mem::size_of::<Planned>()
                        + p.link_target
                            .as_ref()
                            .map_or(0, super::links::LinkTarget::bytes)
                        + p.path
                            .parts()
                            .iter()
                            .map(|n| std::mem::size_of::<String>() + n.capacity())
                            .sum::<usize>()
                })
                .sum::<usize>()
            + self.options.bytes()
            + self.rules.bytes()
            + self.resume.as_ref().map_or(0, |r| r.bytes())
            + self.open_path.capacity()
            + self.source.retained_bytes()
            + self.password.as_ref().map_or(0, |p| p.expose().len())
    }
}
