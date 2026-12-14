//! Adjacent PEA volumes are named basename.000001.pea, basename.000002.pea, etc.
use super::{Part, SourceVersion, admit_parts};
use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use xdzip_codec_api::{Cancellation, ScanError};
use xdzip_codec_pea::PeaCodec;
use xdzip_io::VolumeDirectory;

fn slot(name: &str) -> Option<(&str, usize)> {
    let (stem, extension) = name.rsplit_once('.')?;
    let (base, sequence) = stem.rsplit_once('.')?;
    if base.is_empty()
        || !extension.eq_ignore_ascii_case("pea")
        || sequence.len() != 6
        || !sequence.bytes().all(|byte| byte.is_ascii_digit())
    {
        return None;
    }
    let number = sequence.parse().ok()?;
    (number != 0).then_some((base, number))
}

pub(super) fn is_first(name: &str) -> bool {
    slot(name).is_some_and(|(_, index)| index == 1)
}

pub(super) fn volumes(
    selected: &str,
    version: &SourceVersion,
    directory: Option<&VolumeDirectory>,
    control: &Cancellation,
) -> Result<Option<(Vec<Part>, PathBuf)>, ScanError> {
    let Some((base, selected_index)) = slot(selected) else {
        return Ok(None);
    };
    let Some(directory) = directory else {
        return if selected_index == 1 {
            Ok(None)
        } else {
            Err(ScanError::MissingVolume)
        };
    };
    let mut named = BTreeMap::new();
    for (scanned, item) in directory.names().map_err(|_| ScanError::Io)?.enumerate() {
        control.check()?;
        if scanned >= 100_000 {
            return Err(ScanError::Limit);
        }
        let item = item.map_err(|_| ScanError::Io)?;
        if let Some((candidate, index)) = item.to_str().and_then(slot)
            && candidate.eq_ignore_ascii_case(base)
        {
            if index > PeaCodec::MAX_VOLUMES {
                return Err(ScanError::Limit);
            }
            if named.insert(index, directory.path().join(&item)).is_some() {
                return Err(ScanError::Invalid);
            }
        }
    }
    if named.last_key_value().map(|(index, _)| *index) != Some(named.len()) {
        return Err(ScanError::MissingVolume);
    }
    if named.len() == 1 && selected_index == 1 {
        return Ok(None);
    }
    let name = named.get(&1).ok_or(ScanError::MissingVolume)?.clone();
    let parts = admit_parts(
        directory,
        named.into_values().collect(),
        selected,
        version,
        control,
    )?;
    let mut identities = HashSet::new();
    if parts
        .iter()
        .any(|part| !identities.insert(part.version.protected_identity))
    {
        return Err(ScanError::Invalid);
    }
    Ok(Some((parts, name)))
}

#[cfg(test)]
mod tests {
    use super::super::Source;
    use super::*;
    use crate::Archive;

    #[test]
    fn pea_numbered_volumes_can_open_on_any_part_and_require_contiguous_names() {
        let root = std::env::temp_dir().join(format!(
            "xdzip-pea-volumes-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&root).unwrap();
        let fixture = include_bytes!("../../../../tests/fixtures/pea/checks/crc64.pea");
        let names = ["owned.000001.pea", "owned.000002.pea", "owned.000003.pea"];
        for (name, part) in names
            .iter()
            .zip([&fixture[..10], &fixture[10..11], &fixture[11..]])
        {
            std::fs::write(root.join(name), part).unwrap();
        }
        let cancel = Cancellation::default();
        for name in names {
            let archive = Archive::open(&root.join(name), &cancel).unwrap();
            assert!(archive.source.is_pea_split());
            assert_eq!(archive.source.identities().unwrap().len(), 3);
            assert_eq!(archive.rows[1].display_name, "dir/bytes.txt");
        }
        let cached = Source::open(&root.join(names[0]), &cancel).unwrap();
        std::fs::rename(root.join(names[1]), root.join("missing.pea")).unwrap();
        assert_eq!(cached.validate(), Err(ScanError::SourceChanged));
        assert!(matches!(
            Source::open(&root.join(names[2]), &cancel),
            Err(ScanError::MissingVolume)
        ));
        drop(cached);
        std::fs::remove_dir_all(root).unwrap();
    }
}
