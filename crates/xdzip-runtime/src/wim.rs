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
        let prefix = self.directory_prefix(directory)?;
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
                ..
            } if !directory.is_empty() => {
                let prefix = self.directory_prefix(directory).map_err(scan_error)?;
                self.rows[..count as usize]
                    .iter()
                    .position(|r| r.name_bytes() == prefix)
                    .map(|i| vec![i as u32 + 1])
                    .unwrap_or_default()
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
        self.expand_wim(&requested, control).map_err(scan_error)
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
            self.resolve_query_selectors(selected, control)?
                .iter()
                .filter_map(|s| {
                    s.strip_prefix('d')
                        .unwrap_or(s)
                        .parse::<u32>()
                        .ok()
                        .filter(|id| (1..=count).contains(id))
                })
                .collect()
        };
        self.expand_wim(&ids, control).map_err(scan_error)
    }

    fn expand_wim(&mut self, requested: &[u32], control: &Cancellation) -> Result<bool, ScanError> {
        let Some(loaded) = self.source.wim_images.as_ref() else {
            return Ok(false);
        };
        let mut order = loaded.clone();
        for &id in requested {
            if !order.contains(&id) {
                order.push(id);
            }
        }
        if order.len() == loaded.len() {
            return Ok(false);
        }
        // Construct a complete candidate with the exact order the isolated
        // payload reader will replay. Never invalidate the active page on
        // failure, or allow an earlier ID to identify a different file.
        let mut source = self.source.fork()?;
        source.wim_images = Some(order);
        let mut format = self.format;
        let rows = formats::scan(&mut format, &mut source, control, self.password.as_ref())?;
        if format != self.format || !rows.starts_with(&self.rows) {
            return Err(ScanError::Invalid);
        }
        let directories = match navigation::build(&rows, control) {
            Ok(nodes) => Some(nodes),
            Err(ScanError::Limit) => None,
            Err(err) => return Err(err),
        };
        let index = index::DirectoryIndex::build(&rows, directories.as_deref(), control)?;
        source.validate()?;
        control.check()?;
        self.source.wim_images = source.wim_images;
        self.wim_navigation_pending = true;
        self.rows = Arc::new(rows);
        self.index = index;
        self.directories = directories;
        Ok(true)
    }
}
