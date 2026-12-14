//! Resolve TAR aliases to archived file data without opening host paths.
use std::collections::BTreeMap;
use xdzip_codec_api::{Cancellation, Entry, EntryRejection, ScanError};
use xdzip_domain::path::PortablePath;

use crate::PayloadLocation;

const MAX_CHAIN: usize = 64;

pub(crate) fn resolve(
    rows: &mut [Entry],
    locations: &mut [PayloadLocation],
    control: &Cancellation,
) -> Result<(), ScanError> {
    if !rows
        .iter()
        .any(|entry| entry.details.hard_link_target.is_some())
    {
        return Ok(());
    }
    let mut names = BTreeMap::<&[u8], Option<usize>>::new();
    for (index, entry) in rows.iter().enumerate() {
        control.check()?;
        names
            .entry(entry.raw_name.as_slice())
            .and_modify(|unique| *unique = None)
            .or_insert(Some(index));
    }
    for (entry, location) in rows.iter().zip(locations.iter_mut()) {
        control.check()?;
        if let Some(target) = &entry.details.hard_link_target {
            location.referent = archived_file(target, rows, &names);
        }
    }
    for index in 0..rows.len() {
        control.check()?;
        if rows[index].details.hard_link_target.is_none() {
            continue;
        }
        if let Some(referent) = locations[index].referent {
            let (size, sparse) = (rows[referent].size, rows[referent].details.sparse);
            let entry = &mut rows[index];
            entry.link = false;
            entry.size = size;
            entry.details.sparse = sparse;
            entry.details.shared_packed_data = true;
        } else {
            rows[index].warning = true;
            rows[index].details.rejection = Some(EntryRejection::Object);
        }
    }
    Ok(())
}

fn archived_file<'a>(
    mut raw_target: &'a [u8],
    rows: &'a [Entry],
    names: &BTreeMap<&[u8], Option<usize>>,
) -> Option<usize> {
    for _ in 0..MAX_CHAIN {
        while let Some(name) = raw_target.strip_prefix(b"./") {
            raw_target = name;
        }
        let index = (*names.get(raw_target)?)?;
        let entry = &rows[index];
        if entry.warning || entry.directory {
            return None;
        }
        PortablePath::parse_extraction(std::str::from_utf8(entry.name_bytes()).ok()?)?;
        if let Some(target) = &entry.details.hard_link_target {
            raw_target = target;
        } else {
            return (!entry.link && entry.payload_supported()).then_some(index);
        }
    }
    None
}
