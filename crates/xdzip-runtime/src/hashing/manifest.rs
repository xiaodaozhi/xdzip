use super::{Cancellation, Hash, MAX_TASK_BYTES, Path, Read, Request, Result};
use serde_json::json;
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Write,
};
use unicode_normalization::UnicodeNormalization;
use xdzip_domain::path::PortablePath;
use xdzip_io::{FileVersion, Grant, OutputError};

pub(super) const LIMIT: usize = 8 << 20;
pub(super) fn read_bytes(input: &mut impl Read, cancel: &Cancellation) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut buf = [0u8; 65536];
    loop {
        check(cancel)?;
        let n = input.read(&mut buf).map_err(|_| "source_io")?;
        if n == 0 {
            return Ok(bytes);
        }
        if bytes.len() + n > LIMIT {
            return Err("resource_limit");
        }
        bytes.extend_from_slice(&buf[..n]);
    }
}

pub(super) fn check(cancel: &Cancellation) -> Result<()> {
    cancel.check().map_err(|_| "cancelled")
}
pub(super) fn path(name: &str) -> Result<PortablePath> {
    PortablePath::parse(name).ok_or("unsafe_name")
}
#[derive(Default)]
struct Row {
    expected: Option<String>,
    actual: Option<String>,
}
pub(super) struct Report {
    pub(super) algorithm: String,
    verify: bool,
    rows: BTreeMap<String, Row>,
    names: BTreeSet<String>,
    name_bytes: usize,
    remaining: u64,
    destination: Option<(std::sync::Arc<Grant>, PortablePath)>,
}
impl Report {
    pub(super) fn new(req: &Request, cancel: &Cancellation) -> Result<Self> {
        let verify = !req.check.is_empty();
        let file = if verify { &req.check } else { &req.output };
        let mut algorithm = req.algorithm.to_ascii_lowercase().replace('-', "");
        if algorithm.is_empty() {
            algorithm = match Path::new(file)
                .extension()
                .and_then(|t| t.to_str())
                .unwrap_or("")
                .to_ascii_lowercase()
                .as_str()
            {
                "sfv" | "crc32" => "crc32",
                "md5" => "md5",
                "sha1" => "sha1",
                "sha512" => "sha512",
                "blake3" | "b3" => "blake3",
                _ => "sha256",
            }
            .into();
        }
        let width = Hash::new(&algorithm)?.finish().len();
        // Pin the destination before reading the sources, but defer staging until
        // the final snapshot check so a directory input never includes our workspace.
        let destination = if req.output.is_empty() {
            None
        } else {
            let output = Path::new(&req.output);
            let leaf = path(
                output
                    .file_name()
                    .and_then(|s| s.to_str())
                    .ok_or("unsafe_name")?,
            )?;
            let grant = Grant::for_selected_creation(output.parent().ok_or("unsafe_target")?)
                .map_err(OutputError::code)?;
            if grant.existing(&leaf).map_err(OutputError::code)?.is_some() {
                return Err("output_conflict");
            }
            Some((grant, leaf))
        };
        let mut report = Self {
            destination,
            algorithm,
            verify,
            rows: BTreeMap::new(),
            names: BTreeSet::new(),
            name_bytes: 0,
            remaining: MAX_TASK_BYTES,
        };
        if verify {
            let mut input =
                xdzip_io::open_regular_nofollow(Path::new(file)).map_err(|_| "source_io")?;
            let version = FileVersion::read(&input).map_err(|_| "source_io")?;
            if version.length > LIMIT as u64 {
                return Err("resource_limit");
            }
            let bytes = read_bytes(&mut input, cancel)?;
            if bytes.len() as u64 != version.length
                || FileVersion::read(&input).map_err(|_| "source_io")? != version
            {
                return Err("input_changed");
            }
            let text = std::str::from_utf8(&bytes).map_err(|_| "invalid_manifest")?;
            report.parse(text, width, cancel)?;
        }
        Ok(report)
    }
    pub(super) fn from_bytes(algorithm: &str, bytes: &[u8], cancel: &Cancellation) -> Result<Self> {
        if bytes.len() > LIMIT {
            return Err("resource_limit");
        }
        let mut report = Self::new(
            &Request {
                algorithm: algorithm.into(),
                ..Default::default()
            },
            cancel,
        )?;
        report.verify = true;
        report.parse(
            std::str::from_utf8(bytes).map_err(|_| "invalid_manifest")?,
            Hash::new(algorithm)?.finish().len(),
            cancel,
        )?;
        Ok(report)
    }
    pub(super) fn restrict_to(&mut self, name: &str) -> Result<()> {
        self.rows.retain(|key, _| key == name);
        if self.rows.is_empty() {
            return Err("no_matching_files");
        }
        Ok(())
    }
    pub(super) fn relative_to(&mut self, prefix: &str) -> Result<()> {
        let old = std::mem::take(&mut self.rows);
        self.names.clear();
        self.name_bytes = 0;
        for (name, row) in old {
            let full = format!("{prefix}{name}");
            self.add_name(&full)?;
            self.rows.insert(full, row);
        }
        Ok(())
    }
    fn parse(&mut self, text: &str, width: usize, cancel: &Cancellation) -> Result<()> {
        for line in text.strip_prefix('\u{feff}').unwrap_or(text).lines() {
            check(cancel)?;
            if line.trim().is_empty() || line.starts_with([';', '#']) {
                continue;
            }
            let (name, hex) = if self.algorithm == "crc32" {
                let (name, hex) = line
                    .trim_end_matches([' ', '\t'])
                    .rsplit_once([' ', '\t'])
                    .ok_or("invalid_manifest")?;
                (name.trim_end_matches([' ', '\t']), hex)
            } else {
                let (hex, tail) = line.split_at_checked(width).ok_or("invalid_manifest")?;
                let name = tail
                    .strip_prefix("  ")
                    .or_else(|| tail.strip_prefix(" *"))
                    .ok_or("invalid_manifest")?;
                (name, hex)
            };
            if hex.len() != width || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err("invalid_manifest");
            }
            self.add_name(name)?;
            self.rows.insert(
                name.into(),
                Row {
                    expected: Some(hex.to_ascii_lowercase()),
                    actual: None,
                },
            );
        }
        if self.rows.is_empty() {
            return Err("invalid_manifest");
        }
        Ok(())
    }
    fn add_name(&mut self, name: &str) -> Result<()> {
        path(name)?;
        if self.algorithm == "crc32" && name.starts_with([';', '#']) {
            return Err("unsafe_name");
        }
        self.name_bytes += name.len();
        if self.names.len() >= 20_000 || self.name_bytes > 3 << 20 {
            return Err("resource_limit");
        }
        if !self
            .names
            .insert(name.nfc().collect::<String>().to_lowercase())
        {
            return Err("input_collision");
        }
        Ok(())
    }
    pub(super) fn names(&self) -> Vec<String> {
        self.rows.keys().cloned().collect()
    }
    pub(super) fn wanted(&self, name: &str) -> bool {
        !self.verify || self.rows.contains_key(name)
    }
    pub(super) fn admit(&mut self, name: &str) -> Result<()> {
        if !self.verify {
            self.add_name(name)?;
        } else if self.rows.get(name).is_none_or(|row| row.actual.is_some()) {
            return Err("input_collision");
        }
        Ok(())
    }
    pub(super) fn record(&mut self, name: &str, value: String) {
        self.rows.entry(name.into()).or_default().actual = Some(value);
    }
    pub(super) fn read(
        &mut self,
        name: &str,
        reader: &mut impl Read,
        cancel: &Cancellation,
    ) -> Result<()> {
        self.admit(name)?;
        let value = Hash::new(&self.algorithm)?.read(reader, &mut self.remaining, cancel)?;
        self.record(name, value);
        Ok(())
    }
    pub(super) fn finish(self, cancel: &Cancellation) -> Result<Vec<u8>> {
        if self.rows.is_empty() {
            return Err("no_matching_files");
        }
        let mut entries = Vec::with_capacity(self.rows.len());
        let mut failed = 0;
        let mut manifest = String::new();
        for (name, row) in self.rows {
            check(cancel)?;
            let state = match (&row.actual, &row.expected) {
                (None, _) => "missing",
                (Some(actual), Some(expected)) => {
                    if actual == expected {
                        "ok"
                    } else {
                        "mismatch"
                    }
                }
                (Some(actual), None) => {
                    if self.algorithm == "crc32" {
                        manifest.push_str(&format!("{name} {}\n", actual.to_ascii_uppercase()));
                    } else {
                        manifest.push_str(&format!("{actual}  {name}\n"));
                    }
                    "computed"
                }
            };
            if matches!(state, "missing" | "mismatch") {
                failed += 1;
            }
            entries.push(
                json!({"path":name,"digest":row.actual,"expected":row.expected,"status":state}),
            );
        }
        let report = serde_json::to_vec(
            &json!({"algorithm":self.algorithm,"verified":self.verify,"failed":failed,
            "entries":entries,"manifest":manifest}),
        )
        .map_err(|_| "internal_error")?;
        if manifest.len() > LIMIT || report.len() > 24 << 20 {
            return Err("resource_limit");
        }
        check(cancel)?;
        if let Some((grant, leaf)) = self.destination {
            publish(grant, leaf, manifest.as_bytes(), cancel)?;
        }
        Ok(report)
    }
}
pub(crate) fn publish(
    grant: std::sync::Arc<Grant>,
    leaf: PortablePath,
    bytes: &[u8],
    cancel: &Cancellation,
) -> Result<()> {
    let mut work = grant.workspace(1).map_err(OutputError::code)?;
    let mut stage = work.stage().map_err(OutputError::code)?;
    for chunk in bytes.chunks(65536) {
        check(cancel)?;
        stage.write_all(chunk).map_err(|_| "output_io")?;
    }
    stage.finish().map_err(OutputError::code)?;
    check(cancel)?;
    // Commit exclusively. Cancellation after publication cannot revoke the new file.
    work.commit(stage, &leaf, None).map_err(OutputError::code)?;
    Ok(())
}
