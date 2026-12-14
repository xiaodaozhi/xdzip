//! Same-directory EGG volume discovery by reciprocal on-disk IDs.

use super::{Part, SourceVersion};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{Seek, SeekFrom};
use std::path::{Path, PathBuf};
use xdzip_codec_api::{Cancellation, ScanError};
use xdzip_codec_egg::{VolumeHeader, volume_header};
use xdzip_io::VolumeDirectory;

const MAX_DIRECTORY_NAMES: usize = 100_000;
const MAX_CANDIDATES: usize = 4096;
const MAX_VOLUMES: usize = 1000;

struct Volume {
    file: Part,
    header: VolumeHeader,
    named_group: bool,
}

fn group(name: &str) -> Option<&str> {
    let (stem, extension) = name.rsplit_once('.')?;
    let (group, suffix) = stem.rsplit_once('.')?;
    let (tag, number) = suffix.split_at_checked(3)?;
    (extension.eq_ignore_ascii_case("egg")
        && tag.eq_ignore_ascii_case("vol")
        && !number.is_empty()
        && number.bytes().all(|b| b.is_ascii_digit()))
    .then_some(group)
}

fn resolve<'a>(
    found: &'a HashMap<u32, Vec<Volume>>,
    selected: &'a Volume,
    id: u32,
) -> Result<&'a Volume, ScanError> {
    if id == selected.header.id {
        return Ok(selected);
    }
    let choices = found.get(&id).ok_or(ScanError::MissingVolume)?;
    let mut group = choices.iter().filter(|candidate| candidate.named_group);
    let choice = match (group.next(), group.next(), choices.as_slice()) {
        (Some(candidate), None, _) | (None, None, [candidate]) => candidate,
        _ => return Err(ScanError::Invalid),
    };
    Ok(choice)
}

pub(super) fn volumes(
    selected: &str,
    file: &mut File,
    version: &SourceVersion,
    directory: Option<&VolumeDirectory>,
    cancel: &Cancellation,
) -> Result<Option<(Vec<Part>, PathBuf)>, ScanError> {
    let header = volume_header(file, version.length, cancel)?;
    file.seek(SeekFrom::Start(0)).map_err(|_| ScanError::Io)?;
    let Some(header) = header else {
        return Ok(None);
    };
    let directory = directory.ok_or(ScanError::MissingVolume)?;
    let selected = Volume {
        file: Part::whole(directory.path().join(selected), version.clone(), 0),
        header,
        named_group: true,
    };
    let name_group = selected
        .file
        .path
        .file_name()
        .and_then(|name| name.to_str())
        .and_then(group);
    let mut found = HashMap::<u32, Vec<Volume>>::new();
    let mut candidates = 0;
    for (index, name) in directory.names().map_err(|_| ScanError::Io)?.enumerate() {
        cancel.check()?;
        if index >= MAX_DIRECTORY_NAMES {
            return Err(ScanError::Limit);
        }
        let name = name.map_err(|_| ScanError::Io)?;
        let path = Path::new(&name);
        if !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("egg"))
            || selected.file.path.file_name() == Some(name.as_os_str())
        {
            continue;
        }
        candidates += 1;
        if candidates > MAX_CANDIDATES {
            return Err(ScanError::Limit);
        }
        let Ok(mut companion) = directory.open_part(&name) else {
            continue;
        };
        let Ok(version) = SourceVersion::read(&companion) else {
            continue;
        };
        let header = match volume_header(&mut companion, version.length, cancel) {
            Ok(Some(header)) => header,
            Err(ScanError::Cancelled) => return Err(ScanError::Cancelled),
            _ => continue,
        };
        let named_group = name_group
            .zip(name.to_str().and_then(group))
            .is_some_and(|(expected, actual)| expected.eq_ignore_ascii_case(actual));
        found.entry(header.id).or_default().push(Volume {
            file: Part::whole(directory.path().join(path), version, 0),
            header,
            named_group,
        });
    }

    let mut first = selected.header;
    let mut seen = HashSet::new();
    while first.previous != 0 {
        cancel.check()?;
        visit(&mut seen, first.id)?;
        let peer = resolve(&found, &selected, first.previous)?;
        if peer.header.next != first.id {
            return Err(ScanError::Invalid);
        }
        first = peer.header;
    }
    let mut parts = Vec::new();
    let mut start = 0u64;
    let mut expected_previous = 0;
    let mut id = first.id;
    seen.clear();
    let mut physical = HashSet::new();
    while id != 0 {
        cancel.check()?;
        visit(&mut seen, id)?;
        let volume = resolve(&found, &selected, id)?;
        let mut file = volume.file.clone();
        let header = volume.header;
        if header.previous != expected_previous || !physical.insert(file.version.protected_identity)
        {
            return Err(ScanError::Invalid);
        }
        file.offset = if parts.is_empty() {
            0
        } else {
            header.payload_offset
        };
        file.length = file
            .version
            .length
            .checked_sub(file.offset)
            .filter(|length| *length > 0)
            .ok_or(ScanError::Invalid)?;
        file.start = start;
        start = start.checked_add(file.length).ok_or(ScanError::Limit)?;
        parts.push(file);
        expected_previous = id;
        id = header.next;
    }
    if parts.len() < 2 || !seen.contains(&selected.header.id) {
        return Err(ScanError::Invalid);
    }
    let name = parts[0].path.clone();
    Ok(Some((parts, name)))
}

fn visit(seen: &mut HashSet<u32>, id: u32) -> Result<(), ScanError> {
    if seen.len() >= MAX_VOLUMES {
        return Err(ScanError::Limit);
    }
    if seen.insert(id) {
        Ok(())
    } else {
        Err(ScanError::Invalid)
    }
}

#[cfg(test)]
mod tests {
    use super::super::Source;
    use super::*;
    use std::io::Read;
    use xdzip_codec_api::ReadSource;

    #[test]
    fn egg_volumes_preserve_payload_and_every_part_identity() {
        let root = std::env::temp_dir().join(format!(
            "xdzip-egg-volumes-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&root).unwrap();
        let names = ["owned.vol1.egg", "renamed.egg", "owned.vol3.egg"];
        let volumes = [
            include_bytes!("../../../../tests/fixtures/egg/split/owned.vol1.egg").as_slice(),
            include_bytes!("../../../../tests/fixtures/egg/split/owned.vol2.egg").as_slice(),
            include_bytes!("../../../../tests/fixtures/egg/split/owned.vol3.egg").as_slice(),
        ];
        for (name, bytes) in names.iter().zip(volumes) {
            std::fs::write(root.join(name), bytes).unwrap();
        }
        let original = include_bytes!("../../../../tests/fixtures/egg/multiblock.egg");
        let cancel = Cancellation::default();
        for name in names {
            let mut source = Source::open(&root.join(name), &cancel).unwrap();
            assert!(source.is_egg_split());
            assert_eq!(source.volume_lengths().unwrap().len(), 3);
            assert_eq!(source.identities().unwrap().len(), 3);
            let mut bytes = Vec::new();
            source.read_to_end(&mut bytes).unwrap();
            assert_eq!(bytes.len(), original.len() + 15);
            assert_eq!(&bytes[33..], &original[18..]);
        }
        let cached = Source::open(&root.join(names[0]), &cancel).unwrap();
        std::fs::rename(root.join(names[1]), root.join("moved-away")).unwrap();
        assert_eq!(cached.validate(), Err(ScanError::SourceChanged));
        assert!(matches!(
            Source::open(&root.join(names[2]), &cancel),
            Err(ScanError::MissingVolume)
        ));
        drop(cached);
        std::fs::remove_dir_all(root).unwrap();
    }
}
