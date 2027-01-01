//! A desktop WIM view starts with stable image roots. Switching images
//! replaces the view. Whole-archive operations append any missing trees
//! in the same order the isolated payload reader will replay.
use crate::{
    Archive, formats, index, navigation,
    service::{Command, scan_error},
};
use std::sync::Arc;
use xdzip_codec_api::{Cancellation, Entry, ScanError};

pub(super) fn root_count(rows: &[Entry]) -> usize {
    rows.iter()
        .take_while(|r| {
            r.directory
                && r.name_bytes()
                    .strip_suffix(b"/")
                    .is_some_and(|name| !name.contains(&b'/'))
        })
        .count()
}

pub(super) fn scan(
    source: &mut crate::source::Source,
    control: &Cancellation,
    requested: Option<Vec<u32>>,
    depth: Option<u32>,
    mut format: xdzip_codec_api::Format,
    password: Option<&crate::extraction::Password>,
) -> Result<crate::ScannedIndex, ScanError> {
    use xdzip_codec_api::{Format, MAX_ENTRIES, MAX_IMAGE_ENTRIES, WimPage};
    source.wim_pages.clear();
    source.wim_images = Some(vec![]);
    let interactive = requested.is_some();
    let roots = if interactive || format == Format::Wim {
        let rows = formats::scan(&mut format, source, control, password)?;
        if rows.is_empty() || root_count(&rows) != rows.len() {
            return Err(ScanError::Invalid);
        }
        rows
    } else {
        Vec::new()
    };
    let order = if interactive {
        requested.clone().unwrap_or_default()
    } else if format == Format::Wim {
        (1..=roots.len() as u32).collect()
    } else {
        vec![0]
    };
    let mut rows = if interactive {
        roots.clone()
    } else {
        Vec::new()
    };
    let mut start = rows.len();
    if interactive {
        source.wim_pages.push(WimPage {
            start: 0,
            count: start,
            request: None,
        });
    }
    let mut disk = None;
    let mut retained = rows
        .iter()
        .map(|e| std::mem::size_of::<Entry>() + e.metadata_capacity())
        .sum::<usize>();
    for id in order {
        let mut skip = 0;
        let mode = if interactive {
            depth.map_or(0, |n| n + 1)
        } else {
            1
        };
        source.wim_images = Some(vec![0, id, 0, mode]);
        let codec = xdzip_codec_native::NativeCodec { format };
        let mut pages = Vec::new();
        let mut append = |page: Vec<Entry>| {
            let key = [0, id, skip, mode];
            let count = page.len();
            if start + count > MAX_IMAGE_ENTRIES {
                return Err(ScanError::Limit);
            }
            pages.push(WimPage {
                start,
                count,
                request: Some(key),
            });
            for mut entry in page {
                control.check()?;
                start += 1;
                entry.id = (start as u64).try_into().map_err(|_| ScanError::Limit)?;
                retained += std::mem::size_of::<Entry>() + entry.metadata_capacity();
                if disk.is_none()
                    && (retained > crate::disk_index::HOT_BYTES || start > MAX_ENTRIES)
                {
                    let mut builder = crate::disk_index::Builder::new()?;
                    for row in std::mem::take(&mut rows) {
                        control.check()?;
                        builder.push(&row)?;
                    }
                    disk = Some(builder);
                }
                if let Some(builder) = disk.as_mut() {
                    builder.push(&entry)?;
                } else {
                    rows.push(entry);
                }
            }
            skip += count as u32;
            Ok(())
        };
        let mut published = false;
        let streamed = codec.stream_image(
            source,
            control,
            password.map(crate::extraction::Password::expose),
            |page| {
                published = true;
                append(page)
            },
        );
        // Whole-disk, multi-partition scans retain the independent rollback
        // path. Never retry an interrupted or partly emitted stream.
        if streamed == Err(ScanError::Unsupported)
            && !published
            && id == 0
            && matches!(format, Format::Vhd | Format::Vhdx | Format::Gho)
        {
            let mut offset = 0;
            loop {
                source.wim_images = Some(vec![0, id, offset, mode]);
                let page = formats::scan(&mut format, source, control, password)?;
                let count = page.len();
                if count != 0 {
                    append(page)?;
                }
                if count < MAX_ENTRIES {
                    break;
                }
                offset += count as u32;
            }
        } else {
            streamed?;
        }
        source.wim_pages.extend(pages);
    }
    if disk.is_some() && interactive {
        rows = roots;
    }
    source.wim_images = if interactive { requested } else { None };
    Ok((
        rows,
        disk.map(crate::disk_index::Builder::finish).transpose()?,
        None,
    ))
}

impl Archive {
    // A different image can exceed the aggregate catalog limit even though
    // either image fits. Use a fresh session so stale physical selections can
    // never bind to the other image's rows. Keep the same vetted file handles.
    pub(super) fn switch_wim(
        &self,
        command: &mut Command,
        control: &Cancellation,
    ) -> Result<Option<Self>, ScanError> {
        let Some(loaded) = self.source.wim_images.as_ref() else {
            return Ok(None);
        };
        let Command::Browse {
            session,
            query: 0,
            directory,
            focus_entry: 0,
            remember,
            ..
        } = command
        else {
            return Ok(None);
        };
        if loaded.is_empty() || *session != self.key.session.get() || directory.is_empty() {
            return Ok(None);
        }
        let count = root_count(&self.rows);
        let prefix = self.index_prefix(directory)?;
        let Some(id) = self.rows[..count]
            .iter()
            .position(|e| e.name_bytes() == prefix)
        else {
            return Ok(None);
        };
        if loaded.contains(&(id as u32 + 1)) {
            return Ok(None);
        }
        let mut source = self.source.fork()?;
        source.wim_images = Some(vec![]);
        source.wim_pages.clear();
        let rows = self.rows[..count].to_vec();
        let directories = Some(navigation::build(&rows, control)?);
        let key = Self::new_key()?;
        *session = key.session.get();
        remember.clear();
        Ok(Some(Self {
            source,
            password: self.password.clone(),
            format: self.format,
            protection_mode: 0,
            update_allowed: false,
            edit_restriction: self.edit_restriction,
            index: Default::default(),
            cached_query: None,
            wim_navigation_pending: false,
            next_query: self.next_query,
            rows: Arc::new(rows),
            disk: None,
            zip_comment: None,
            payload_subset: false,
            key,
            directories,
        }))
    }

    pub(super) fn prepare_wim(
        &mut self,
        command: &Command,
        control: &Cancellation,
    ) -> Result<bool, &'static str> {
        let count = root_count(&self.rows) as u32;
        let all = || (1..=count).collect::<Vec<_>>();
        let requested = match command {
            Command::Browse {
                query: 0,
                directory,
                text,
                ..
            } if directory.is_empty() && !text.is_empty() => all(),
            Command::Browse {
                query: 0,
                directory,
                text,
                ..
            } if !directory.is_empty() => {
                let prefix = self.index_prefix(directory).map_err(scan_error)?;
                let depth = prefix.iter().filter(|&&b| b == b'/').count() as u32;
                let Some(image) = self.rows[..count as usize]
                    .iter()
                    .position(|r| prefix.starts_with(r.name_bytes()))
                else {
                    return Ok(false);
                };
                return self
                    .expand_wim(
                        &[image as u32 + 1],
                        text.is_empty().then_some(depth.min(256)),
                        control,
                    )
                    .map_err(scan_error);
            }
            Command::Extract { options, .. }
            | Command::Export { options, .. }
            | Command::ExportManifest { options, .. }
            | Command::Output { options, .. }
            | Command::Convert {
                selection: options, ..
            } => {
                return self.prepare_wim_selection(
                    if options.all { &[] } else { &options.selected },
                    control,
                );
            }
            Command::Hash(req) => return self.prepare_wim_selection(&req.selectors, control),
            Command::Discover(req) => return self.prepare_wim_selection(&req.selectors, control),
            Command::Analyze { .. }
            | Command::Check { .. }
            | Command::Compare { .. }
            | Command::CompareLocations { .. }
            | Command::Catalog { .. }
            | Command::SelectMembers { .. } => all(),
            _ => return Ok(false),
        };
        self.expand_wim(&requested, None, control)
            .map_err(scan_error)
    }

    pub(super) fn prepare_wim_selection(
        &mut self,
        selected: &[String],
        control: &Cancellation,
    ) -> Result<bool, &'static str> {
        if self.source.wim_images.is_none() {
            return Ok(false);
        }
        let count = root_count(&self.rows) as u32;
        let ids: Vec<u32> = if selected.is_empty() {
            (1..=count).collect()
        } else {
            let mut ids = Vec::new();
            let mut nested = false;
            for selector in self.resolve_query_selectors(selected, control)? {
                if let Some(id) = selector
                    .strip_prefix('d')
                    .unwrap_or(&selector)
                    .parse::<u32>()
                    .ok()
                    .filter(|id| (1..=count).contains(id))
                {
                    ids.push(id);
                } else if selector.starts_with('d')
                    || selector
                        .parse::<u64>()
                        .ok()
                        .and_then(|id| self.entry(id).ok())
                        .is_some_and(|e| e.directory)
                {
                    nested = true;
                }
            }
            // A physical leaf is already complete. A directory selection needs
            // its full subtree, even when its parent was loaded lazily.
            if ids.is_empty() && !nested {
                return Ok(false);
            }
            ids
        };
        self.expand_wim(&ids, None, control).map_err(scan_error)
    }

    fn expand_wim(
        &mut self,
        requested: &[u32],
        depth: Option<u32>,
        control: &Cancellation,
    ) -> Result<bool, ScanError> {
        let Some(loaded) = self.source.wim_images.as_ref() else {
            return Ok(false);
        };
        let mut order = loaded.clone();
        for &id in requested {
            if !order.contains(&id) {
                order.push(id);
            }
        }
        // Only one partially enumerated tree is active at a time. Complete
        // it before appending another tree to preserve every published ID.
        // File-oriented Ghost records follow a sequential tree, not breadth first.
        let depth =
            depth.filter(|_| order.len() == 1 && self.format != xdzip_codec_api::Format::Gho);
        if order.len() == loaded.len() {
            let frontier = self
                .source
                .wim_pages
                .iter()
                .find_map(|p| p.request.and_then(|key| key[3].checked_sub(1)));
            if frontier.is_none() || depth.is_some_and(|d| frontier.is_some_and(|n| n >= d)) {
                return Ok(false);
            }
        }
        // Construct a complete candidate with the exact order the isolated
        // payload reader will replay. Never invalidate the active page on
        // failure, or allow an earlier ID to identify a different file.
        let mut source = self.source.fork()?;
        let (rows, disk, _) = scan(
            &mut source,
            control,
            Some(order),
            depth,
            self.format,
            self.password.as_ref(),
        )?;
        if let Some(candidate) = &disk {
            for at in (0..self.len()).step_by(4096) {
                let count = (self.len() - at).min(4096);
                let page = candidate.physical_page(at, count, control)?;
                let old;
                let previous = if let Some(current) = &self.disk {
                    old = current.physical_page(at, count, control)?;
                    &old[..]
                } else {
                    &self.rows[at..at + count]
                };
                if page != previous {
                    return Err(ScanError::Invalid);
                }
            }
        } else if self.disk.is_some() || !rows.starts_with(&self.rows) {
            return Err(ScanError::Invalid);
        }
        let directories = match disk.as_ref().map_or_else(
            || navigation::build(&rows, control),
            |d| d.directories(control),
        ) {
            Ok(nodes) => Some(nodes),
            Err(ScanError::Limit) => None,
            Err(err) => return Err(err),
        };
        let index = if disk.is_some() {
            Default::default()
        } else {
            index::DirectoryIndex::build(&rows, directories.as_deref(), control)?
        };
        source.validate()?;
        control.check()?;
        self.source.wim_images = source.wim_images;
        self.source.wim_pages = source.wim_pages;
        self.disk = disk;
        self.wim_navigation_pending = true;
        self.rows = Arc::new(rows);
        self.index = index;
        self.directories = directories;
        Ok(true)
    }
}
