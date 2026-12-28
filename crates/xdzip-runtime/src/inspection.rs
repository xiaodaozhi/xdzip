//! File signatures are evidence for review, not validity or trust decisions.
use crate::Archive;
use serde_json::{Value, json};
use std::cell::Cell;
use xdzip_codec_api::{Cancellation, Entry, Format, ScanError, signature::identify};

fn confusing_char(c: char) -> bool {
    c.is_control()
        || matches!(c,
        '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{200b}'..='\u{200f}'
        | '\u{ff0e}' | '\u{2024}' | '\u{feff}')
}
fn confusable(s: &str) -> bool {
    s.chars().any(confusing_char)
}
fn safe_label(s: &str) -> String {
    s.replace(confusing_char, "\u{fffd}")
}
fn suggestion(format: Format, name: &str) -> Option<String> {
    use Format::*;
    let suffix = match format {
        Zip => ".zip",
        SevenZip => ".7z",
        Rar => ".rar",
        Tar => ".tar",
        TarGzip => ".tar.gz",
        TarXz => ".tar.xz",
        TarZstd => ".tar.zst",
        TarBzip2 => ".tar.bz2",
        TarLz4 => ".tar.lz4",
        Gzip => ".gz",
        Xz => ".xz",
        Bzip2 => ".bz2",
        Zstd => ".zst",
        _ => return None,
    };
    let lower = name.to_ascii_lowercase();
    let ext = lower.rsplit_once('.').map_or("", |(_, e)| e);
    if confusable(name)
        || name.ends_with([' ', '.'])
        || format
            .descriptor()
            .extensions
            .iter()
            .any(|s| lower.ends_with(s))
        || matches!(ext, "exe" | "sfx" | "dll" | "binpart" | "com" | "scr")
        || (ext.len() >= 3
            && (ext.bytes().all(|b| b.is_ascii_digit())
                || (ext.starts_with(['z', 'r']) && ext[1..].bytes().all(|b| b.is_ascii_digit()))))
        || lower.split('.').any(|p| {
            p.strip_prefix("part")
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        })
        || (format == Zip && xdzip_codec_api::signature::ZIP_EXTENSIONS.contains(&ext))
        || (format == Rar && ext == "cbr")
        || (format == SevenZip && ext == "cb7")
        || (format == Gzip && matches!(ext, "svgz" | "gzip" | "tgz"))
        || (format == Tar && ext == "ova")
    {
        return None;
    }
    let stem = xdzip_codec_api::registry::formats()
        .iter()
        .flat_map(|d| d.extensions.iter())
        .filter(|s| s.starts_with(".tar.") && lower.ends_with(**s))
        .max_by_key(|s| s.len())
        .map(|s| &name[..name.len() - s.len()])
        .or_else(|| {
            name.rsplit_once('.')
                .filter(|(s, _)| !s.is_empty())
                .map(|(s, _)| s)
        })
        .unwrap_or(name);
    let new = if suffix.starts_with(".tar.") && stem.to_ascii_lowercase().ends_with(".tar") {
        format!("{stem}{}", &suffix[4..])
    } else {
        format!("{stem}{suffix}")
    };
    (!stem.is_empty() && new.len() <= 255 && new != name).then_some(new)
}

fn describe(row: &Entry, prefix: Option<&[u8]>, depth: usize, room: bool) -> Option<Value> {
    let name = &row.display_name;
    let path = std::str::from_utf8(row.name_bytes()).unwrap_or(name);
    let leaf = path.trim_end_matches('/').rsplit('/').next().unwrap_or("");
    let lower = leaf.to_ascii_lowercase();
    let (stem, ext) = lower
        .rsplit_once('.')
        .filter(|(s, _)| !s.is_empty())
        .unwrap_or((&lower, ""));
    let mut facts = Vec::new();
    let mut hints = Vec::new();
    if row.link {
        facts.push("link")
    }
    if row.warning || xdzip_domain::path::PortablePath::parse(path.trim_end_matches('/')).is_none()
    {
        facts.push("path")
    }
    if confusable(path) || leaf.ends_with([' ', '.']) {
        hints.push("confusable")
    }
    if path.matches('/').count() >= 16 {
        hints.push("deep")
    }
    if row.size_known
        && row.packed_size_known()
        && row.size >= 1 << 20
        && row.size >= row.packed_size.saturating_mul(1000)
    {
        hints.push("ratio")
    }
    let signature = prefix.and_then(identify);
    if depth >= 3
        && !row.directory
        && (matches!(
            ext,
            "zip" | "7z" | "rar" | "tar" | "tgz" | "gz" | "xz" | "bz2" | "zst"
        ) || signature.as_ref().is_some_and(|s| {
            matches!(
                s.label,
                "ZIP" | "7z" | "RAR" | "TAR" | "GZIP" | "XZ" | "BZIP2" | "Zstandard"
            )
        }))
    {
        hints.push("nested");
    }
    if !row.directory {
        if matches!(
            ext,
            "exe"
                | "cmd"
                | "bat"
                | "ps1"
                | "js"
                | "vbs"
                | "scr"
                | "lnk"
                | "com"
                | "msi"
                | "hta"
                | "pif"
                | "cpl"
        ) {
            hints.push("active")
        }
        if let Some((_, first)) = stem.rsplit_once('.')
            && matches!(
                first,
                "pdf"
                    | "txt"
                    | "jpg"
                    | "jpeg"
                    | "png"
                    | "gif"
                    | "doc"
                    | "docx"
                    | "xlsx"
                    | "zip"
                    | "mp3"
                    | "mp4"
                    | "csv"
                    | "rtf"
            )
            && !ext.is_empty()
        {
            hints.push("double")
        }
        if let Some(s) = &signature
            && !ext.is_empty()
            && !s.extensions.contains(&ext)
        {
            hints.push("mismatch")
        }
    }
    if (row.directory || !room) && facts.is_empty() && hints.is_empty() {
        return None;
    }
    let text = signature.is_none()
        && prefix.is_some_and(|b| {
            !b.is_empty()
                && std::str::from_utf8(b).is_ok_and(|s| {
                    s.chars()
                        .all(|c| !c.is_control() || matches!(c, '\r' | '\t' | '\n'))
                })
        });
    // Escape direction overrides even if a backend supplied the raw display name.
    let shown = safe_label(name);
    let mut value = json!({
        "name":shown,
        "extension":if stem.ends_with(".tar"){format!("tar.{}",safe_label(ext))}else{safe_label(ext)},
        "kind":signature.map(|s|s.label),
        "text":text,
        "scanned":prefix.is_some(),
        "directory":row.directory,
        "facts":facts,
        "hints":hints
    });
    crate::analysis::locate(&mut value, row);
    Some(value)
}
impl Archive {
    pub(crate) fn suggested_name(&self) -> Option<String> {
        if self.source.nested() || self.source.is_split() {
            return None;
        }
        let name = self.source.display_path().file_name()?.to_str()?;
        let leaf = suggestion(self.format, name)?;
        if self.format == Format::Zip {
            use std::io::Read;
            let mut b = [0; 4];
            let mut file = xdzip_io::open_regular_nofollow(self.source.display_path()).ok()?;
            file.read_exact(&mut b).ok()?;
            if !matches!(&b, b"PK\x03\x04" | b"PK\x05\x06") {
                return None;
            }
        }
        Some(leaf)
    }
    pub(crate) fn correct_name(&self, control: &Cancellation) -> Result<Vec<u8>, &'static str> {
        let leaf = self.suggested_name().ok_or("unsafe_name")?;
        let ids = self
            .source
            .identities()
            .map_err(crate::service::scan_error)?;
        let [id] = ids.as_slice() else {
            return Err("unsafe_target");
        };
        let target =
            xdzip_io::ArchiveUpdate::open(self.source.display_path(), *id).map_err(|e| e.code())?;
        self.source.validate().map_err(crate::service::scan_error)?;
        control.check().map_err(crate::service::scan_error)?;
        target.rename_new(&leaf).map_err(|e| e.code())?;
        Ok(json!({"renamed":leaf}).to_string().into_bytes())
    }
    pub(crate) fn inspect_types(
        &self,
        entry: u64,
        depth: usize,
        control: &Cancellation,
    ) -> Result<Vec<u8>, ScanError> {
        self.source.validate()?;
        let budget = Cell::new(16 << 20);
        let (mut files, mut scanned, mut attempts, mut flagged) = (0, 0, 0, 0);
        let mut alerts = Vec::new();
        let mut ordinary = Vec::new();
        let mut visit = |row: &Entry| -> Result<(), ScanError> {
            control.check()?;
            let mut prefix = None;
            if !row.directory {
                files += 1;
                if attempts < 64 && budget.get() > 0 && !row.encrypted && !row.link && !row.warning
                {
                    attempts += 1;
                    prefix = self.inspection_prefix(row, control, &budget);
                    if prefix.is_some() {
                        scanned += 1
                    }
                }
            }
            let Some(value) = describe(
                row,
                prefix.as_ref().map(|b| b.as_slice()),
                depth,
                ordinary.len() + alerts.len() < 128,
            ) else {
                return Ok(());
            };
            if ["facts", "hints"]
                .iter()
                .any(|k| value[k].as_array().is_some_and(|a| !a.is_empty()))
            {
                flagged += 1;
                if alerts.len() < 128 {
                    alerts.push(value)
                }
            } else if !row.directory && ordinary.len() < 128 {
                ordinary.push(value)
            }
            Ok(())
        };
        if entry != 0 {
            visit(&self.entry(entry)?)?
        } else if let Some(disk) = &self.disk {
            disk.each(control, &mut visit)?
        } else {
            for row in self.rows.iter() {
                visit(row)?
            }
        }
        self.source.validate()?;
        control.check()?;
        alerts.extend(ordinary);
        alerts.truncate(128);
        let result=json!({"inspection":true,"files":files,"scanned":scanned,"flagged":flagged,"entries":alerts}).to_string();
        if result.len() > 8 << 20 {
            return Err(ScanError::Limit);
        }
        Ok(result.into_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn extension_hints() {
        for name in [
            "data.apk",
            "data.ZIP",
            "data.docx",
            "data.jar",
            "data.001",
            "data.z01",
            "data.part2.xyz",
            "data.exe",
        ] {
            assert_eq!(suggestion(Format::Zip, name), None)
        }
        assert_eq!(
            suggestion(Format::Zip, "data.tar.gz").as_deref(),
            Some("data.zip")
        );
        assert_eq!(suggestion(Format::TarGzip, "data.tgz"), None);
        assert_eq!(
            suggestion(Format::TarGzip, "data").as_deref(),
            Some("data.tar.gz")
        );
        assert_eq!(
            suggestion(Format::SevenZip, "data.zip").as_deref(),
            Some("data.7z")
        );
    }
    #[test]
    fn signatures_and_signals() {
        let control = Cancellation::default();
        let a = Archive::open(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../tests/fixtures/zip/normal.zip"),
            &control,
        )
        .unwrap();
        let result: Value =
            serde_json::from_slice(&a.inspect_types(0, 0, &control).unwrap()).unwrap();
        assert_eq!(result["scanned"], 4);
        let mut row = a.rows.iter().find(|r| !r.directory).unwrap().clone();
        row.decoded_name = None;
        for (name, sig, kind) in [
            ("a.jpeg", b"\xff\xd8\xff".as_slice(), "JPEG"),
            ("a.tar.gz", b"\x1f\x8b\x08", "GZIP"),
            ("a", b"PK\x03\x04", "ZIP"),
            ("a.txt", b"plain", ""),
        ] {
            row.raw_name = name.as_bytes().to_vec();
            row.display_name = name.into();
            let info = describe(&row, Some(sig), 0, true).unwrap();
            assert_eq!(info["kind"].as_str().unwrap_or(""), kind);
            assert_eq!(info["hints"], json!([]));
        }
        row.raw_name = "../a\u{202e}.jpg.exe".as_bytes().to_vec();
        row.display_name = String::from_utf8(row.raw_name.clone()).unwrap();
        row.link = true;
        let v = describe(&row, Some(b"%PDF-"), 0, true).unwrap();
        assert_eq!(
            v["hints"],
            json!(["confusable", "active", "double", "mismatch"])
        );
        assert_eq!(v["facts"], json!(["link", "path"]));
        row.link = false;
        row.raw_name = format!("{}test.zip", "a/".repeat(16)).into_bytes();
        row.size = 10 << 20;
        row.packed_size = 100;
        let deep = describe(&row, None, 3, true).unwrap();
        assert_eq!(deep["hints"], json!(["deep", "ratio", "nested"]));
        assert_eq!(deep["scanned"], false);
        control.cancel();
        assert!(a.inspect_types(0, 0, &control).is_err());
    }
}
