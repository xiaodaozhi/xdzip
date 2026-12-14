//! ALZ volume names and host-owned views that omit each volume's framing.
use super::{Part, SourceVersion, admit_parts, open_companion};
use std::collections::{BTreeMap, HashSet};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;
use xdzip_codec_api::{Cancellation, ScanError};
use xdzip_io::VolumeDirectory;

const ALZ: [u8; 4] = *b"ALZ\x01";
const END: [u8; 4] = *b"CLZ\x02";
const SPLIT: [u8; 4] = *b"CLZ\x03";
const HEADER: u64 = 8;
const TRAILER: u64 = 16;
const MAX_VOLUMES: usize = 1000;

fn slot(extension: &str) -> Option<usize> {
    if extension.eq_ignore_ascii_case("alz") {
        return Some(0);
    }
    let &[letter, tens, units] = extension.as_bytes() else {
        return None;
    };
    let letter = letter.to_ascii_lowercase();
    if !letter.is_ascii_lowercase() || !tens.is_ascii_digit() || !units.is_ascii_digit() {
        return None;
    }
    let index = usize::from(letter - b'a') * 100
        + usize::from(tens - b'0') * 10
        + usize::from(units - b'0')
        + 1;
    (index < MAX_VOLUMES).then_some(index)
}

fn ending(file: &mut File, length: u64, offset_from_end: u64) -> Result<[u8; 4], ScanError> {
    if length < offset_from_end {
        return Ok([0; 4]);
    }
    file.seek(SeekFrom::Start(length - offset_from_end))
        .map_err(|_| ScanError::Io)?;
    let mut marker = [0; 4];
    file.read_exact(&mut marker)
        .map_err(|error| ScanError::from_source_error(&error))?;
    Ok(marker)
}

fn final_frame(file: &mut File, length: u64) -> Result<bool, ScanError> {
    Ok(ending(file, length, 4)? == END || ending(file, length, TRAILER + 4)? == END)
}

pub(super) fn volumes(
    selected: &str,
    magic: &[u8; 4],
    selected_file: &mut File,
    version: &SourceVersion,
    directory: Option<&VolumeDirectory>,
    cancel: &Cancellation,
) -> Result<Option<(Vec<Part>, PathBuf)>, ScanError> {
    let Some((basename, extension)) = selected.rsplit_once('.') else {
        return Ok(None);
    };
    let Some(selected_slot) = slot(extension) else {
        return Ok(None);
    };
    if selected_slot == 0 && (*magic != ALZ || final_frame(selected_file, version.length)?) {
        return Ok(None);
    }
    let explicit_split =
        selected_slot == 0 && ending(selected_file, version.length, TRAILER)? == SPLIT;
    let Some(directory) = directory else {
        return if explicit_split {
            Err(ScanError::MissingVolume)
        } else {
            Ok(None)
        };
    };
    let mut named = BTreeMap::new();
    for (scanned, item) in directory.names().map_err(|_| ScanError::Io)?.enumerate() {
        cancel.check()?;
        if scanned >= 100_000 {
            return Err(ScanError::Limit);
        }
        let item = item.map_err(|_| ScanError::Io)?;
        let Some((base, extension)) = item.to_str().and_then(|name| name.rsplit_once('.')) else {
            continue;
        };
        if let Some(index) = slot(extension)
            && base.eq_ignore_ascii_case(basename)
            && named.insert(index, directory.path().join(&item)).is_some()
        {
            return Err(ScanError::Invalid);
        }
    }
    let Some(first) = named.get(&0) else {
        return Ok(None);
    };
    let name = first.clone();
    let first_version = if selected_slot != 0 {
        let mut first = open_companion(directory, first)?;
        let first_version = SourceVersion::read(&first)?;
        let mut header = [0; 4];
        if first_version.length < HEADER {
            return Ok(None);
        }
        first
            .read_exact(&mut header)
            .map_err(|error| ScanError::from_source_error(&error))?;
        if header != ALZ || final_frame(&mut first, first_version.length)? {
            return Ok(None);
        }
        first_version
    } else {
        version.clone()
    };
    if named.len() == 1 {
        return if explicit_split {
            Err(ScanError::MissingVolume)
        } else {
            Ok(None)
        };
    }
    if named
        .last_key_value()
        .is_none_or(|(last, _)| *last + 1 != named.len())
    {
        return Err(ScanError::MissingVolume);
    }
    let mut parts = admit_parts(
        directory,
        named.into_values().collect(),
        selected,
        version,
        cancel,
    )?;
    if parts[0].version != first_version {
        return Err(ScanError::SourceChanged);
    }
    let last_index = parts.len() - 1;
    let last = &parts[last_index];
    let mut last_file = open_companion(directory, &last.path)?;
    if SourceVersion::read(&last_file)? != last.version {
        return Err(ScanError::SourceChanged);
    }
    if !final_frame(&mut last_file, last.version.length)?
        && ending(&mut last_file, last.version.length, TRAILER)? == SPLIT
    {
        return Err(ScanError::MissingVolume);
    }
    let mut start = 0u64;
    let mut identities = HashSet::with_capacity(parts.len());
    for (index, part) in parts.iter_mut().enumerate() {
        cancel.check()?;
        if !identities.insert(part.version.protected_identity) {
            return Err(ScanError::Invalid);
        }
        part.offset = if index == 0 { 0 } else { HEADER };
        let trailer = if index == last_index { 0 } else { TRAILER };
        part.length = part
            .version
            .length
            .checked_sub(part.offset + trailer)
            .filter(|length| *length > 0 && (index > 0 || *length >= HEADER))
            .ok_or(ScanError::Invalid)?;
        part.start = start;
        start = start.checked_add(part.length).ok_or(ScanError::Limit)?;
    }
    Ok(Some((parts, name)))
}

#[cfg(test)]
mod tests {
    use super::super::Source;
    use super::*;

    #[test]
    fn named_alz_sources_preserve_payload_boundaries_and_refuse_incomplete_sets() {
        use xdzip_codec_api::ReadSource;

        let root = std::env::temp_dir().join(format!(
            "xdzip-alz-volume-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&root).unwrap();
        let names = ["split.alz", "split.A00", "split.a01"];
        let volumes = [
            include_bytes!("../../../../tests/fixtures/alz/split/split.alz").as_slice(),
            include_bytes!("../../../../tests/fixtures/alz/split/split.a00").as_slice(),
            include_bytes!("../../../../tests/fixtures/alz/split/split.a01").as_slice(),
        ];
        let original = include_bytes!("../../../../tests/fixtures/alz/bzip2.alz");
        let cancel = Cancellation::default();
        for (name, bytes) in names.iter().zip(volumes) {
            std::fs::write(root.join(name), bytes).unwrap();
        }
        for name in names {
            let mut source = Source::open(&root.join(name), &cancel).unwrap();
            assert!(source.is_split());
            assert_eq!(
                source.volume_lengths(),
                Some(&[11, volumes[1].len() as u64 - 24, 52][..])
            );
            assert_eq!(source.identities().unwrap().len(), 3);
            let mut data = Vec::new();
            source.read_to_end(&mut data).unwrap();
            assert_eq!(data, original);
            source.seek(SeekFrom::Start(9)).unwrap();
            let mut header = [0; 12];
            source.read_exact(&mut header).unwrap();
            assert_eq!(header, original[9..21]);
        }
        let cached = Source::open(&root.join(names[0]), &cancel).unwrap();
        std::fs::remove_file(root.join(names[2])).unwrap();
        assert_eq!(cached.validate(), Err(ScanError::SourceChanged));
        drop(cached);
        assert!(matches!(
            Source::open(&root.join(names[0]), &cancel),
            Err(ScanError::MissingVolume)
        ));
        // The final ALZ signature can cross the physical boundary, too.
        let short_final = &volumes[2][volumes[2].len() - 2..];
        let mut shorter_last = volumes[2][..HEADER as usize].to_vec();
        shorter_last.extend_from_slice(short_final);
        std::fs::write(root.join(names[2]), shorter_last).unwrap();
        let middle_cut = volumes[1].len() - TRAILER as usize;
        let shifted_middle = [
            &volumes[1][..middle_cut],
            &volumes[2][HEADER as usize..volumes[2].len() - 2],
            &volumes[1][middle_cut..],
        ]
        .concat();
        std::fs::write(root.join(names[1]), shifted_middle).unwrap();
        let mut shifted = Source::open(&root.join(names[2]), &cancel).unwrap();
        let mut joined = Vec::new();
        shifted.read_to_end(&mut joined).unwrap();
        assert_eq!(joined, original);
        drop(shifted);
        std::fs::write(root.join(names[2]), volumes[2]).unwrap();
        std::fs::remove_file(root.join(names[1])).unwrap();
        assert!(matches!(
            Source::open(&root.join(names[2]), &cancel),
            Err(ScanError::MissingVolume)
        ));
        std::fs::write(root.join(names[0]), original).unwrap();
        assert!(
            !Source::open(&root.join(names[0]), &cancel)
                .unwrap()
                .is_split()
        );
        std::fs::remove_dir_all(root).unwrap();
    }
}
