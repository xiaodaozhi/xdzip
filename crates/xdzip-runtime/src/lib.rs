//! First read-only session service. Called only on a bounded background worker.
#[cfg(test)]
mod aescrypt_tests;
#[cfg(test)]
mod alz_tests;
mod analysis;
#[cfg(test)]
mod arc_tests;
#[cfg(test)]
mod arj_tests;
#[cfg(test)]
mod asar_tests;
#[cfg(test)]
mod bh_tests;
#[cfg(test)]
mod brotli_tests;
pub mod catalog;
#[cfg(test)]
mod cfb_tests;
pub mod checking;
mod comparison;
#[cfg(test)]
mod compress_tests;
pub mod creation;
#[cfg(test)]
mod deb_tests;
pub mod discovery;
mod disk_index;
pub mod editor;
#[cfg(test)]
mod egg_tests;
mod exporting;
pub mod extraction;
mod formats;
pub mod hashing;
mod index;
mod inspection;
#[cfg(test)]
mod lha_tests;
pub mod listing;
pub mod navigation;
#[cfg(test)]
mod nsis_tests;
pub mod preview;
pub mod query;
mod recovery;
mod search;
pub use search::search_conditions;
pub mod service;
pub mod sfx;
mod source;
mod source_cab;
mod space_guard;
#[cfg(test)]
mod stream_tests;
mod task_interaction;
pub mod updating;
#[cfg(test)]
mod uu_tests;
mod volume_diagnostic;
mod wim;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use xdzip_codec_api::{Cancellation, Entry, ScanError};

use xdzip_domain::identity::{QueryGeneration, QueryId, SessionId, SnapshotRevision};
use xdzip_domain::query::{PageRequest, QueryKey};

static NEXT_SESSION: AtomicU64 = AtomicU64::new(1);

/// Immutable metadata snapshot backed by an owned read-only source handle.
pub struct Archive {
    source: source::Source,
    password: Option<extraction::Password>,
    format: xdzip_codec_api::Format,
    update_allowed: bool,
    protection_mode: u8,
    edit_restriction: u8,
    index: index::DirectoryIndex,
    cached_query: Option<query::QuerySnapshot>,
    wim_navigation_pending: bool,
    next_query: u64,
    rows: Arc<Vec<Entry>>,
    disk: Option<Arc<disk_index::DiskIndex>>,
    zip_comment: Option<Arc<xdzip_codec_zip::ArchiveComment>>,
    payload_subset: bool,
    key: QueryKey,
    directories: Option<Vec<navigation::Directory>>,
}
enum ScanMode {
    Parent(String),
    Catalog,
    Complete,
    Interactive,
}

impl Archive {
    /// Open a user-selected regular file; complete the scan before publishing any rows.
    /// Length/mtime checks are best-effort mutation detection, not an atomic source snapshot.
    pub fn open(path: &Path, control: &Cancellation) -> Result<Self, ScanError> {
        Self::open_with_password(path, control, None)
    }
    /// Admit password-dependent archives without exposing a partial metadata snapshot.
    pub fn open_with_password(
        path: &Path,
        control: &Cancellation,
        password: Option<extraction::Password>,
    ) -> Result<Self, ScanError> {
        control.check()?;
        Self::scan_source(
            path,
            control,
            password,
            ScanMode::Complete,
            None,
            None,
            None,
        )
    }
    fn scan_source(
        path: &Path,
        control: &Cancellation,
        password: Option<extraction::Password>,
        mode: ScanMode,
        verification: Option<(u64, &str)>,
        encoding: Option<&'static str>,
        recovery_hint: Option<&mut bool>,
    ) -> Result<Self, ScanError> {
        let mut source = if let Some((size, digest)) = verification {
            // Managed updates use single-volume archives. Authenticate the same
            // source instance the decoder will use before any format probing.
            let file = xdzip_io::open_regular_nofollow(path).map_err(|_| ScanError::Io)?;
            let version = source::SourceVersion::read(&file)?;
            let mut source = source::Source::new(file, path.to_owned(), version);
            source.authenticate(size, digest, control)?;
            source
        } else if let ScanMode::Parent(parent) = &mode {
            source::Source::open_with_parent(path, control, Some(parent))?
        } else {
            source::Source::open(path, control)?
        };
        source.set_filename_encoding(encoding);
        let mut format = formats::detect(&mut source, control)?;
        let browse = !matches!(mode, ScanMode::Catalog);
        if matches!(mode, ScanMode::Interactive | ScanMode::Parent(_))
            && matches!(
                format,
                xdzip_codec_api::Format::Wim
                    | xdzip_codec_api::Format::Vhd
                    | xdzip_codec_api::Format::Vhdx
                    | xdzip_codec_api::Format::Gho
            )
        {
            source.wim_images = Some(vec![]);
        }
        if format != xdzip_codec_api::Format::Pea
            && password
                .as_ref()
                .is_some_and(|value| !value.pea_keyfile().is_empty())
        {
            return Err(ScanError::Unsupported);
        }
        if verification.is_some()
            && !matches!(
                format,
                xdzip_codec_api::Format::Zip | xdzip_codec_api::Format::TarGzip
            )
        {
            return Err(ScanError::Invalid);
        }
        let tar_identified = format == xdzip_codec_api::Format::Tar
            && formats::recognized_tar(&mut source, control)?;
        let scanned = if format == xdzip_codec_api::Format::Zip {
            Self::scan_zip(&mut source, control)
        } else if matches!(
            format,
            xdzip_codec_api::Format::Wim
                | xdzip_codec_api::Format::Vhd
                | xdzip_codec_api::Format::Vhdx
                | xdzip_codec_api::Format::Gho
        ) {
            let requested = source.wim_images.take();
            wim::scan(
                &mut source,
                control,
                requested,
                None,
                format,
                password.as_ref(),
            )
        } else if verification.is_none()
            && !source.is_split()
            && matches!(
                format,
                xdzip_codec_api::Format::Tar
                    | xdzip_codec_api::Format::TarGzip
                    | xdzip_codec_api::Format::TarXz
                    | xdzip_codec_api::Format::TarZstd
            )
        {
            Self::scan_tar_index(format, &mut source, control)
        } else {
            formats::scan(&mut format, &mut source, control, password.as_ref())
                .map(|rows| (rows, None, None))
        };
        // Preserve validated self-extracting ZIP sources without using the suffix.
        // Budget/cancel/unsupported failures are authoritative and never retried.
        let scanned = if format == xdzip_codec_api::Format::Tar
            && tar_identified
            && matches!(&scanned, Err(ScanError::Invalid))
        {
            match formats::discover_ambiguous_tar(&mut source, control) {
                Ok(Some((candidate, rows))) => {
                    format = candidate;
                    Ok((rows, None, None))
                }
                Ok(None) | Err(ScanError::Invalid | ScanError::Unsupported) => scanned,
                Err(error) => return Err(error),
            }
        } else if format == xdzip_codec_api::Format::Tar
            && !tar_identified
            && matches!(&scanned, Err(ScanError::Invalid))
        {
            match Self::scan_zip(&mut source, control) {
                Ok(rows) => {
                    format = xdzip_codec_api::Format::Zip;
                    Ok(rows)
                }
                Err(ScanError::Invalid) => {
                    if let Some((candidate, rows)) = formats::discover_weak(&mut source, control)? {
                        format = candidate;
                        Ok((rows, None, None))
                    } else {
                        scanned
                    }
                }
                Err(_) => scanned,
            }
        } else {
            scanned
        };
        control.check()?;
        source.validate()?;
        // Use the detected format and the same validated source. An invalid
        // fallback probe on an unknown file is not evidence of a damaged ZIP.
        if let Some(hint) = recovery_hint {
            *hint = matches!(scanned, Err(ScanError::Invalid))
                && format == xdzip_codec_api::Format::Zip
                && !source.is_split()
                && source.length() <= xdzip_codec_zip::recovery::MAX_SOURCE
                && path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"));
        }
        let (rows, disk, zip_comment) = scanned?;
        if encoding.is_some()
            && !matches!(
                format,
                xdzip_codec_api::Format::Zip | xdzip_codec_api::Format::Pea
            )
            && format.descriptor().container != "tar"
        {
            return Err(ScanError::Unsupported);
        }
        if source.is_split()
            && !(format == xdzip_codec_api::Format::Alz && source.is_alz_split())
            && !(format == xdzip_codec_api::Format::Egg && source.is_egg_split())
            && !(format == xdzip_codec_api::Format::Pea && source.is_pea_split())
            && !matches!(
                format,
                xdzip_codec_api::Format::Zip
                    | xdzip_codec_api::Format::SevenZip
                    | xdzip_codec_api::Format::Rar
                    | xdzip_codec_api::Format::Cab
                    | xdzip_codec_api::Format::Gho
                    | xdzip_codec_api::Format::Wim
                    | xdzip_codec_api::Format::Vhd
                    | xdzip_codec_api::Format::Vhdx
            )
        {
            return Err(ScanError::Unsupported);
        }
        let key = Self::new_key()?;
        let directories = if browse {
            match disk.as_ref().map_or_else(
                || navigation::build(&rows, control),
                |disk| disk.directories(control),
            ) {
                Ok(nodes) => Some(nodes),
                Err(ScanError::Limit) => None,
                Err(error) => return Err(error),
            }
        } else {
            None
        };
        control.check()?;
        let index = if browse && disk.is_none() {
            index::DirectoryIndex::build(&rows, directories.as_deref(), control)?
        } else {
            Default::default()
        };
        let protected = updating::protected_rewrite(format, &rows);
        let edit_restriction = u8::from(
            (source.is_split() || !protected)
                && (password.is_some() || rows.iter().any(|r| r.encrypted)),
        ) | (u8::from(source.is_split()) << 1)
            | (u8::from(rows.iter().any(|r| {
                r.link
                    || r.details.hard_link_target.is_some()
                    || r.warning
                    || r.details.sparse
                    || (!r.directory && !r.payload_supported())
            })) << 2);
        let edit_restriction = edit_restriction | (u8::from(!format.descriptor().rewrite) << 2);
        let edit_restriction =
            edit_restriction | (u8::from(disk.is_some() || encoding.is_some()) << 2);
        let edit_restriction = edit_restriction
            | (u8::from(
                format == xdzip_codec_api::Format::SevenZip
                    && rows.iter().any(|row| {
                        xdzip_domain::path::archive_components(row.name_bytes(), row.directory)
                            .is_none()
                    }),
            ) << 2);
        let edit_restriction = edit_restriction
            | (u8::from(
                format == xdzip_codec_api::Format::Zip
                    && !protected
                    && rows
                        .iter()
                        .any(|row| !xdzip_codec_zip::rewritable_method(row.method)),
            ) << 2);
        let edit_restriction = if format == xdzip_codec_api::Format::Lha && edit_restriction == 0 {
            let allowed = xdzip_codec_lha::LhaCodec::rewrite_allowed(&mut source, control)?;
            source.validate()?;
            u8::from(!allowed) << 2
        } else {
            edit_restriction
        };
        let edit_restriction = if format == xdzip_codec_api::Format::Iso && edit_restriction == 0 {
            let layout = xdzip_codec_optical::IsoLayout::inspect(&mut source, &rows, control)?;
            source.validate()?;
            u8::from(layout.is_none()) << 2
        } else {
            edit_restriction
        };
        let update_allowed = edit_restriction == 0;
        Ok(Self {
            protection_mode: if update_allowed
                && !source.nested()
                && matches!(
                    format,
                    xdzip_codec_api::Format::Zip | xdzip_codec_api::Format::SevenZip
                )
                && rows.iter().any(|r| !r.directory && r.size > 0)
            {
                if protected { 2 } else { 1 }
            } else {
                0
            },
            update_allowed,
            edit_restriction,
            directories,
            source,
            password,
            format,
            index,
            cached_query: None,
            wim_navigation_pending: false,
            next_query: 0,
            rows: Arc::new(rows),
            disk,
            zip_comment,
            payload_subset: false,
            key,
        })
    }
    fn new_key() -> Result<QueryKey, ScanError> {
        let next = NEXT_SESSION
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
            .map_err(|_| ScanError::Limit)?;
        Ok(QueryKey {
            session: SessionId::try_from(next).map_err(|_| ScanError::Limit)?,
            query: QueryId::try_from(next).map_err(|_| ScanError::Limit)?,
            generation: QueryGeneration::try_from(1).map_err(|_| ScanError::Limit)?,
            revision: SnapshotRevision::try_from(1).map_err(|_| ScanError::Limit)?,
        })
    }
    fn scan_tar_index(
        format: xdzip_codec_api::Format,
        source: &mut source::Source,
        control: &Cancellation,
    ) -> Result<ScannedIndex, ScanError> {
        let codec = xdzip_codec_tar::TarCodec::for_format(format).ok_or(ScanError::Unsupported)?;
        let mut index = None;
        let limits = xdzip_codec_api::ScanLimits {
            entries: xdzip_codec_api::MAX_INDEX_ENTRIES,
            total_name_bytes: 128 * 1024 * 1024,
            display_name_bytes: 128 * 1024 * 1024,
            ..formats::limits(format)
        };
        let rows = codec.scan_for_browse(source, control, limits, &mut |entry| {
            if index.is_none() {
                index = Some(disk_index::Builder::new()?);
            }
            index.as_mut().ok_or(ScanError::Io)?.push(&entry)
        })?;
        Ok((
            rows,
            index.map(disk_index::Builder::finish).transpose()?,
            None,
        ))
    }
    fn scan_zip(
        source: &mut source::Source,
        control: &Cancellation,
    ) -> Result<ScannedIndex, ScanError> {
        let mut rows = Vec::new();
        let mut disk = None;
        let mut retained = 0;
        let limits = xdzip_codec_api::ScanLimits {
            entries: xdzip_codec_api::MAX_INDEX_ENTRIES,
            total_name_bytes: 128 * 1024 * 1024,
            display_name_bytes: 128 * 1024 * 1024,
            read_bytes: 512 * 1024 * 1024,
            ..Default::default()
        };
        let comment =
            xdzip_codec_zip::ZipCodec.scan_index(source, control, limits, &mut |entry| {
                retained += std::mem::size_of::<Entry>() + entry.metadata_capacity();
                if disk.is_none()
                    && (retained > disk_index::HOT_BYTES
                        || rows.len() >= xdzip_codec_api::MAX_ENTRIES)
                {
                    let mut builder = disk_index::Builder::new()?;
                    for entry in rows.drain(..) {
                        control.check()?;
                        builder.push(&entry)?;
                    }
                    rows.shrink_to_fit();
                    disk = Some(builder);
                }
                if let Some(builder) = disk.as_mut() {
                    builder.push(&entry)?;
                } else {
                    rows.push(entry);
                }
                Ok(())
            })?;
        Ok((
            rows,
            disk.map(disk_index::Builder::finish).transpose()?,
            Some(Arc::new(comment)),
        ))
    }
    /// Private metadata bytes held on disk for this session, reclaimed when the session drops.
    pub fn index_disk_bytes(&self) -> u64 {
        self.disk.as_deref().map_or(0, disk_index::DiskIndex::bytes)
    }
    /// Copy one validated physical record without retaining the whole disk index in memory.
    pub fn entry(&self, id: u64) -> Result<Entry, ScanError> {
        self.source.validate()?;
        if let Some(disk) = &self.disk {
            disk.get(id)
        } else {
            id.checked_sub(1)
                .and_then(|n| usize::try_from(n).ok())
                .and_then(|n| self.rows.get(n))
                .cloned()
                .ok_or(ScanError::Invalid)
        }
    }
    fn task_view(
        &self,
        selected: &[String],
        all: bool,
        directory: &str,
        control: &Cancellation,
    ) -> Result<Self, &'static str> {
        let disk = self.disk.as_ref().ok_or("invalid_selection")?;
        if !matches!(
            self.format,
            xdzip_codec_api::Format::Zip
                | xdzip_codec_api::Format::Wim
                | xdzip_codec_api::Format::Vhd
                | xdzip_codec_api::Format::Vhdx
                | xdzip_codec_api::Format::Gho
        ) || (all && self.len() > xdzip_codec_api::MAX_ENTRIES)
        {
            return Err("resource_limit");
        }
        let mut ids = std::collections::BTreeSet::new();
        let mut prefixes = std::collections::BTreeSet::new();
        for selector in selected {
            control.check().map_err(|_| "cancelled")?;
            if selector.starts_with('d') {
                prefixes.insert(
                    self.index_prefix(selector)
                        .map_err(|_| "invalid_selection")?,
                );
            } else {
                let id = selector.parse::<u64>().map_err(|_| "invalid_selection")?;
                let entry = disk.get(id).map_err(|_| "invalid_selection")?;
                ids.insert(id);
                if entry.directory {
                    prefixes.insert(entry.name_bytes().to_vec());
                }
            }
        }
        let context = if directory.is_empty() || directory.starts_with('d') {
            0
        } else {
            directory.parse().map_err(|_| "invalid_selection")?
        };
        let mut rows = Vec::new();
        let mut bytes = 0;
        let mut unresolved = false;
        disk.each(control, &mut |entry| {
            unresolved |= entry.name_encoding == xdzip_codec_api::names::NameEncoding::Unresolved;
            let descendant = entry
                .name_bytes()
                .iter()
                .enumerate()
                .filter(|(_, b)| **b == b'/')
                .any(|(at, _)| prefixes.contains(&entry.name_bytes()[..=at]));
            if all || ids.contains(&entry.id.get()) || entry.id.get() == context || descendant {
                // Display-only properties do not participate in payload identity or task planning.
                let mut task_entry = entry.clone();
                if self.format == xdzip_codec_api::Format::Zip {
                    task_entry.details = Default::default();
                }
                bytes += std::mem::size_of::<Entry>() + task_entry.metadata_capacity();
                if rows.len() >= xdzip_codec_api::MAX_ENTRIES || bytes > disk_index::HOT_BYTES {
                    return Err(ScanError::Limit);
                }
                rows.push(task_entry);
            }
            Ok(())
        })
        .map_err(|e| {
            if e == ScanError::Cancelled {
                "cancelled"
            } else {
                "resource_limit"
            }
        })?;
        if !prefixes.is_empty() && unresolved {
            return Err("unresolved_filename_encoding");
        }
        Ok(Self {
            source: self.source.fork().map_err(|_| "source_changed")?,
            password: self.password.clone(),
            format: self.format,
            protection_mode: 0,
            update_allowed: false,
            edit_restriction: self.edit_restriction,
            index: index::DirectoryIndex {
                children: std::collections::BTreeMap::new(),
            },
            cached_query: None,
            wim_navigation_pending: false,
            next_query: 0,
            rows: Arc::new(rows),
            disk: None,
            zip_comment: None,
            payload_subset: self.format == xdzip_codec_api::Format::Zip,
            key: self.key,
            directories: self.directories.clone(),
        })
    }
    /// Display suggestion for the same-folder extraction option, never output authority.
    pub fn output_folder(&self) -> &str {
        self.source.name()
    }
    /// Actual capability determined by validated source contents.
    pub fn format(&self) -> xdzip_codec_api::Format {
        self.format
    }
    /// Complete navigation nodes, or None if the separate navigation budget was exceeded.
    pub fn directories(&self) -> Option<&[navigation::Directory]> {
        self.directories.as_deref()
    }
    /// Exact physical count, including duplicate names and explicit directories.
    pub fn len(&self) -> usize {
        self.disk
            .as_deref()
            .map_or(self.rows.len(), disk_index::DiskIndex::len)
    }
    /// Whether this is a valid empty archive.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    /// Immutable identity associated with every page of this scan.
    pub fn key(&self) -> QueryKey {
        self.key
    }
    /// Inspect metadata for selected physical IDs. This does not open any output file.
    pub fn preflight(
        &self,
        selected: &[xdzip_domain::identity::EntryId],
        control: &Cancellation,
    ) -> Result<xdzip_extract_plan::Report, ScanError> {
        self.source.validate()?;
        let view;
        let rows = if self.disk.is_some() {
            if selected.len() > xdzip_codec_api::MAX_ENTRIES {
                return Err(ScanError::Limit);
            }
            let ids = selected
                .iter()
                .map(|id| id.get().to_string())
                .collect::<Vec<_>>();
            view = self.task_view(&ids, false, "", control).map_err(|e| {
                if e == "cancelled" {
                    ScanError::Cancelled
                } else {
                    ScanError::Limit
                }
            })?;
            view.rows.as_ref()
        } else {
            self.rows.as_ref()
        };
        let result = xdzip_extract_plan::inspect(rows, selected, control)?;
        self.source.validate()?;
        Ok(result)
    }
    /// Filter an immutable snapshot by an explicit safe directory and literal name text.
    /// Directory scope includes descendants; it never resolves a host filesystem path.
    pub fn browse(
        &self,
        directory: &str,
        text: &str,
        offset: u64,
        limit: u64,
        control: &Cancellation,
    ) -> Result<(usize, Vec<&Entry>), ScanError> {
        self.browse_sorted(directory, text, offset, limit, 0, control)
    }
    /// Directories precede files; sort the full matching snapshot before slicing a page.
    /// Codes: 0 physical order within each group,
    /// 1/2 name, 3/4 original size, 5/6 packed size, 7/8 method, 9/10 type, 11/12 local modification date; odd ascending.
    /// Names use Unicode scalar lexical order; ties retain ascending physical identity.
    pub fn browse_sorted(
        &self,
        directory: &str,
        text: &str,
        offset: u64,
        limit: u64,
        sort: u8,
        control: &Cancellation,
    ) -> Result<(usize, Vec<&Entry>), ScanError> {
        control.check()?;
        let request = PageRequest::new(self.key, offset, limit).map_err(|_| ScanError::Limit)?;
        if directory.len() > 4096 || text.len() > 1024 || sort > 12 {
            return Err(ScanError::Limit);
        }
        if self.disk.is_some() {
            return Err(ScanError::Limit);
        }
        let mut rows = self.matching_physical(directory, text, control)?;
        let count = rows.len();
        // Sorting is bounded by the admitted 100,000 records. Check cancellation on
        // both sides; changing comparator behavior during cancellation is invalid.
        control.check()?;
        if sort == 0 {
            rows.sort_unstable_by_key(|entry| (entry_sort_group(entry, sort), entry.id.get()));
        } else if sort == 9 {
            rows.sort_by_cached_key(|entry| (entry_type_key(entry), entry.id.get()));
        } else if sort == 10 {
            rows.sort_by_cached_key(|entry| {
                let (file, category) = entry_type_key(entry);
                (file, std::cmp::Reverse(category), entry.id.get())
            });
        } else {
            rows.sort_unstable_by(|a, b| {
                let group = entry_sort_group(a, sort).cmp(&entry_sort_group(b, sort));
                if group != std::cmp::Ordering::Equal {
                    return group;
                }
                let order = match sort {
                    1 | 2 => catalog::name_order(&a.display_name, &b.display_name),
                    3 | 4 => a.size.cmp(&b.size),
                    5 | 6 => a.packed_size.cmp(&b.packed_size),
                    7 | 8 => a.method.cmp(&b.method),
                    _ => a.modified_dos.cmp(&b.modified_dos),
                };
                let order = if sort.is_multiple_of(2) {
                    order.reverse()
                } else {
                    order
                };
                order.then_with(|| a.id.get().cmp(&b.id.get()))
            });
        }
        control.check()?;
        if offset > count as u64 {
            return Err(ScanError::Limit);
        }
        Ok((
            count,
            rows.into_iter()
                .skip(request.offset() as usize)
                .take(usize::from(request.limit()))
                .collect(),
        ))
    }
    fn matching_physical(
        &self,
        directory: &str,
        text: &str,
        control: &Cancellation,
    ) -> Result<Vec<&Entry>, ScanError> {
        let prefix = self.directory_prefix(directory)?;
        let filter = search::Search::parse(text)?;
        let mut rows = Vec::new();
        for entry in self.rows.iter() {
            control.check()?;
            if entry.name_bytes().starts_with(prefix)
                && (prefix.is_empty() || entry.name_bytes() != prefix)
                && (text.is_empty() || filter.matches(entry.into()))
            {
                rows.push(entry);
            }
        }
        Ok(rows)
    }

    fn index_prefix(&self, directory: &str) -> Result<Vec<u8>, ScanError> {
        if self.disk.is_some() && !directory.is_empty() && !directory.starts_with('d') {
            let entry = self.entry(directory.parse().map_err(|_| ScanError::Invalid)?)?;
            if !entry.directory || entry.warning || !entry.name_bytes().ends_with(b"/") {
                return Err(ScanError::Invalid);
            }
            return Ok(entry.name_bytes().to_vec());
        }
        Ok(self.directory_prefix(directory)?.to_vec())
    }
    fn directory_prefix(&self, directory: &str) -> Result<&[u8], ScanError> {
        let prefix = if directory.is_empty() {
            &[][..]
        } else if let Some(id) = directory.strip_prefix('d') {
            let id = id.parse::<u64>().map_err(|_| ScanError::Invalid)?;
            self.directories
                .as_ref()
                .and_then(|nodes| {
                    id.checked_sub(1)
                        .and_then(|at| usize::try_from(at).ok())
                        .and_then(|at| nodes.get(at))
                        .filter(|node| node.id == id)
                })
                .ok_or(ScanError::Invalid)?
                .path
                .as_bytes()
        } else {
            let id = directory.parse::<u64>().map_err(|_| ScanError::Invalid)?;
            let entry = self
                .rows
                .binary_search_by_key(&id, |e| e.id.get())
                .ok()
                .and_then(|at| self.rows.get(at))
                .filter(|entry| entry.id.get() == id)
                .filter(|entry| {
                    entry.directory && !entry.warning && entry.name_bytes().ends_with(b"/")
                })
                .ok_or(ScanError::Invalid)?;
            entry.name_bytes()
        };
        Ok(prefix)
    }
    /// Return at most 256 references without copying the complete index.
    pub fn page(&self, offset: u64, limit: u64) -> Result<&[Entry], ScanError> {
        if self.disk.is_some() {
            return Err(ScanError::Limit);
        }
        let request = PageRequest::new(self.key, offset, limit).map_err(|_| ScanError::Limit)?;
        let start = usize::try_from(request.offset()).map_err(|_| ScanError::Limit)?;
        if start > self.rows.len() {
            return Err(ScanError::Limit);
        }
        let end = start
            .saturating_add(usize::from(request.limit()))
            .min(self.rows.len());
        Ok(&self.rows[start..end])
    }
}

type ScannedIndex = (
    Vec<Entry>,
    Option<Arc<disk_index::DiskIndex>>,
    Option<Arc<xdzip_codec_zip::ArchiveComment>>,
);

// Direction applies only within groups. Unknown sizes remain last in their group.
fn entry_sort_group(entry: &Entry, sort: u8) -> u8 {
    sort_group(entry.directory, entry.size_known, sort)
}

fn sort_group(directory: bool, size_known: bool, sort: u8) -> u8 {
    2 * u8::from(!directory) + u8::from(matches!(sort, 3 | 4) && !size_known)
}

// Keep directory identity separate from the extension category and translated labels.
// Only the category is reversed for descending type order; directories remain first.
fn entry_type_key(entry: &Entry) -> (bool, String) {
    (
        !entry.directory,
        entry_type(entry.directory, &entry.display_name),
    )
}

fn entry_type(directory: bool, display_name: &str) -> String {
    if directory {
        return String::new();
    }
    let name = display_name.rsplit('/').next().unwrap_or_default();
    let extension = name.rsplit_once('.').map_or("", |(_, extension)| extension);
    if extension.eq_ignore_ascii_case("jpg") {
        "JPEG".to_owned()
    } else {
        extension.to_uppercase()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    #[test]
    #[allow(unsafe_code)]
    fn initial_source_open_uses_nonblocking_classification() {
        use std::os::fd::AsRawFd;
        let path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/zip/normal.zip");
        let mut archive = Archive::open(&path, &Cancellation::default()).unwrap();
        // SAFETY: F_GETFL only queries the live, borrowed source descriptor.
        let flags = unsafe { libc::fcntl(archive.source.file().as_raw_fd(), libc::F_GETFL) };
        assert_ne!(flags, -1);
        // A pre-open path check is insufficient: its regular file can become a
        // FIFO before open. Check the actual product handle, not a helper alone.
        assert_ne!(flags & libc::O_NONBLOCK, 0);
    }

    #[test]
    fn sorting_spans_pages_and_virtual_directory_keeps_physical_ids() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/zip/pages.zip");
        let control = Cancellation::default();
        let archive = Archive::open(&path, &control).unwrap();
        let nodes = archive.directories().unwrap();
        assert_eq!(nodes.len(), 1);
        assert_eq!(nodes[0].count, 270);
        let directory = format!("d{}", nodes[0].id);
        let (total, first) = archive
            .browse_sorted(&directory, "", 0, 128, 2, &control)
            .unwrap();
        let (_, second) = archive
            .browse_sorted(&directory, "", 128, 128, 2, &control)
            .unwrap();
        assert_eq!(total, 270);
        assert_eq!(first[0].id.get(), 270);
        assert_eq!(first[127].id.get(), 143);
        assert_eq!(second[0].id.get(), 142);
        assert_eq!(
            archive
                .browse_sorted(&directory, "269", 0, 128, 2, &control)
                .unwrap()
                .0,
            1
        );
        assert!(
            archive
                .browse_sorted("d999", "", 0, 128, 0, &control)
                .is_err()
        );
        assert!(archive.browse_sorted("", "", 0, 128, 13, &control).is_err());
        control.cancel();
        assert!(matches!(
            archive.browse_sorted("", "", 0, 128, 2, &control),
            Err(ScanError::Cancelled)
        ));
    }
    #[test]
    fn type_and_local_date_sort_both_directions_keep_identity_ties() {
        let path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/zip/normal.zip");
        let control = Cancellation::default();
        let mut archive = Archive::open(&path, &control).unwrap();
        Arc::make_mut(&mut archive.rows)[2].display_name = "same.ZIP".into();
        Arc::make_mut(&mut archive.rows)[3].display_name = "same.jpg".into();
        Arc::make_mut(&mut archive.rows)[2].modified_dos = 200;
        Arc::make_mut(&mut archive.rows)[3].modified_dos = 100;
        for (order, first) in [(9, 4), (10, 3), (11, 4), (12, 3)] {
            let (_, rows) = archive
                .browse_sorted("", "same", 0, 128, order, &control)
                .unwrap();
            assert_eq!(rows[0].id.get(), first);
            assert_eq!(rows.len(), 2);
        }
        Arc::make_mut(&mut archive.rows)[2].modified_dos = 100;
        for order in [11, 12] {
            let (_, rows) = archive
                .browse_sorted("", "same", 0, 128, order, &control)
                .unwrap();
            assert_eq!(rows.iter().map(|r| r.id.get()).collect::<Vec<_>>(), [3, 4]);
        }
    }
    #[test]
    fn numeric_sort_is_exact_and_duplicate_names_keep_stable_physical_ties() {
        let path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/zip/normal.zip");
        let control = Cancellation::default();
        let mut archive = Archive::open(&path, &control).unwrap();
        // Exercise values beyond JavaScript precision without trusting display strings.
        Arc::make_mut(&mut archive.rows)[2].size = (1 << 53) + 1;
        Arc::make_mut(&mut archive.rows)[3].size = 1 << 53;
        Arc::make_mut(&mut archive.rows)[2].packed_size = u64::MAX;
        Arc::make_mut(&mut archive.rows)[3].packed_size = u64::MAX - 1;
        for sort in [1, 2] {
            let (_, rows) = archive
                .browse_sorted("", "notes", 0, 128, sort, &control)
                .unwrap();
            assert_eq!(
                rows.iter().map(|row| row.id.get()).collect::<Vec<_>>(),
                [3, 4]
            );
        }
        for sort in [3, 5] {
            assert_eq!(
                archive
                    .browse_sorted("", "notes", 0, 128, sort, &control)
                    .unwrap()
                    .1[0]
                    .id
                    .get(),
                4
            );
        }
        for sort in [4, 6] {
            assert_eq!(
                archive
                    .browse_sorted("", "notes", 0, 128, sort, &control)
                    .unwrap()
                    .1[0]
                    .id
                    .get(),
                3
            );
        }
        assert_eq!(
            archive
                .browse_sorted("", "", 0, 128, 8, &control)
                .unwrap()
                .1
                .into_iter()
                .find(|entry| !entry.directory)
                .unwrap()
                .method,
            8
        );
    }
    #[test]
    fn unknown_sizes_sort_after_known_empty_files_in_both_directions() {
        let path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/zip/normal.zip");
        let control = Cancellation::default();
        let mut archive = Archive::open(&path, &control).unwrap();
        let rows = Arc::make_mut(&mut archive.rows);
        rows[2].size_known = false;
        rows[2].size = 0;
        rows[3].size = 0;
        for sort in [3, 4] {
            let (_, physical) = archive
                .browse_sorted("", "notes", 0, 128, sort, &control)
                .unwrap();
            assert_eq!(
                physical.iter().map(|row| row.id.get()).collect::<Vec<_>>(),
                [4, 3]
            );
            // The complete query has the same order across bounded UI transport pages.
            for (offset, expected) in [(0, 4), (1, 3)] {
                let (total, page) = archive
                    .listing_sorted("", "notes", offset, 1, sort, &control)
                    .unwrap();
                assert_eq!(total, 2);
                match page[0] {
                    crate::listing::ListingRow::Physical(entry) => {
                        assert_eq!(entry.id.get(), expected)
                    }
                    crate::listing::ListingRow::Directory(_) => {
                        panic!("search must retain physical records")
                    }
                }
            }
        }
        Arc::make_mut(&mut archive.rows)[3].size_known = false;
        for sort in [3, 4] {
            let (_, rows) = archive
                .browse_sorted("", "notes", 0, 128, sort, &control)
                .unwrap();
            assert_eq!(
                rows.iter().map(|row| row.id.get()).collect::<Vec<_>>(),
                [3, 4]
            );
        }
    }
    #[test]
    fn directory_queries_keep_physical_identity_and_enforce_limits() {
        let path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/zip/normal.zip");
        let control = Cancellation::default();
        let archive = Archive::open(&path, &control).unwrap();
        let (total, rows) = archive.browse("1", "", 0, 128, &control).unwrap();
        assert_eq!(total, 1);
        assert_eq!(rows[0].id.get(), 2);
        let (total, rows) = archive.browse("", "NOTES", 1, 1, &control).unwrap();
        assert_eq!(total, 2);
        assert_eq!(rows[0].id.get(), 4);
        assert_eq!(
            archive.browse("", "missing", 0, 128, &control).unwrap().0,
            0
        );
        assert!(archive.browse("2", "", 0, 128, &control).is_err());
        assert!(archive.browse("../", "", 0, 128, &control).is_err());
        assert!(
            archive
                .browse("", &"x".repeat(1025), 0, 128, &control)
                .is_err()
        );
        assert!(archive.browse("", "", u64::MAX, 128, &control).is_err());
        control.cancel();
        assert!(matches!(
            archive.browse("", "", 0, 128, &control),
            Err(ScanError::Cancelled)
        ));
    }
    #[test]
    fn pages_preserve_identity_and_bounds_without_reopening_or_writing() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/zip/pages.zip");
        let before = std::fs::read(&path).unwrap();
        let archive = Archive::open(&path, &Cancellation::default()).unwrap();
        assert_eq!(archive.len(), 270);
        assert_eq!(archive.page(0, 128).unwrap().len(), 128);
        assert_eq!(archive.page(256, 128).unwrap().len(), 14);
        assert_eq!(archive.page(128, 128).unwrap()[0].id.get(), 129);
        assert!(archive.page(0, 257).is_err());
        assert!(archive.page(u64::MAX, 1).is_err());
        assert_ne!(
            archive.key().session,
            Archive::open(&path, &Cancellation::default())
                .unwrap()
                .key()
                .session
        );
        let report = archive
            .preflight(
                &[archive.page(0, 1).unwrap()[0].id],
                &Cancellation::default(),
            )
            .unwrap();
        assert_eq!(report.entries, 1);
        assert_eq!(report.finding_count, 0);
        assert_eq!(before, std::fs::read(&path).unwrap());
    }
}

#[cfg(test)]
mod legacy_names_tests;

#[cfg(test)]
mod cab_backend_tests;
#[cfg(test)]
mod native_backend_tests;
#[cfg(test)]
mod optical_backend_tests;
#[cfg(test)]
mod rar7_genuine_tests;
