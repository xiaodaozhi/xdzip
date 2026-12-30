//! Candidate names are hints only. Rebuild the allowlist on the worker for every check.
use super::*;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};
use unicode_normalization::UnicodeNormalization;

fn key(name: &str) -> String {
    name.nfc().collect::<String>().to_lowercase()
}

fn algorithm(name: &str) -> Option<&'static str> {
    let lower = name.to_ascii_lowercase();
    let suffix = lower.strip_suffix(".txt").unwrap_or(&lower);
    Some(match suffix.rsplit('.').next()? {
        "sha256" | "sha256sums" => "sha256",
        "sha512" | "sha512sums" => "sha512",
        "sha1" | "sha1sums" => "sha1",
        "md5" | "md5sums" => "md5",
        "sfv" | "crc32" => "crc32",
        "blake3" | "b3" | "b3sums" => "blake3",
        _ => return None,
    })
}

struct Candidate {
    name: String,
    algorithm: &'static str,
    index: Option<usize>,
}

fn candidates(a: &Archive, cancel: &Cancellation) -> Result<BTreeMap<String, Candidate>> {
    let mut found = BTreeMap::new();
    let mut seen = BTreeSet::new();
    let mut add = |name: &str, index: Option<usize>, algorithm| {
        let scope = if index.is_some() { "inside" } else { "beside" };
        let id = format!("{scope}:{name}");
        if !seen.insert(key(&id)) {
            return Err("input_collision");
        }
        if found.len() >= 128 {
            return Err("resource_limit");
        }
        found.insert(
            id,
            Candidate {
                name: name.into(),
                index,
                algorithm,
            },
        );
        Ok(())
    };
    if !a.source.nested()
        && !a.source.is_split()
        && let Some(parent) = a.source.display_path().parent()
        && let Ok(items) = std::fs::read_dir(parent)
    {
        let Some(file) = a.source.display_path().file_name().and_then(|s| s.to_str()) else {
            return Err("unsafe_name");
        };
        let stem = file.rsplit_once('.').map_or(file, |(s, _)| s);
        for item in items.take(4096) {
            check(cancel)?;
            let Ok(item) = item else { continue };
            let Ok(name) = item.file_name().into_string() else {
                continue;
            };
            let Some(algo) = algorithm(&name) else {
                continue;
            };
            let lower = name.to_ascii_lowercase();
            let base = lower.strip_suffix(".txt").unwrap_or(&lower);
            if let Some((prefix, _)) = base.rsplit_once('.')
                && !prefix.eq_ignore_ascii_case(file)
                && !prefix.eq_ignore_ascii_case(stem)
                && !matches!(prefix, "checksums" | "checksum" | "sums")
            {
                continue;
            }
            if name != file
                && manifest::path(&name).is_ok()
                && item.file_type().is_ok_and(|t| t.is_file())
            {
                add(&name, None, algo)?;
            }
        }
    }
    // Disk-backed sessions have no complete in-memory name list. Never use a
    // partial view to resolve a manifest or establish uniqueness.
    if a.disk.is_some() {
        return Ok(found);
    }
    for (idx, e) in a.rows.iter().enumerate() {
        check(cancel)?;
        if !e.directory
            && let Some(algo) = algorithm(&e.display_name)
        {
            add(&e.display_name, Some(idx), algo)?;
        }
    }
    Ok(found)
}

fn internal(a: &Archive, idx: usize, cancel: &Cancellation) -> Result<Vec<u8>> {
    let e = &a.rows[idx];
    manifest::path(&e.display_name)?;
    if e.link || e.warning || !e.payload_supported() || e.name_bytes() != e.display_name.as_bytes()
    {
        return Err("unsafe_input");
    }
    if e.size > manifest::LIMIT as u64 {
        return Err("resource_limit");
    }
    let mut source = a.source.fork().map_err(|_| "source_changed")?;
    let mut reader = crate::formats::open_payload(
        a.format,
        source.file(),
        &a.rows,
        cancel,
        a.password.as_ref(),
    )
    .map_err(decoding)?;
    let mut work = MAX_TASK_BYTES;
    let mut sink = Sink {
        hash: Hash::Manifest(Vec::new()),
        left: Some(e.size),
        bytes: 0,
        work: &mut work,
        auxiliary: &mut AuxiliaryBudget::default(),
        cancel,
    };
    reader
        .decode_with_password(
            e,
            &mut sink,
            cancel,
            a.password.as_ref().map(|p| p.expose()),
        )
        .map_err(decoding)?;
    if sink.left != Some(0) {
        return Err("integrity_error");
    }
    let Hash::Manifest(bytes) = sink.hash else {
        unreachable!()
    };
    Ok(bytes)
}

pub(super) fn run(a: &Archive, id: &str, cancel: &Cancellation) -> Result<Option<Vec<u8>>> {
    let mut found = candidates(a, cancel)?;
    if id.is_empty() {
        if found.is_empty() {
            return Ok(None);
        }
        let items: Vec<_> = found.into_iter().map(|(id, c)| {
            json!({"id": id, "name": c.name, "internal": c.index.is_some(), "algorithm": c.algorithm})
        }).collect();
        return serde_json::to_vec(&json!({"candidates":items}))
            .map(Some)
            .map_err(|_| "internal_error");
    }
    let candidate = found.remove(id).ok_or("invalid_manifest")?;
    let mut report;
    if let Some(idx) = candidate.index {
        let bytes = internal(a, idx, cancel)?;
        report = Report::from_bytes(candidate.algorithm, &bytes, cancel)?;
        if let Some((prefix, _)) = candidate.name.rsplit_once('/') {
            report.relative_to(&format!("{prefix}/"))?;
        }
        // Resolve all matches and reject ambiguous aliases before decoding any target.
        let wanted: BTreeSet<_> = report.names().iter().map(|n| key(n)).collect();
        let mut seen = BTreeSet::new();
        let mut indices = vec![];
        for (i, e) in a.rows.iter().enumerate() {
            check(cancel)?;
            let k = key(e.display_name.trim_end_matches('/'));
            if !wanted.contains(&k) {
                continue;
            }
            if !seen.insert(k) {
                return Err("input_collision");
            }
            if e.directory
                || e.link
                || e.warning
                || e.name_bytes() != e.display_name.as_bytes()
                || i == idx
            {
                return Err("unsafe_input");
            }
            if report.wanted(&e.display_name) {
                indices.push(i);
            }
        }
        hash_archive(a, indices, &mut report, cancel)?;
    } else {
        let root = ManifestRoot::open(a.source.display_path().parent().ok_or("unsafe_input")?)
            .map_err(|e| e.code())?;
        let mut reader = root
            .member(&manifest::path(&candidate.name)?)
            .map_err(|e| e.code())?
            .ok_or("source_io")?;
        let bytes = manifest::read_bytes(&mut reader, cancel)?;
        report = Report::from_bytes(candidate.algorithm, &bytes, cancel)?;
        // Never walk sibling paths named by a shared SUMS file.
        let name = a
            .source
            .display_path()
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or("unsafe_name")?;
        report.restrict_to(name)?;
        report.read(
            name,
            &mut a.source.fork().map_err(|_| "source_changed")?,
            cancel,
        )?;
    }
    report.finish(cancel).map(Some)
}
