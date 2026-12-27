//! Headless physical metadata and exact member selection, bound to one source snapshot.
use crate::Archive;
use std::collections::{BTreeMap, BTreeSet};
use xdzip_codec_api::{Cancellation, ScanError};
use xdzip_domain::path::PortablePath;

/// Owned physical metadata. A path is a selector, never output authority.
#[derive(Clone, Debug)]
pub struct PhysicalEntry {
    /// Physical identity, including duplicate names.
    pub id: u64,
    /// Effective decoded spelling, absent for unresolved or unsafe names.
    pub path: Option<String>,
    /// Escaped text safe to print in a terminal.
    pub display_name: String,
    /// Declared uncompressed size, distinct from unknown.
    pub size: Option<u64>,
    /// Declared compressed size, absent for a child sharing a compressed TAR stream.
    pub packed_size: Option<u64>,
    /// Container-specific method identifier.
    pub method: u16,
    /// Inner compression method where encryption supplies its own method identifier.
    pub effective_method: Option<u16>,
    /// Explicit directory record.
    pub directory: bool,
    /// Declared link record, with output admission decided by the task planner.
    pub link: bool,
    /// The format can decode this record under its supported profile.
    pub payload_supported: bool,
    /// Content encryption declaration.
    pub encrypted: bool,
    /// Suspicious name or unsupported record.
    pub warning: bool,
}

fn path(entry: &xdzip_codec_api::Entry) -> Option<String> {
    xdzip_domain::path::extraction_components(entry.name_bytes(), entry.directory)?;
    String::from_utf8(entry.name_bytes().to_vec()).ok()
}

/// A physical member, never a path-based extraction request.
#[derive(Debug)]
pub struct ImagePage {
    /// Stable member identity in the current session.
    pub id: u64,
    /// Validated effective archive-relative name.
    pub path: String,
    /// Background reading must not ask for a password.
    pub encrypted: bool,
}

// Compare digit runs by significant length and bytes. Never parse a potentially
// unbounded chapter number as a machine integer.
// Compare decimal runs by significant length, digits, then padding. Leave equal
// names to the stable physical identity, including in descending order.
pub(crate) fn name_order(a: &str, b: &str) -> std::cmp::Ordering {
    fn folded(s: &str) -> std::borrow::Cow<'_, str> {
        if !s.is_ascii() && s.chars().any(|c| !c.is_ascii() && c.is_uppercase()) {
            s.to_lowercase().into()
        } else {
            s.into()
        }
    }
    natural_order(folded(a).as_bytes(), folded(b).as_bytes())
}

fn natural_order(mut a: &[u8], mut b: &[u8]) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    while !a.is_empty() && !b.is_empty() {
        let order = if a[0].is_ascii_digit() && b[0].is_ascii_digit() {
            let left = a.iter().take_while(|c| c.is_ascii_digit()).count();
            let right = b.iter().take_while(|c| c.is_ascii_digit()).count();
            let x = &a[..left];
            let y = &b[..right];
            let x = &x[x.iter().take_while(|c| **c == b'0').count()..];
            let y = &y[y.iter().take_while(|c| **c == b'0').count()..];
            a = &a[left..];
            b = &b[right..];
            x.len().cmp(&y.len()).then(x.cmp(y)).then(left.cmp(&right))
        } else {
            let cmp = a[0].to_ascii_lowercase().cmp(&b[0].to_ascii_lowercase());
            a = &a[1..];
            b = &b[1..];
            cmp
        };
        if order != Ordering::Equal {
            return order;
        }
    }
    a.len().cmp(&b.len())
}

impl Archive {
    /// Freeze an independent reading order without replacing the browser's
    /// current query. Fall back to one image rather than a partial book.
    pub(crate) fn image_pages(
        &self,
        selected: u64,
        recursive: bool,
        control: &Cancellation,
    ) -> Result<Vec<ImagePage>, ScanError> {
        if self.len() > 100_000 {
            return Ok(vec![]);
        }
        let Some(current) = path(&self.entry(selected)?) else {
            return Ok(vec![]);
        };
        let directory = current.rsplit_once('/').map(|(dir, _)| dir);
        let mut pages = Vec::new();
        let mut bytes = 0;
        for offset in (0..self.len()).step_by(128) {
            for item in self.catalog(offset as u64, 128, control)? {
                let Some(path) = item.path else { continue };
                if item.directory
                    || item.link
                    || !item.payload_supported
                    || item
                        .size
                        .is_none_or(|n| n > crate::preview::IMAGE_BYTES as u64)
                    || (!recursive && path.rsplit_once('/').map(|(dir, _)| dir) != directory)
                    || crate::preview::viewer_image_kind(&path) == 0
                {
                    continue;
                }
                bytes += path.len();
                if pages.len() == 4096 || bytes > 1024 * 1024 {
                    return Ok(vec![]);
                }
                pages.push((
                    path.to_lowercase(),
                    ImagePage {
                        id: item.id,
                        path,
                        encrypted: item.encrypted,
                    },
                ));
            }
        }
        pages.sort_unstable_by(|(a, x), (b, y)| name_order(a, b).then(x.id.cmp(&y.id)));
        control.check()?;
        Ok(pages.into_iter().map(|(_, page)| page).collect())
    }

    /// Return at most 128 physical records after validating the frozen source.
    pub fn catalog(
        &self,
        offset: u64,
        limit: u64,
        control: &Cancellation,
    ) -> Result<Vec<PhysicalEntry>, ScanError> {
        if !(1..=128).contains(&limit) {
            return Err(ScanError::Limit);
        }
        control.check()?;
        self.source.validate()?;
        let owned;
        let page = if let Some(disk) = &self.disk {
            if offset > self.len() as u64 {
                return Err(ScanError::Limit);
            }
            owned = disk.physical_page(offset as usize, limit as usize, control)?;
            &owned[..]
        } else {
            self.page(offset, limit)?
        };
        let result = page
            .iter()
            .map(|entry| PhysicalEntry {
                id: entry.id.get(),
                path: path(entry),
                display_name: entry.display_name.clone(),
                size: entry.size_known.then_some(entry.size),
                packed_size: entry.packed_size_known().then_some(entry.packed_size),
                method: entry.method,
                effective_method: entry.details.effective_method,
                directory: entry.directory,
                link: entry.link,
                payload_supported: entry.payload_supported(),
                encrypted: entry.encrypted,
                warning: entry.warning,
            })
            .collect();
        control.check()?;
        self.source.validate()?;
        Ok(result)
    }

    /// Resolve exact member paths and physical IDs without touching any target.
    /// Duplicate names require IDs. Directory descendants are expanded by the
    /// existing extraction planner, with its unresolved-name and collision rules.
    pub fn resolve_members(
        &self,
        members: &[String],
        entry_ids: &[u64],
        control: &Cancellation,
    ) -> Result<Vec<String>, &'static str> {
        if members.len().saturating_add(entry_ids.len()) > xdzip_codec_api::MAX_ENTRIES
            || members.iter().map(String::len).sum::<usize>() > 4 * 1024 * 1024
        {
            return Err("resource_limit");
        }
        self.source.validate().map_err(|_| "source_changed")?;
        let mut by_path: BTreeMap<String, Vec<u64>> = BTreeMap::new();
        let requested: BTreeSet<&str> = members
            .iter()
            .map(|name| name.strip_suffix('/').unwrap_or(name))
            .collect();
        let mut visit = |entry: &xdzip_codec_api::Entry| -> Result<(), ScanError> {
            control.check()?;
            if let Some(name) = path(entry)
                && requested.contains(name.trim_end_matches('/'))
            {
                let ids = by_path
                    .entry(name.trim_end_matches('/').to_owned())
                    .or_default();
                if ids.len() < 2 {
                    ids.push(entry.id.get());
                }
            }
            Ok(())
        };
        if !members.is_empty() {
            if let Some(disk) = &self.disk {
                disk.each(control, &mut visit)
                    .map_err(|_| "source_changed")?;
            } else {
                for entry in self.rows.iter() {
                    visit(entry).map_err(|_| "cancelled")?;
                }
            }
        }
        let mut selected = BTreeSet::new();
        for member in members {
            let name = member.strip_suffix('/').unwrap_or(member);
            if PortablePath::parse_extraction(name).is_none() {
                return Err("invalid_member_path");
            }
            if let Some(ids) = by_path.get(name) {
                if ids.len() != 1 {
                    return Err("ambiguous_member");
                }
                selected.insert(ids[0].to_string());
            } else {
                selected.insert(self.resolve_directory(name, control).map_err(|e| {
                    if e == "directory_not_found" {
                        "member_not_found"
                    } else {
                        e
                    }
                })?);
            }
        }
        for &id in entry_ids {
            let found = self.entry(id).is_ok();
            if !found {
                return Err("invalid_entry_id");
            }
            selected.insert(id.to_string());
        }
        control.check().map_err(|_| "cancelled")?;
        self.source.validate().map_err(|_| "source_changed")?;
        Ok(selected.into_iter().collect())
    }

    /// Resolve an existing safe archive directory; an empty path denotes root.
    pub fn resolve_directory(
        &self,
        path: &str,
        control: &Cancellation,
    ) -> Result<String, &'static str> {
        control.check().map_err(|_| "cancelled")?;
        self.source.validate().map_err(|_| "source_changed")?;
        if path.is_empty() {
            return Ok(String::new());
        }
        let name = path.strip_suffix('/').unwrap_or(path);
        if PortablePath::parse_extraction(name).is_none() {
            return Err("invalid_member_path");
        }
        let prefix = format!("{name}/");
        let nodes = self.directories.as_ref().ok_or("navigation_limit")?;
        nodes
            .iter()
            .find(|node| node.path == prefix)
            .map(|node| format!("d{}", node.id))
            .ok_or("directory_not_found")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn image_order_compares_numeric_runs_without_integer_overflow() {
        let mut names = [
            "ch10/1.jpg",
            "ch2/10.jpg",
            "ch2/02.jpg",
            "ch2/2.jpg",
            "ch2/11111111111111111111111.jpg",
        ];
        names.sort_by(|a, b| natural_order(a.as_bytes(), b.as_bytes()));
        assert_eq!(
            names,
            [
                "ch2/2.jpg",
                "ch2/02.jpg",
                "ch2/10.jpg",
                "ch2/11111111111111111111111.jpg",
                "ch10/1.jpg"
            ]
        );
    }

    fn archive() -> Archive {
        Archive::open(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../tests/fixtures/zip/normal.zip"),
            &Cancellation::default(),
        )
        .unwrap()
    }
    #[test]
    fn image_sequence_filters_unsafe_and_large_entries_and_never_truncates_a_book() {
        let mut archive = archive();
        let control = Cancellation::default();
        // Reuse the verified fixture's file records to exercise metadata only.
        let mut file = archive.rows[1].clone();
        file.decoded_name = Some("Chapter2/1.png".into());
        let mut duplicate = file.clone();
        duplicate.id = archive.rows[2].id;
        let mut too_large = file.clone();
        too_large.size = crate::preview::IMAGE_BYTES as u64 + 1;
        let mut unsafe_name = file.clone();
        unsafe_name.decoded_name = Some("../unsafe.png".into());
        let mut link = file.clone();
        link.link = true;
        let mut other = file.clone();
        other.decoded_name = Some("Chapter10/2.png".into());
        archive.rows = vec![duplicate, file.clone(), link, unsafe_name, too_large, other].into();
        let pages = archive.image_pages(2, false, &control).unwrap();
        assert_eq!(pages.iter().map(|p| p.id).collect::<Vec<_>>(), [2, 3]);
        assert_eq!(archive.image_pages(2, true, &control).unwrap().len(), 3);
        archive.rows = vec![file.clone(); 4096].into();
        assert_eq!(archive.image_pages(2, true, &control).unwrap().len(), 4096);
        std::sync::Arc::make_mut(&mut archive.rows).push(file.clone());
        assert!(archive.image_pages(2, true, &control).unwrap().is_empty());
        file.decoded_name = Some(format!("{}1.png", "part/".repeat(60)));
        archive.rows = vec![file; 3600].into();
        assert!(archive.image_pages(2, true, &control).unwrap().is_empty());
        control.cancel();
        assert!(archive.image_pages(2, true, &control).is_err());
    }

    #[test]
    fn physical_pages_and_exact_selectors_preserve_duplicates_and_unicode() {
        let archive = archive();
        let control = Cancellation::default();
        let page = archive.catalog(0, 128, &control).unwrap();
        assert_eq!(page.len(), 5);
        assert_eq!(page[1].path.as_deref(), Some("旅行/说明.txt"));
        assert_eq!(page[2].path, page[3].path);
        assert_ne!(page[2].id, page[3].id);
        assert_eq!(
            archive.resolve_members(&["notes.txt".into()], &[], &control),
            Err("ambiguous_member")
        );
        assert_eq!(archive.resolve_members(&[], &[3], &control).unwrap(), ["3"]);
        assert_eq!(
            archive
                .resolve_members(&["旅行/说明.txt".into()], &[], &control)
                .unwrap(),
            ["2"]
        );
        assert_eq!(
            archive.resolve_members(&["missing".into()], &[], &control),
            Err("member_not_found")
        );
        assert_eq!(
            archive.resolve_members(&["../escape".into()], &[], &control),
            Err("invalid_member_path")
        );
        assert_eq!(
            archive.resolve_members(&[], &[0, 6], &control),
            Err("invalid_entry_id")
        );
        assert!(
            archive
                .resolve_directory("旅行", &control)
                .unwrap()
                .starts_with('d')
        );
        assert!(archive.catalog(0, 129, &control).is_err());
        control.cancel();
        assert!(matches!(
            archive.catalog(0, 128, &control),
            Err(ScanError::Cancelled)
        ));
    }
}
