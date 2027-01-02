//! Read-only evidence after a failed open. Never grants admission to the decoder.
use crate::source_cab;
use serde_json::{Value, json};
use std::{collections::BTreeMap, io::Read, path::Path};
use xdzip_codec_api::{Cancellation, ScanError};
use xdzip_io::VolumeDirectory;

enum Group<'a> {
    Numeric(&'a str),
    Ghost(&'a str, usize),
    Swm(&'a str, usize),
    Zip(&'a str),
    Rar(&'a str, usize),
    Legacy(&'a str),
}

fn number(s: &str) -> Option<usize> {
    (!s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
        .then(|| s.parse().unwrap_or(usize::MAX))
}

fn legacy(s: &str) -> Option<usize> {
    if s.len() != 3 || !matches!(s.as_bytes()[0], b'r'..=b'z') {
        return None;
    }
    number(&s[1..]).map(|i| 2 + (s.as_bytes()[0] - b'r') as usize * 100 + i)
}

impl<'a> Group<'a> {
    fn parse(name: &'a str, dir: &VolumeDirectory, selected: &str) -> Option<Self> {
        if let Some((base, _)) = crate::source::numbered_volume_name(name) {
            return Some(Self::Numeric(base));
        }
        let (base, ext) = name.rsplit_once('.')?;
        if ext == "gho" && !base.is_empty() {
            return Some(Self::Ghost(base, 3));
        }
        if ext == "ghs" {
            let mut found = None;
            for width in 1..=7 {
                let Some(stem) = base.get(..base.len().saturating_sub(width)) else {
                    continue;
                };
                if crate::source::ghost_number(stem, name).is_some()
                    && dir.open_part(format!("{stem}.gho").as_ref()).is_ok()
                    && found.replace(Self::Ghost(stem, width)).is_some()
                {
                    return None;
                }
            }
            return found.or_else(|| {
                base.get(..base.len().checked_sub(3)?)
                    .filter(|s| !s.is_empty())
                    .map(|s| Self::Ghost(s, 3))
            });
        }
        if ext == "swm" {
            let mut h = [0u8; 44];
            dir.open_part(selected.as_ref())
                .ok()?
                .read_exact(&mut h)
                .ok()?;
            let index = u16::from_le_bytes([h[40], h[41]]);
            let count = u16::from_le_bytes([h[42], h[43]]);
            if &h[..8] != b"MSWIM\0\0\0"
                || !(2..=1024).contains(&count)
                || !(1..=count).contains(&index)
            {
                return None;
            }
            let stem = if index == 1 {
                base
            } else {
                base.strip_suffix(&index.to_string())?
            };
            return (!stem.is_empty()).then_some(Self::Swm(stem, count as usize));
        }
        if ext == "rar" {
            if let Some((prefix, n)) = base.rsplit_once(".part")
                && number(n).is_some()
            {
                return Some(Self::Rar(prefix, n.len()));
            }
            return Some(Self::Legacy(base));
        }
        if legacy(ext).is_some() {
            let mut magic = [0; 4];
            if !ext.starts_with('z')
                || dir
                    .open_part(selected.as_ref())
                    .and_then(|mut f| f.read_exact(&mut magic))
                    .is_ok()
                    && matches!(&magic, b"Rar!" | b"RE~^")
            {
                return Some(Self::Legacy(base));
            }
        }
        (ext == "zip" || ext.strip_prefix('z').and_then(number).is_some())
            .then_some(Self::Zip(base))
    }
    fn index(&self, name: &str) -> Option<usize> {
        match self {
            Self::Ghost(base, _) => {
                if name.strip_suffix(".gho") == Some(*base) {
                    Some(1)
                } else {
                    crate::source::ghost_number(base, name)?.checked_add(1)
                }
            }
            Self::Swm(base, _) => {
                let suffix = name.strip_suffix(".swm")?.strip_prefix(base)?;
                if suffix.is_empty() {
                    Some(1)
                } else {
                    number(suffix)
                }
            }
            Self::Numeric(base) => number(name.strip_prefix(base)?.strip_prefix('.')?),
            Self::Zip(base) => number(name.strip_prefix(base)?.strip_prefix(".z")?),
            Self::Rar(base, _) => number(
                name.strip_prefix(base)?
                    .strip_prefix(".part")?
                    .strip_suffix(".rar")?,
            ),
            Self::Legacy(base) => {
                let suffix = name.strip_prefix(base)?.strip_prefix('.')?;
                if suffix == "rar" {
                    Some(1)
                } else {
                    legacy(suffix)
                }
            }
        }
    }
    fn expected(&self, i: usize) -> String {
        match self {
            Self::Ghost(base, _) if i == 1 => format!("{base}.gho"),
            Self::Ghost(base, width) => format!("{base}{:0width$}.ghs", i - 1),
            Self::Swm(base, _) if i == 1 => format!("{base}.swm"),
            Self::Swm(base, _) => format!("{base}{i}.swm"),
            Self::Numeric(base) => format!("{base}.{i:03}"),
            Self::Zip(base) => format!("{base}.z{i:02}"),
            Self::Rar(base, width) => format!("{base}.part{i:0width$}.rar"),
            Self::Legacy(base) if i == 1 => format!("{base}.rar"),
            Self::Legacy(base) => format!(
                "{base}.{}{:02}",
                char::from(b'r' + ((i - 2) / 100) as u8),
                (i - 2) % 100
            ),
        }
    }
}

fn row(dir: &VolumeDirectory, name: &str, state: &str) -> Value {
    if state == "missing" {
        return json!({"name":name,"state":state});
    }
    let size = dir
        .open_part(name.as_ref())
        .and_then(|f| f.metadata())
        .ok()
        .map(|m| m.len());
    let state = match (state, size) {
        ("found", None) => "unreadable",
        ("found", Some(0)) => "size",
        _ => state,
    };
    json!({"name":name,"state":state,"size":size})
}

fn numbered(
    dir: &VolumeDirectory,
    group: Group,
    names: &[String],
    control: &Cancellation,
) -> Result<Value, ScanError> {
    let mut parts = BTreeMap::<usize, Vec<&str>>::new();
    let mut tails = Vec::new();
    let mut extras = Vec::new();
    let mut end = if let Group::Swm(_, count) = group {
        Some(count)
    } else {
        None
    };
    let mut count = 0;
    for name in names {
        control.check()?;
        let lower = name.to_ascii_lowercase();
        if let Some(i) = group.index(&lower) {
            if i == 0 || i > 1024 {
                extras.push(row(dir, name, "name"));
            } else {
                parts.entry(i).or_default().push(name);
            }
        } else if let Group::Zip(base) = group
            && lower == format!("{base}.zip")
        {
            tails.push(name);
        } else {
            continue;
        }
        count += 1;
        if count > 1024 {
            return Err(ScanError::Limit);
        }
    }
    if tails.len() == 1
        && let Ok(mut f) = dir.open_part(tails[0].as_ref())
    {
        end = xdzip_codec_zip::split::end_disk(&mut f)
            .ok()
            .map(|n| n as usize);
    }
    if matches!(group, Group::Ghost(..))
        && let Some((last, names)) = parts.last_key_value()
    {
        use std::io::{Seek, SeekFrom};
        if names.len() == 1
            && let Ok(mut f) = dir.open_part(names[0].as_ref())
        {
            let mut tag = [0u8; 10];
            if f.seek(SeekFrom::End(-34)).is_ok()
                && f.read_exact(&mut tag).is_ok()
                && tag == [35, 0, 0, 0, 216, 24, 47, 1, 24, 0]
            {
                end = Some(*last);
            } else if *last < 1024 {
                extras.push(row(dir, &group.expected(*last + 1), "missing"));
            }
        }
    }
    let last = parts
        .keys()
        .next_back()
        .copied()
        .unwrap_or(0)
        .max(end.unwrap_or(0));
    if last > 1024 {
        return Err(ScanError::Limit);
    }
    if extras.is_empty()
        && (last == 0 || (matches!(group, Group::Legacy(_)) && last == 1 && count == 1))
    {
        return Ok(json!({}));
    }
    let mut rows = Vec::new();
    let mut reference = None;
    for i in 1..=last {
        control.check()?;
        let expected = group.expected(i);
        if let Some(set) = parts.get(&i) {
            for name in set {
                let anomaly = set.len() > 1
                    || (!matches!(group, Group::Ghost(..))
                        && !name.eq_ignore_ascii_case(&expected))
                    || end.is_some_and(|n| i > n);
                let mut entry = row(dir, name, if anomaly { "name" } else { "found" });
                if entry["state"] == "found"
                    && matches!(group, Group::Numeric(_))
                    && let Some(size) = entry["size"].as_u64()
                {
                    let first = *reference.get_or_insert(size);
                    if size > first || (i < last && size < first) {
                        entry["state"] = json!("size");
                    }
                }
                rows.push(entry);
            }
        } else {
            rows.push(row(dir, &expected, "missing"));
        }
    }
    if let Group::Zip(base) = group {
        if tails.is_empty() {
            rows.push(row(dir, &format!("{base}.zip"), "missing"));
        }
        for name in &tails {
            rows.push(row(
                dir,
                name,
                if tails.len() > 1 { "name" } else { "found" },
            ));
        }
    }
    rows.extend(extras);
    Ok(json!({"unknown":end.is_none(),"rows":rows}))
}

fn cabinets(
    dir: &VolumeDirectory,
    selected: &str,
    names: &[String],
    control: &Cancellation,
) -> Result<Value, ScanError> {
    let mut lookup = BTreeMap::new();
    for name in names {
        lookup
            .entry(name.to_lowercase())
            .and_modify(|v| *v = None)
            .or_insert(Some(name));
    }
    let load = |name: &str| {
        source_cab::header(
            &mut dir.open_part(name.as_ref()).map_err(|_| ScanError::Io)?,
            control,
        )
    };
    let origin = load(selected)?;
    if origin.prev.is_none() && origin.next.is_none() {
        return Ok(json!({}));
    }
    let mut rows = BTreeMap::from([(origin.index, row(dir, selected, "found"))]);
    let mut unknown = true;
    for forward in [false, true] {
        let mut index = origin.index;
        let mut link = if forward {
            origin.next.clone()
        } else {
            origin.prev.clone()
        };
        let mut previous = selected.to_lowercase();
        while let Some(raw) = link {
            control.check()?;
            index = if forward {
                index.checked_add(1)
            } else {
                index.checked_sub(1)
            }
            .filter(|i| *i < 1024)
            .ok_or(ScanError::Limit)?;
            let key = source_cab::leaf(&raw)?;
            let name = match lookup.get(&key) {
                None => {
                    rows.insert(index, row(dir, &key, "missing"));
                    break;
                }
                Some(None) => {
                    rows.insert(index, row(dir, &key, "name"));
                    break;
                }
                Some(Some(n)) => n,
            };
            let Ok(h) = load(name) else {
                rows.insert(index, row(dir, name, "unreadable"));
                break;
            };
            let reciprocal = if forward { &h.prev } else { &h.next };
            if h.index != index
                || h.set != origin.set
                || reciprocal
                    .as_deref()
                    .and_then(|v| source_cab::leaf(v).ok())
                    .as_ref()
                    != Some(&previous)
            {
                rows.insert(index, row(dir, name, "name"));
                break;
            }
            rows.insert(index, row(dir, name, "found"));
            previous = key;
            link = if forward { h.next } else { h.prev };
            if forward && link.is_none() {
                unknown = false;
            }
        }
    }
    Ok(
        json!({"unknown":unknown && origin.next.is_some(),"rows":rows.into_values().collect::<Vec<_>>()}),
    )
}

pub(crate) fn diagnose(path: &Path, control: &Cancellation) -> Result<Vec<u8>, ScanError> {
    let selected = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or(ScanError::Invalid)?;
    let lower = selected.to_ascii_lowercase();
    let dir = VolumeDirectory::open(path).map_err(|_| ScanError::Io)?;
    let group = Group::parse(&lower, &dir, selected);
    if group.is_none() && !lower.ends_with(".cab") {
        return Ok(b"{}".to_vec());
    }
    let mut names = Vec::new();
    let mut bytes = 0;
    for (count, item) in dir.names().map_err(|_| ScanError::Io)?.enumerate() {
        control.check()?;
        if count >= 100_000 {
            return Err(ScanError::Limit);
        }
        if let Ok(name) = item.map_err(|_| ScanError::Io)?.into_string() {
            bytes += name.len();
            if bytes > 16 << 20 {
                return Err(ScanError::Limit);
            }
            names.push(name);
        }
    }
    let result = if let Some(group) = group {
        numbered(&dir, group, &names, control)?
    } else {
        cabinets(&dir, selected, &names, control)?
    };
    control.check()?;
    dir.validate().map_err(|_| ScanError::SourceChanged)?;
    serde_json::to_vec(&result).map_err(|_| ScanError::Limit)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn image_names_include_primary_and_numbered_siblings() {
        let g = Group::Ghost("disk", 4);
        assert_eq!(g.index("disk0002.ghs"), Some(3));
        assert_eq!(g.expected(2), "disk0001.ghs");
        let w = Group::Swm("win", 3);
        assert_eq!(w.index("win.swm"), Some(1));
        assert_eq!(w.expected(2), "win2.swm");
    }
    #[test]
    fn volume_diagnostic_distinguishes_gaps_and_short_last() {
        let temp = std::env::temp_dir().join(format!("xdzip-volume-diag-{}", std::process::id()));
        std::fs::create_dir(&temp).unwrap();
        let scan = |name: &str| -> Value {
            serde_json::from_slice(&diagnose(&temp.join(name), &Cancellation::default()).unwrap())
                .unwrap()
        };
        for (first, missing, last) in [
            ("a.zip.001", "a.zip.002", "a.zip.003"),
            ("b.7z.001", "b.7z.002", "b.7z.003"),
            ("c.z01", "c.z02", "c.z03"),
            ("d.part01.rar", "d.part02.rar", "d.part03.rar"),
            ("e.rar", "e.r00", "e.r01"),
        ] {
            std::fs::write(temp.join(first), b"1234").unwrap();
            std::fs::write(temp.join(last), b"1").unwrap();
            let report = scan(last);
            assert_eq!(report["unknown"], true);
            assert_eq!(report["rows"][1]["name"], missing);
            assert_eq!(report["rows"][1]["state"], "missing");
            assert_eq!(report["rows"][2]["state"], "found");
            if first == "c.z01" {
                assert_eq!(report["rows"][3]["name"], "c.zip");
            }
            std::fs::write(temp.join(missing), b"1234").unwrap();
            assert_eq!(scan(first)["rows"][1]["state"], "found");
        }
        std::fs::write(temp.join("a.zip.002"), b"1").unwrap();
        std::fs::write(temp.join("a.zip.04"), b"1").unwrap();
        let report = scan("a.zip.001");
        assert_eq!(report["rows"][1]["state"], "size");
        assert_eq!(report["rows"][3]["state"], "name");
        // A numbered entry point must report the primary as part one and
        // preserve a hole even if the last volume is present.
        std::fs::write(temp.join("disk.gho"), b"part").unwrap();
        let mut last = [0u8; 34];
        last[..10].copy_from_slice(&[35, 0, 0, 0, 216, 24, 47, 1, 24, 0]);
        std::fs::write(temp.join("disk0002.ghs"), last).unwrap();
        let report = scan("disk0002.ghs");
        assert_eq!(report["rows"][1]["name"], "disk0001.ghs");
        assert_eq!(report["rows"][1]["state"], "missing");
        assert_eq!(report["unknown"], false);
        let mut swm = [0u8; 44];
        swm[..8].copy_from_slice(b"MSWIM\0\0\0");
        swm[40] = 2;
        swm[42] = 3;
        std::fs::write(temp.join("media2.swm"), swm).unwrap();
        let report = scan("media2.swm");
        assert_eq!(report["rows"][0]["name"], "media.swm");
        assert_eq!(report["rows"][2]["name"], "media3.swm");
        assert_eq!(report["rows"][2]["state"], "missing");
        std::fs::write(temp.join("ordinary.zip"), b"bad").unwrap();
        assert!(scan("ordinary.zip")["rows"].is_null());
        std::fs::remove_dir_all(temp).unwrap();
    }
}
