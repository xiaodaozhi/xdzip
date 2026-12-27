//! Inspect only application-issued leases. Names from a report never become paths.
use super::*;
use std::time::{SystemTime, UNIX_EPOCH};

/// Private cache summary. The opaque key binds an approved cleanup to this exact lease.
#[derive(Debug)]
pub struct CacheItem {
    /// Purpose independent of user names.
    pub kind: &'static str,
    /// Status or retention reason.
    pub state: &'static str,
    /// Logical size including lease.
    pub size: u64,
    /// Latest observed write in seconds.
    pub modified: u64,
    /// Handle identity for revalidation, never a user path.
    pub key: String,
}

fn scan(
    parent: &Dir,
    kind: &'static str,
    items: &mut Vec<CacheItem>,
    approved: &[String],
    budget: &mut usize,
) -> Result<(), OutputError> {
    let index = kind == "index";
    let prefix = if index { "xdzip-index-" } else { "open-" };
    for item in parent.entries().map_err(failure)? {
        *budget = budget.checked_sub(1).ok_or(OutputError::Limit)?;
        let name = item.map_err(failure)?.file_name();
        let Some(text) = name.to_str() else { continue };
        if kind == "open" && text.starts_with("viewer-") && text.len() == 13 {
            if let Ok(view) = parent.open_dir_nofollow(&name) {
                scan(&view, "preview", items, approved, budget)?;
            }
            continue;
        }
        let Some(hex) = text.strip_prefix(prefix) else {
            continue;
        };
        if hex.len() != 32 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        let Ok(dir) = parent.open_dir_nofollow(&name) else {
            continue;
        };
        let handle = directory_file(&dir)?;
        if private::check(&handle, true).is_err() {
            continue;
        }
        let mut options = private_options();
        options.read(true).write(true);
        let Ok(mut lease) = dir.open_with("lease", &options).map(|f| f.into_std()) else {
            continue;
        };
        let info = lease.metadata().map_err(failure)?;
        let active = lease.try_lock().is_err();
        let mut marker = [0u8; 16];
        if !info.is_file()
            || info.len() != 16
            || private::check(&lease, false).is_err()
            || (!active
                && (lease.read_exact(&mut marker).is_err()
                    || marker
                        .iter()
                        .map(|b| format!("{b:02x}"))
                        .collect::<String>()
                        != hex))
        {
            continue;
        }
        let identity = FileIdentity::read(&handle).map_err(failure)?;
        let mid = FileIdentity::read(&lease).map_err(failure)?;
        let mut size = 16u64;
        let mut time = info.modified().map_err(failure)?;
        let mut safe = true;
        let mut files = Vec::new();
        let mut payload = None;
        let mut queue = vec![(dir.try_clone().map_err(failure)?, 0)];
        while let Some((current, depth)) = queue.pop() {
            for file in current.entries().map_err(failure)? {
                *budget = budget.checked_sub(1).ok_or(OutputError::Limit)?;
                let filename = file.map_err(failure)?.file_name();
                if depth == 0 && filename == "lease" {
                    continue;
                }
                let Ok(meta) = current.symlink_metadata(&filename) else {
                    safe = false;
                    continue;
                };
                if meta.is_dir() {
                    if index || depth != 0 || filename != "payload" {
                        safe = false;
                    } else {
                        payload = Some(current.open_dir_nofollow(&filename).map_err(failure)?);
                    }
                    if depth < 32
                        && let Ok(child) = current.open_dir_nofollow(&filename)
                    {
                        queue.push((child, depth + 1));
                    }
                    continue;
                }
                if !meta.is_file() || (!index && depth == 0) {
                    safe = false;
                    continue;
                }
                time = time.max(meta.modified().map_err(failure)?.into_std());
                size = size.saturating_add(meta.len());
                let Some(filename) = filename.to_str() else {
                    safe = false;
                    continue;
                };
                if index
                    && filename
                        .strip_suffix(".part")
                        .and_then(|n| n.parse::<u64>().ok())
                        .is_none()
                {
                    safe = false;
                    continue;
                }
                if !active && safe {
                    let Ok(file) = current.open_with(filename, &options).map(|v| v.into_std())
                    else {
                        safe = false;
                        continue;
                    };
                    files.push((
                        filename.to_owned(),
                        FileIdentity::read(&file).map_err(failure)?,
                    ));
                }
            }
        }
        let stamp = time.duration_since(UNIX_EPOCH).unwrap_or_default();
        let expired = SystemTime::now()
            .duration_since(time)
            .is_ok_and(|d| d.as_secs() > 7 * 86400);
        let key = format!(
            "{}-{}-{}-{}",
            identity.encode(),
            mid.encode(),
            size,
            stamp.as_nanos()
        );
        let state = if active {
            "active"
        } else if !safe {
            "protected"
        } else if !expired {
            "recent"
        } else {
            "available"
        };
        let mut row = CacheItem {
            kind,
            state,
            key,
            modified: stamp.as_secs(),
            size,
        };
        if state == "available" && approved.contains(&row.key) {
            // The lease stays locked while removing identity-checked children. A new
            // or unrecognized child prevents the final nonrecursive directory removal.
            let remove = || -> Result<(), OutputError> {
                for (child, id) in files {
                    remove_known(payload.as_ref().unwrap_or(&dir), &child, id)?;
                }
                if let Some(payload) = payload {
                    let expected =
                        FileIdentity::read(&directory_file(&payload)?).map_err(failure)?;
                    let opened = dir.open_dir_nofollow("payload").map_err(failure)?;
                    if FileIdentity::read(&directory_file(&opened)?).map_err(failure)? != expected {
                        return Err(OutputError::TargetChanged);
                    }
                    drop(payload);
                    drop(opened);
                    dir.remove_dir("payload").map_err(failure)?;
                }
                drop(lease);
                remove_known(&dir, "lease", mid)?;
                drop(handle);
                drop(dir);
                let check = parent.open_dir_nofollow(&name).map_err(failure)?;
                if FileIdentity::read(&directory_file(&check)?).map_err(failure)? != identity {
                    return Err(OutputError::TargetChanged);
                }
                drop(check);
                parent.remove_dir(&name).map_err(failure)
            };
            if remove().is_ok() {
                continue;
            }
            row.state = "failed";
        }
        items.push(row);
    }
    Ok(())
}

/// Enumerate the host's application cache and interrupted private index tasks.
/// Recheck all leases before applying a previously confirmed list.
pub fn inspect_cache(cache: &Path, approved: &[String]) -> Result<Vec<CacheItem>, OutputError> {
    let mut items = Vec::new();
    let mut budget = 32768;
    if cache.exists() {
        let root = Grant::for_creation(cache)?;
        for (leaf, kind) in [("opened-files", "open"), ("exported-files", "export")] {
            if let Ok(dir) = root.dir.open_dir_nofollow(leaf) {
                scan(&dir, kind, &mut items, approved, &mut budget)?;
            }
        }
    }
    let tmp = Dir::open_ambient_dir(std::env::temp_dir(), cap_std::ambient_authority())
        .map_err(failure)?;
    scan(&tmp, "index", &mut items, approved, &mut budget)?;
    Ok(items)
}
