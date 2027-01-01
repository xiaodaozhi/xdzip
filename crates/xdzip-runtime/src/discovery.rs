//! Read-only discovery on the existing cancellable archive worker.
use crate::{Archive, catalog::name_order, search::Search, service::scan_error};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    cell::Cell,
    collections::HashSet,
    fs,
    io::Write,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};
use xdzip_codec_api::{Cancellation, Entry};
use xdzip_io::{Grant, OutputError, StreamDirectory};

mod inventory;
type Result<T> = std::result::Result<T, &'static str>;
const MAX_TEXT: usize = 8 << 20;
const MAX_INNER: usize = 64 << 20;
const MAX_SOURCES: usize = 256;

/// Immutable request. The destination is separate from the read-only query.
pub struct Request {
    /// Owner session.
    pub session: u64,
    /// Bounded JSON search terms, scopes and inventory projection.
    pub options: String,
    /// Frozen physical or query selectors, only for the selection scope.
    pub selectors: Vec<String>,
    /// Empty for an interactive search, otherwise an exclusive new file.
    pub output: String,
}

fn check(control: &Cancellation) -> Result<()> {
    control.check().map_err(scan_error)
}
fn stamp(path: &Path) -> Result<String> {
    let m = fs::metadata(path).map_err(|_| "source_io")?;
    let ms = m
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .ok_or("source_io")?
        .as_millis();
    Ok(format!("{}:{ms}", m.len()))
}
fn text(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}

const PER_FILE: usize = 32;
const MAX_HITS: usize = 10_000;

fn matcher(needle: &str, opt: &Value) -> Result<regex::Regex> {
    let mut pattern = if opt["regex"] == true {
        needle.to_owned()
    } else {
        regex::escape(needle)
    };
    if opt["wholeWord"] == true {
        pattern = format!(r"\b(?:{pattern})\b");
    }
    regex::RegexBuilder::new(&pattern)
        .case_insensitive(opt["caseSensitive"] == false)
        .nest_limit(64)
        .size_limit(1 << 20)
        .dfa_size_limit(2 << 20)
        .build()
        .map_err(|_| "invalid_regex")
}

fn occurrences(
    bytes: &[u8],
    pattern: &regex::Regex,
    limit: usize,
    control: &Cancellation,
) -> Result<(Vec<Value>, bool)> {
    let (s, encoding) = if bytes.starts_with(&[255, 254]) || bytes.starts_with(&[254, 255]) {
        let decoded =
            crate::preview::text_with_limit(bytes, MAX_TEXT * 3).map_err(|_| "skipped")?;
        (
            String::from_utf8(decoded).map_err(|_| "skipped")?,
            if bytes[0] == 255 { 2 } else { 3 },
        )
    } else if let Ok(s) = std::str::from_utf8(bytes) {
        (
            s.strip_prefix('\u{feff}').unwrap_or(s).to_owned(),
            if s.starts_with('\u{feff}') { 1 } else { 0 },
        )
    } else {
        (crate::editor::decode(bytes, "GB18030").ok_or("skipped")?, 6)
    };
    if s.chars()
        .any(|c| c.is_control() && !matches!(c, '\n' | '\t' | '\r' | '\x0c'))
    {
        return Err("skipped");
    }
    // Decode the verified, bounded payload as one unit so a match may span decoder blocks.
    let s = s.replace("\r\n", "\n").replace('\r', "\n");

    let mut hits = Vec::new();
    let mut previous = 0;
    let mut line = 1;
    let mut column = 0;
    // Bound repeated searches even for empty or very long regex matches.
    for (index, found) in pattern.find_iter(&s).enumerate() {
        check(control)?;
        if index >= 4096 {
            return Err("resource_limit");
        }
        if found.is_empty() {
            continue;
        }
        if hits.len() == limit {
            return Ok((hits, true));
        }
        let i = found.start();
        let gap = &s[previous..i];
        if let Some((_, tail)) = gap.rsplit_once('\n') {
            line += gap.bytes().filter(|c| *c == b'\n').count();
            column = tail.encode_utf16().count();
        } else {
            column += gap.encode_utf16().count();
        }
        previous = i;
        let prefix: String = s[..i]
            .chars()
            .rev()
            .take(48)
            .take_while(|c| *c != '\n')
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        let matched: String = found
            .as_str()
            .chars()
            .take(120)
            .map(|c| if c == '\n' { ' ' } else { c })
            .collect();
        let suffix: String = s[found.end()..]
            .chars()
            .take(72)
            .take_while(|c| *c != '\n')
            .collect();
        hits.push(
            json!({"line":line,"column":column,"length":found.as_str().encode_utf16().count(),
            "highlight":prefix.encode_utf16().count(),"shown":matched.encode_utf16().count(),
            "excerpt":format!("{prefix}{matched}{suffix}"),"encoding":encoding}),
        );
    }
    Ok((hits, false))
}

struct Scan<'a> {
    control: &'a Cancellation,
    term: Search,
    pattern: Option<regex::Regex>,
    hits: usize,
    progress: Option<&'a mut dyn FnMut(Vec<u8>) -> bool>,
    published: usize,
    last: Option<std::time::Instant>,
    suffixes: Vec<String>,
    depth: usize,
    digest: bool,
    read: Cell<u64>,
    remaining: u64,
    scanned: usize,
    sources: usize,
    visited: usize,
    matched: Vec<Value>,
    issues: Vec<Value>,
    omitted: usize,
    bytes: usize,
    exporting: bool,
    truncated: bool,
}

impl Scan<'_> {
    fn candidate(&self, name: &str) -> bool {
        let lower = name.to_ascii_lowercase();
        self.suffixes.iter().any(|s| lower.ends_with(s))
    }
    fn warn(&mut self, location: &Value, path: &str, reason: &str) -> Result<()> {
        check(self.control)?;
        if self.issues.len() < 128 {
            let kind = match reason {
                "cancelled" => return Err("cancelled"),
                "password_required" | "wrong_password" | "password_or_integrity" => "password",
                "skipped" | "preview_unsupported" | "unsupported_feature" => "skipped",
                "resource_limit" | "preview_limit" | "preview_read_limit"
                | "preview_work_limit" | "preview_continue" => "limit",
                _ => "failed",
            };
            let source = text(&location["source"]);
            let mut label = Path::new(source)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(source)
                .to_owned();
            for layer in location["layers"].as_array().into_iter().flatten() {
                label.push_str(" / ");
                label.push_str(text(&layer["name"]));
            }
            if !path.is_empty() {
                label.push_str(" / ");
                label.push_str(path);
            }
            self.issues.push(json!({"name":label.chars().take(1024).collect::<String>(),"kind":kind,"reason":reason}));
        }
        self.omitted += 1;
        Ok(())
    }
    fn child(&mut self, bytes: &[u8], entry: &Entry, location: &Value, depth: usize) -> Result<()> {
        self.sources += 1;
        let space = StreamDirectory::new().map_err(OutputError::code)?;
        let suffix = entry
            .display_name
            .rsplit('.')
            .next()
            .filter(|s| s.len() <= 16 && s.bytes().all(|b| b.is_ascii_alphanumeric()))
            .unwrap_or("bin");
        let leaf = format!("nested.{suffix}");
        let mut file = space.named_file(&leaf).map_err(OutputError::code)?;
        for chunk in bytes.chunks(65536) {
            check(self.control)?;
            file.write_all(chunk).map_err(|_| "output_io")?;
        }
        file.finish().map_err(OutputError::code)?;
        let archive = Archive::open(
            &space.path().map_err(OutputError::code)?.join(leaf),
            self.control,
        )
        .map_err(scan_error)?;
        let mut nested = location.clone();
        nested["layers"].as_array_mut().ok_or("invalid_options")?.push(json!({"name":entry.display_name,"entry":entry.id.get().to_string(),"bytes":entry.size.to_string()}));
        self.walk(&archive, &nested, "", depth + 1, None)
    }
    fn visit(
        &mut self,
        archive: &Archive,
        entry: &Entry,
        location: &Value,
        depth: usize,
    ) -> Result<()> {
        let name = &entry.display_name;
        let candidate = !entry.directory && self.candidate(name);
        let recurse = candidate
            && depth < self.depth
            && location["layers"].as_array().is_some_and(|v| v.len() < 8)
            && self.sources < MAX_SOURCES;
        if candidate && !recurse && self.depth > 0 {
            self.warn(location, name, "resource_limit")?;
        }
        if candidate && self.depth == 0 && self.pattern.is_some() && self.term.matches(entry.into())
        {
            return self.warn(location, name, "skipped");
        }
        let wanted = self.term.matches(entry.into())
            && (self.pattern.is_none() || !entry.directory && !candidate);
        let need = wanted && !entry.directory && (self.pattern.is_some() || self.digest);
        let mut hits = Vec::new();
        let mut more = false;
        let mut digest = Value::Null;
        if recurse || need {
            let limit = if recurse || self.pattern.is_none() {
                MAX_INNER
            } else {
                MAX_TEXT
            };
            let bytes = if !entry.size_known
                || entry.size > self.remaining
                || entry.size > limit as u64
                || self.read.get() == 0
            {
                Err("resource_limit")
            } else {
                self.remaining -= entry.size;
                archive.discovery_bytes(entry, self.control, limit, &self.read)
            };
            match bytes {
                Err(reason) => {
                    self.warn(location, name, reason)?;
                    if self.pattern.is_some() {
                        return Ok(());
                    }
                }
                Ok(bytes) => {
                    if recurse && let Err(reason) = self.child(&bytes, entry, location, depth) {
                        self.warn(location, name, reason)?;
                    }
                    if need && let Some(pattern) = &self.pattern {
                        // Inventory has one line per file and its own export budget.
                        let limit = if self.exporting {
                            1
                        } else {
                            PER_FILE.min(MAX_HITS - self.hits)
                        };
                        match occurrences(&bytes, pattern, limit, self.control) {
                            Ok((v, extra)) => {
                                if !self.exporting && extra && limit < PER_FILE {
                                    self.truncated = true;
                                }
                                if v.is_empty() {
                                    return Ok(());
                                }
                                hits = v;
                                more = extra;
                            }
                            Err(reason) => return self.warn(location, name, reason),
                        }
                    }
                    if need && self.digest {
                        digest = Value::String(format!("{:x}", Sha256::digest(&bytes)));
                    }
                }
            }
        }
        if !wanted {
            return Ok(());
        }
        let mut row = json!({
            "place": location, "id": entry.id.get().to_string(), "path": name,
            "directory": entry.directory, "size": entry.size_known.then(||entry.size.to_string()),
            "digest": digest, "hit": hits.first()
        });
        let count = hits.len();
        if !self.exporting && !hits.is_empty() {
            row["hits"] = Value::Array(hits);
            row["more"] = Value::Bool(more);
        }
        self.bytes += row.to_string().len() + 1;
        if self.bytes > if self.exporting { 48 << 20 } else { 12 << 20 }
            || self.matched.len() >= if self.exporting { 100000 } else { 10000 }
        {
            self.truncated = true;
            return self.warn(location, name, "resource_limit");
        }
        self.hits += count;
        self.matched.push(row);
        Ok(())
    }
    fn publish(&mut self) {
        let Some(send) = self.progress.as_mut() else {
            return;
        };
        if self.last.is_some_and(|t| t.elapsed().as_millis() < 100) {
            return;
        }
        if self.last.is_none() && self.matched.is_empty() && self.scanned < 128 {
            return;
        }
        self.last = Some(std::time::Instant::now());
        let end = self.matched.len().min(self.published + 128);
        let batch = json!({"partial":true,"offset":self.published,"rows":&self.matched[self.published..end],
            "scanned":self.scanned,"sources":self.sources,"count":self.matched.len(),"omitted":self.omitted});
        if send(batch.to_string().into_bytes()) {
            self.published = end;
        }
    }
    fn rollback(&mut self, start: usize) {
        self.published = self.published.min(start);
        for row in self.matched.drain(start..) {
            self.hits -= row["hits"]
                .as_array()
                .map_or_else(|| usize::from(!row["hit"].is_null()), Vec::len);
            self.bytes -= row.to_string().len() + 1;
        }
    }
    fn walk(
        &mut self,
        archive: &Archive,
        location: &Value,
        prefix: &str,
        depth: usize,
        selected: Option<&HashSet<u64>>,
    ) -> Result<()> {
        archive.source.validate().map_err(scan_error)?;
        let start = self.matched.len();
        for offset in (0..archive.len()).step_by(128) {
            check(self.control)?;
            let page;
            let rows = if let Some(disk) = &archive.disk {
                page = disk
                    .physical_page(offset, 128, self.control)
                    .map_err(scan_error)?;
                page.as_slice()
            } else {
                &archive.rows[offset..(offset + 128).min(archive.rows.len())]
            };
            for entry in rows {
                check(self.control)?;
                if self.truncated {
                    return Ok(());
                }
                self.visited += 1;
                if self.visited > 1_000_000 {
                    self.truncated = true;
                    return self.warn(location, "", "resource_limit");
                }
                if !entry.display_name.starts_with(prefix)
                    || entry.display_name == prefix
                    || selected.is_some_and(|ids| !ids.contains(&entry.id.get()))
                {
                    continue;
                }
                self.scanned += 1;
                self.visit(archive, entry, location, depth)?;
                self.publish();
            }
        }
        if archive.source.validate().is_err() {
            self.rollback(start);
            return Err("source_changed");
        }
        Ok(())
    }
}

impl Request {
    pub(crate) fn bytes(&self) -> usize {
        self.options.capacity()
            + self.output.capacity()
            + self
                .selectors
                .iter()
                .map(|s| 24 + s.capacity())
                .sum::<usize>()
    }
    pub(crate) fn bounded(&self) -> bool {
        self.session != 0
            && self.options.len() <= 1 << 20
            && self.selectors.len() <= 100000
            && self.selectors.iter().all(|s| s.len() <= 96)
            && (self.output.is_empty()
                || self.output.len() <= 4096 && Path::new(&self.output).is_absolute())
    }
    #[cfg(test)]
    fn run(self, active: &Archive, control: &Cancellation) -> Result<Vec<u8>> {
        self.run_with_progress(active, control, &mut |_| false)
    }
    pub(crate) fn run_with_progress(
        self,
        active: &Archive,
        control: &Cancellation,
        send: &mut dyn FnMut(Vec<u8>) -> bool,
    ) -> Result<Vec<u8>> {
        check(control)?;
        if !self.bounded() {
            return Err("invalid_options");
        }
        let opt: Value = serde_json::from_str(&self.options).map_err(|_| "invalid_options")?;
        let needle = text(&opt["needle"]);
        let scope = text(&opt["scope"]);
        let place = &opt["place"];
        let exporting = !self.output.is_empty();
        if !matches!(scope, "current" | "folder" | "tabs" | "selection")
            || needle.len() > 1024
            || needle.contains(['\0', '\n', '\r'])
            || !place["layers"].is_array()
        {
            return Err("invalid_options");
        }
        let suffixes = opt["suffixes"]
            .as_array()
            .ok_or("invalid_options")?
            .iter()
            .take(256)
            .map(|s| text(s).to_owned())
            .collect();
        let mut scan = Scan {
            control,
            pattern: if needle.is_empty() {
                None
            } else {
                Some(matcher(needle, &opt)?)
            },
            hits: 0,
            progress: if !exporting && opt["stream"] == true {
                Some(send)
            } else {
                None
            },
            published: 0,
            last: None,
            term: Search::parse(text(&opt["filter"])).map_err(|_| "invalid_search")?,
            suffixes,
            depth: opt["depth"].as_u64().unwrap_or(0).min(8) as usize,
            digest: exporting && opt["digest"] == true,
            read: Cell::new(512 << 20),
            remaining: 256 << 20,
            scanned: 0,
            sources: 0,
            visited: 0,
            matched: vec![],
            issues: vec![],
            omitted: 0,
            bytes: 0,
            exporting,
            truncated: false,
        };
        let mut paths = vec![];
        let mut seen = HashSet::new();
        if scope == "folder" {
            let dir = Path::new(text(&opt["folder"]));
            if !dir.is_absolute() {
                return Err("invalid_options");
            }
            for (i, e) in fs::read_dir(dir).map_err(|_| "source_io")?.enumerate() {
                check(control)?;
                if i >= 50000 || paths.len() >= MAX_SOURCES {
                    scan.warn(&json!({"source":dir}), "", "resource_limit")?;
                    break;
                }
                let Ok(e) = e else {
                    scan.warn(&json!({"source":dir}), "", "source_io")?;
                    continue;
                };
                if e.file_type().is_ok_and(|t| t.is_file())
                    && let Some(name) = e.file_name().to_str()
                    && (scan.candidate(name) || name.ends_with(".001"))
                {
                    paths.push(e.path());
                }
            }
        } else {
            let selected = if scope == "selection" {
                if self.selectors.is_empty() {
                    return Err("invalid_selection");
                }
                let ids = active.resolve_query_selectors(&self.selectors, control)?;
                Some(if active.disk.is_some() {
                    active
                        .task_view(&ids, false, "", control)?
                        .rows
                        .iter()
                        .map(|e| e.id.get())
                        .collect::<HashSet<_>>()
                } else {
                    crate::extraction::plan::member_indices(active, &ids, false, control)?
                        .into_iter()
                        .map(|i| active.rows[i].id.get())
                        .collect()
                })
            } else {
                None
            };
            let prefix = if scope == "current" {
                text(&opt["prefix"])
            } else {
                ""
            };
            scan.sources += 1;
            let result = scan.walk(active, place, prefix, 0, selected.as_ref());
            if scope == "tabs" {
                if let Err(reason) = result {
                    scan.matched.clear();
                    scan.warn(place, "", reason)?;
                } else {
                    seen.extend(active.source.identities().map_err(scan_error)?);
                }
                paths.extend(
                    opt["tabs"]
                        .as_array()
                        .ok_or("invalid_options")?
                        .iter()
                        .map(|v| PathBuf::from(text(v))),
                );
            } else {
                result?;
            }
        }
        paths.sort();
        paths.dedup();
        for path in paths {
            check(control)?;
            if scan.truncated {
                break;
            }
            let mut p = json!({"source":path.to_string_lossy().replace(std::path::MAIN_SEPARATOR,"/"),"layers":[]});
            if scan.sources >= MAX_SOURCES {
                scan.warn(&p, "", "resource_limit")?;
                break;
            }
            scan.sources += 1;
            let start = scan.matched.len();
            let result = (|| -> Result<()> {
                if !path.is_absolute() || path.to_str().is_none() {
                    return Err("source_io");
                }
                let before = stamp(&path)?;
                let source = Archive::open(&path, control).map_err(scan_error)?;
                let ids = source.source.identities().map_err(scan_error)?;
                if ids.iter().any(|id| seen.contains(id)) {
                    return Ok(());
                }
                seen.extend(ids);
                p["stamp"] = Value::String(before);
                scan.walk(&source, &p, "", 0, None)?;
                if p["stamp"] != stamp(&path)? {
                    return Err("source_changed");
                }
                Ok(())
            })();
            if let Err(e) = result {
                scan.rollback(start);
                scan.warn(&p, "", e)?;
            }
        }
        check(control)?;
        let descending = opt["descending"] == true;
        scan.matched.sort_by(|x, y| {
            let a = text(&x["path"]);
            let b = text(&y["path"]);
            let order = if descending {
                name_order(b, a)
            } else {
                name_order(a, b)
            };
            (y["directory"] == true)
                .cmp(&(x["directory"] == true))
                .then(order)
        });
        check(control)?;
        let count = scan.matched.len();
        if exporting {
            if scan.truncated {
                return Err("resource_limit");
            }
            inventory::save(&scan.matched, &opt, Path::new(&self.output), control)?;
            scan.matched.clear();
        }
        let mut report = json!({
            "hits":scan.hits,"count":count, "scanned":scan.scanned, "sources":scan.sources,
            "omitted":scan.omitted, "exported":exporting, "truncated":scan.truncated
        });
        report["rows"] = Value::Array(scan.matched);
        report["issues"] = Value::Array(scan.issues);
        serde_json::to_vec(&report).map_err(|_| "internal_error")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn multi_match_rules_and_bounds() {
        let control = Cancellation::default();
        let rules = json!({"regex":true,"wholeWord":true,"caseSensitive":false});
        let re = matcher("ab+", &rules).unwrap();
        let (v, more) = occurrences("🦀 AB abb cab\r\naBBb".as_bytes(), &re, 32, &control).unwrap();
        assert_eq!(v.len(), 3);
        assert!(!more);
        assert_eq!(v[0]["column"], 3);
        assert_eq!(v[1]["column"], 6);
        assert_eq!(v[2]["line"], 2);
        assert_eq!(v[2]["length"], 4);
        assert!(occurrences(b"ab ab ab", &re, 2, &control).unwrap().1);
        assert!(matcher("(", &rules).is_err());
        assert!(matcher("(a{1000}){1000}", &rules).is_err());
        let re = matcher("A.", &Value::Null).unwrap();
        assert_eq!(
            occurrences(b"A. a. Ab", &re, 32, &control).unwrap().0.len(),
            1
        );
    }
    #[test]
    fn encoding_position_and_cross_block_matches() {
        let matches_text = |bytes: &[u8], needle: &str| {
            occurrences(
                bytes,
                &matcher(needle, &Value::Null)?,
                32,
                &Cancellation::default(),
            )
            .map(|(v, _)| v.into_iter().next())
        };
        for s in [
            String::from("🦀\r\nabc中文"),
            format!("{}\r\nabc中文", "x".repeat(65529)),
        ] {
            let utf16: Vec<_> = [0xff, 0xfe]
                .into_iter()
                .chain(s.encode_utf16().flat_map(u16::to_le_bytes))
                .collect();
            for bytes in [s.as_bytes(), utf16.as_slice()] {
                let hit = matches_text(bytes, "bc中文").unwrap().unwrap();
                assert_eq!(hit["line"], 2);
                assert_eq!(hit["column"], 1);
                assert_eq!(hit["length"], 4);
            }
        }
        let gb = crate::editor::encode("第一行\r中文", "GB18030").unwrap();
        assert_eq!(matches_text(&gb, "中文").unwrap().unwrap()["encoding"], 6);
        assert!(matches_text(b"not\0text", "not").is_err());
        assert_eq!(
            matches_text("🦀text".as_bytes(), "text").unwrap().unwrap()["column"],
            2
        );
    }
    #[test]
    fn scope_and_identity_survive_damage_and_duplicate_sources() {
        let control = Cancellation::default();
        let path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/zip/normal.zip");
        let a = Archive::open(&path, &control).unwrap();
        let run = |opt: Value, selectors: Vec<String>| {
            let mut input = json!({"place":{"source":path,"layers":[]},"suffixes":[".zip"]});
            input
                .as_object_mut()
                .unwrap()
                .extend(opt.as_object().unwrap().clone());
            Request {
                session: 1,
                options: input.to_string(),
                selectors,
                output: String::new(),
            }
            .run(&a, &control)
            .map(|v| serde_json::from_slice::<Value>(&v).unwrap())
        };
        let tab = json!({"scope":"tabs","tabs":[path,path,path.with_extension("missing")],"filter":"ext:txt size:6","needle":"second"});
        let r = run(tab.clone(), vec![]).unwrap();
        assert_eq!(r["rows"][0]["id"], "4");
        assert_eq!(r["count"], 1);
        assert_eq!(r["omitted"], 1);
        assert_eq!(r["issues"][0]["kind"], "failed");
        let r = run(json!({"scope":"selection"}), vec!["3".into()]).unwrap();
        assert_eq!(r["count"], 1);
        assert_eq!(r["rows"][0]["id"], "3");
        let r = run(
            json!({"scope":"current","prefix":"旅行/","needle":"旅行"}),
            vec![],
        )
        .unwrap();
        assert_eq!(r["count"], 1);
        assert_eq!(r["rows"][0]["hit"]["column"], 2);
        control.cancel();
        assert_eq!(run(tab, vec![]), Err("cancelled"));
    }
    #[test]
    fn protected_and_binary_files_are_not_clean_misses() {
        let space = StreamDirectory::new().unwrap();
        let mut file = space.named_file("protected.zip").unwrap();
        file.write_all(&crate::extraction::password_tests::archive_bytes(
            &[
                ("one.txt", b"secret", Some("test-password"), false),
                ("two.bin", b"a\0b", None, false),
                ("three.log", b"readable", None, false),
            ],
            0,
        ))
        .unwrap();
        file.finish().unwrap();
        let control = Cancellation::default();
        let a = Archive::open(&space.path().unwrap().join("protected.zip"), &control).unwrap();
        let options=json!({"scope":"current","place":{"layers":[]},"needle":"readable","suffixes":[".zip"]}).to_string();
        let bytes = Request {
            session: 1,
            options,
            selectors: vec![],
            output: String::new(),
        }
        .run(&a, &control)
        .unwrap();
        let report: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(report["count"], 1);
        assert_eq!(report["omitted"], 2);
        assert_eq!(report["issues"][0]["kind"], "password");
        assert_eq!(report["issues"][1]["kind"], "skipped");
    }

    #[test]
    fn natural_order_is_shared_and_preserves_case_ties() {
        let mut names = ["图10", "图02", "A10", "a2", "A2", "图2", "图1", "a#"];
        names.sort_by(|a, b| name_order(a, b));
        assert_eq!(
            names,
            ["a#", "a2", "A2", "A10", "图1", "图2", "图02", "图10"]
        );
    }
}
