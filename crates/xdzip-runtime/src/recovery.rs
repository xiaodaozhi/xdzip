//! A standalone, read-only ZIP scan with optional isolated publication.
//! It never installs the damaged source as a browsable or editable session.
use crate::service::scan_error;
use crate::source::{Source, SourceVersion};
use serde_json::json;
use std::{
    collections::BTreeMap,
    io::{Read, Seek, SeekFrom},
    path::Path,
};
use xdzip_codec_api::Cancellation;
use xdzip_codec_zip::recovery::{self, Candidate, Status};
use xdzip_domain::path::PortablePath;
use xdzip_io::{ExtractionTarget, OutputError, Workspace};

type Result<T> = std::result::Result<T, &'static str>;

fn check(cancel: &Cancellation) -> Result<()> {
    cancel.check().map_err(|_| "cancelled")
}

// Tie a desktop export to exactly the bytes the user reviewed. Reopen the
// source independently and never accept offsets or file names from the UI.
fn fingerprint(source: &mut Source, cancel: &Cancellation) -> Result<String> {
    source.seek(SeekFrom::Start(0)).map_err(|_| "source_io")?;
    let mut hash = blake3::Hasher::new();
    let mut buf = vec![0; 128 << 10];
    loop {
        check(cancel)?;
        let n = source.read(&mut buf).map_err(|_| "source_io")?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    Ok(hash.finalize().to_hex().to_string())
}

fn publish(
    item: &Candidate,
    source: &mut Source,
    work: &mut Workspace,
    indices: &mut BTreeMap<String, usize>,
    cancel: &Cancellation,
) -> Result<String> {
    let mut stage = work.stage().map_err(|e| e.code())?;
    item.replay(source, &mut stage, cancel)?;
    #[cfg(windows)]
    if let Some(zone) = source.origin_zone().map_err(scan_error)? {
        stage.preserve_origin(zone).map_err(|e| e.code())?;
    }
    let (prefix, leaf) = item
        .name
        .split_at(item.name.rfind('/').map_or(0, |n| n + 1));
    let number = indices.entry(item.name.clone()).or_default();
    // The temporary file is private until a no-replace commit succeeds.
    // Native conflicts retry the same sealed bytes under a numbered name.
    for _ in 0..=4096 {
        check(cancel)?;
        let name = if *number == 0 {
            item.name.clone()
        } else {
            let renamed =
                crate::extraction::numbered(leaf, false, 255.min(4096 - prefix.len()), *number)?;
            format!("{prefix}{renamed}")
        };
        *number += 1;
        let path = PortablePath::parse(&name).ok_or("unsafe_name")?;
        source.validate().map_err(scan_error)?;
        check(cancel)?;
        match work.commit_with_parent(&mut stage, &path, None, None) {
            Ok(_) => return Ok(name),
            Err(OutputError::Conflict) => continue,
            Err(error) => return Err(error.code()),
        }
    }
    Err("rename_limit")
}

pub(crate) fn run(
    path: &str,
    directory: &str,
    expected: &str,
    cancel: &Cancellation,
) -> Result<Vec<u8>> {
    check(cancel)?;
    let path = Path::new(path);
    let file = xdzip_io::open_regular_readonly(path).map_err(|_| "source_io")?;
    let version = SourceVersion::read(&file).map_err(scan_error)?;
    let mut source = Source::new(file, path.into(), version);
    if source.length() > recovery::MAX_SOURCE {
        return Err("resource_limit");
    }
    let token = fingerprint(&mut source, cancel)?;
    if !expected.is_empty() && expected != token {
        return Err("source_changed");
    }
    let entries = recovery::scan(&mut source, cancel)?;
    source.validate().map_err(scan_error)?;
    check(cancel)?;
    let verified = entries
        .iter()
        .filter(|e| e.status == Status::Verified)
        .count();
    let mut output = String::new();
    let mut workspace = None;
    if !directory.is_empty() && verified != 0 {
        let target = ExtractionTarget::open(
            Path::new(directory),
            &source.identities().map_err(scan_error)?,
        )
        .map_err(|e| e.code())?;
        let folder = PortablePath::parse("Recovered").expect("fixed portable name");
        let grant = target
            .output(Some(&folder), true, || cancel.check().is_err())
            .map_err(|e| e.code())?;
        output = grant
            .display_path()
            .to_str()
            .ok_or("unsafe_name")?
            .to_owned();
        workspace = Some(grant.workspace(0).map_err(|e| e.code())?);
    }
    let mut indices = BTreeMap::new();
    let mut rows = Vec::with_capacity(entries.len());
    let (mut failed, mut unverified, mut exported, mut write_failed) = (0, 0, 0, 0);
    for item in entries {
        check(cancel)?;
        let mut actual = String::new();
        let (state, reason) = match item.status {
            Status::Verified => {
                let mut reason = "";
                if let Some(work) = &mut workspace {
                    match publish(&item, &mut source, work, &mut indices, cancel) {
                        Ok(name) => {
                            actual = name;
                            exported += 1;
                        }
                        Err(error @ ("cancelled" | "source_changed" | "source_io")) => {
                            return Err(error);
                        }
                        Err(error) => {
                            write_failed += 1;
                            reason = error;
                        }
                    }
                }
                ("verified", reason)
            }
            Status::Failed(error) => {
                failed += 1;
                ("failed", error)
            }
            Status::Unverified(error) => {
                unverified += 1;
                ("unverified", error)
            }
        };
        rows.push(json!({
            "offset": item.offset, "name": item.name, "size": item.size(),
            "status": state, "reason": reason, "output": actual
        }));
    }
    source.validate().map_err(scan_error)?;
    serde_json::to_vec(&json!({
        "entries": rows, "fingerprint": token, "directory": output,
        "verified": verified, "unverified": unverified, "failed": failed,
        "exported": exported, "write_failed": write_failed
    }))
    .map_err(|_| "internal_error")
}
