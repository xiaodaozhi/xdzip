//! Snapshot comparisons. Never join a member name to the user's directory.
use crate::{Archive, preview};
use serde_json::{Value, json};
use std::{collections::BTreeMap, io::Read, path::Path, time::UNIX_EPOCH};
use xdzip_codec_api::{
    Cancellation, Entry, ScanError,
    time::{Timestamp, utc_calendar},
};
use xdzip_io::InputTree;
use zeroize::Zeroizing;

const RECORDS: usize = 20_000;
const NAME_BYTES: usize = 4 << 20;
const FILE_BYTES: usize = 64 << 20;
const READ_BYTES: u64 = 512 << 20;
const REPORT_BYTES: usize = 12 << 20;
type Result<T> = std::result::Result<T, &'static str>;

fn check(control: &Cancellation) -> Result<()> {
    control.check().map_err(|_| "cancelled")
}
#[derive(Clone)]
struct File {
    id: u64,
    name: String,
    size: Option<u64>,
    modified: Option<u32>,
    crc: Option<(u32, u8)>,
    unsafe_member: bool,
}
impl File {
    fn metadata(&self) -> Value {
        json!({"id":self.id,"size":self.size,"modified_dos":self.modified,
          "crc":self.crc.map(|(v,bits)|json!({"bits":bits,"value":v}))})
    }
}
enum Source<'a> {
    Archive(&'a Archive),
    Directory(&'a InputTree),
}
type Pairs = BTreeMap<Vec<u8>, [Vec<File>; 2]>;
impl Source<'_> {
    fn index(
        &self,
        pairs: &mut Pairs,
        side: usize,
        directory: &str,
        control: &Cancellation,
    ) -> Result<()> {
        let mut bytes = 0;
        let mut count = 0;
        let mut push = |key: &[u8], item: File| {
            bytes += key.len() + item.name.len();
            count += 1;
            if bytes > NAME_BYTES || count > RECORDS {
                return Err(ScanError::Limit);
            }
            pairs.entry(key.to_vec()).or_default()[side].push(item);
            Ok(())
        };
        match self {
            Source::Archive(archive) => {
                let prefix = archive
                    .directory_prefix(directory)
                    .map_err(|_| "invalid_selection")?;
                let depth = prefix.iter().filter(|&&c| c == b'/').count();
                let mut visit = |entry: &Entry| {
                    if entry.directory {
                        return Ok(());
                    }
                    let Some(name) = entry.name_bytes().strip_prefix(prefix) else {
                        return Ok(());
                    };
                    let display = if prefix.is_empty() {
                        entry.display_name.clone()
                    } else {
                        entry
                            .display_name
                            .split('/')
                            .skip(depth)
                            .collect::<Vec<_>>()
                            .join("/")
                    };
                    push(
                        name,
                        File {
                            id: entry.id.get(),
                            name: display,
                            size: entry.size_known.then_some(entry.size),
                            modified: (entry.modified_dos != 0).then_some(entry.modified_dos),
                            crc: entry.details.crc,
                            unsafe_member: entry.warning || entry.link,
                        },
                    )
                };
                let map = |err| match err {
                    ScanError::Cancelled => "cancelled",
                    ScanError::Limit => "resource_limit",
                    _ => "source_io",
                };
                if let Some(disk) = &archive.disk {
                    disk.each(control, &mut visit).map_err(map)?;
                } else {
                    for entry in archive.rows.iter() {
                        check(control)?;
                        visit(entry).map_err(map)?;
                    }
                }
            }
            Source::Directory(tree) => {
                for (index, entry) in tree.entries().iter().enumerate() {
                    check(control)?;
                    if entry.directory {
                        continue;
                    }
                    // InputTree holds a directory handle and a version for each file.
                    // Drop the one selected root component for comparison only.
                    let (_, name) = entry.name.split_once('/').ok_or("unsafe_input")?;
                    let modified = entry
                        .modified
                        .duration_since(UNIX_EPOCH)
                        .ok()
                        .and_then(|d| utc_calendar(Timestamp::UnixSeconds(d.as_secs())))
                        .filter(|c| (1980..=2107).contains(&c.year))
                        .and_then(|c| c.wrapping_dos());
                    push(
                        name.as_bytes(),
                        File {
                            id: index as u64 + 1,
                            name: name.to_owned(),
                            size: Some(entry.size),
                            modified,
                            crc: None,
                            unsafe_member: false,
                        },
                    )
                    .map_err(|_| "resource_limit")?;
                }
            }
        }
        Ok(())
    }
    fn read(&self, item: &File, control: &Cancellation) -> Result<Zeroizing<Vec<u8>>> {
        check(control)?;
        match self {
            Source::Archive(archive) => archive.comparison_bytes(item.id, control, FILE_BYTES),
            Source::Directory(tree) => {
                let mut reader = tree.open(item.id as usize - 1).map_err(|e| e.code())?;
                let mut bytes = Zeroizing::new(Vec::new());
                let mut buf = Zeroizing::new(vec![0u8; 65536]);
                loop {
                    check(control)?;
                    let n = reader.read(&mut buf).map_err(|_| "source_io")?;
                    if n == 0 {
                        break;
                    }
                    if bytes.len() + n > FILE_BYTES {
                        return Err("resource_limit");
                    }
                    bytes.extend_from_slice(&buf[..n]);
                }
                Ok(bytes)
            }
        }
    }
}

// Bound both LCS work and returned text. A skipped text view never changes the
// result of the complete binary comparison.
fn text_diff(
    a: &[u8],
    b: &[u8],
    budget: &mut usize,
    cells: &mut usize,
    control: &Cancellation,
) -> Option<Value> {
    if *budget == 0 || a.len().max(b.len()) > preview::TEXT_BYTES {
        return None;
    }
    let decode = |bytes: &[u8]| {
        String::from_utf8(preview::text_with_limit(bytes, preview::TEXT_BYTES).ok()?).ok()
    };
    let (a, b) = (decode(a)?, decode(b)?);
    let lines = |s: &str| s.split_inclusive('\n').count();
    if (lines(&a) + 1).saturating_mul(lines(&b) + 1) > 512 * 1024 {
        return None;
    }
    *cells = cells.checked_sub((lines(&a) + 1) * (lines(&b) + 1))?;
    let left: Vec<_> = a.split_inclusive('\n').collect();
    let right: Vec<_> = b.split_inclusive('\n').collect();
    let width = right.len() + 1;
    let mut lengths = vec![0u32; (left.len() + 1) * width];
    for i in (0..left.len()).rev() {
        control.check().ok()?;
        for j in (0..right.len()).rev() {
            let at = i * width + j;
            lengths[at] = if left[i] == right[j] {
                1 + lengths[at + width + 1]
            } else {
                lengths[at + width].max(lengths[at + 1])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut result = Vec::new();
    while i < left.len() || j < right.len() {
        if i < left.len() && j < right.len() && left[i] == right[j] {
            i += 1;
            j += 1;
            continue;
        }
        if result.len() >= 400 {
            return None;
        }
        let at = i * width + j;
        let (sign, line, text) =
            if j == right.len() || (i < left.len() && lengths[at + width] >= lengths[at + 1]) {
                i += 1;
                ("-", i, left[i - 1])
            } else {
                j += 1;
                ("+", j, right[j - 1])
            };
        result.push(json!({"sign":sign,"line":line,"text":text.trim_end_matches(['\r','\n'])}));
    }
    if result.is_empty() {
        return None;
    }
    let changes = Value::Array(result);
    *budget = budget.checked_sub(serde_json::to_vec(&changes).ok()?.len())?;
    Some(changes)
}

struct Compare<'a> {
    sources: [Source<'a>; 2],
    control: &'a Cancellation,
    exact: bool,
    remaining: u64,
    text_budget: usize,
    cells: usize,
}
impl Compare<'_> {
    fn verify(&mut self, old: &File, new: &File, row: &mut Value) -> Result<&'static str> {
        let a = old.size.ok_or("unknown_size")?;
        let b = new.size.ok_or("unknown_size")?;
        if a.max(b) > FILE_BYTES as u64 {
            return Err("resource_limit");
        }
        self.remaining = self.remaining.checked_sub(a + b).ok_or("resource_limit")?;
        let before = self.sources[0].read(old, self.control)?;
        let after = self.sources[1].read(new, self.control)?;
        if before == after {
            return Ok("equal");
        }
        if let Some(changes) = text_diff(
            &before,
            &after,
            &mut self.text_budget,
            &mut self.cells,
            self.control,
        ) {
            row["lines"] = changes;
        }
        Ok("changed")
    }
    fn classify(
        &mut self,
        left: Option<&File>,
        right: Option<&File>,
        row: &mut Value,
    ) -> Result<&'static str> {
        if left.is_some_and(|f| f.unsafe_member) || right.is_some_and(|f| f.unsafe_member) {
            return Err("unsafe_input");
        }
        let Some(old) = left else { return Ok("added") };
        let Some(new) = right else {
            return Ok("removed");
        };
        let time_changed = old.modified.zip(new.modified).map(|(a, b)| a != b);
        row["time_changed"] = json!(time_changed);
        if self.exact {
            row["reason"] = json!("content");
            return self.verify(old, new, row);
        }
        if old.size.zip(new.size).is_some_and(|(a, b)| a != b) {
            row["reason"] = json!("size");
            return Ok("changed");
        }
        if let Some(((a, m), (b, n))) = old.crc.zip(new.crc)
            && m == n
            && a != b
        {
            row["reason"] = json!("crc");
            return Ok("changed");
        }
        // Timestamps can differ by timezone or precision. Even matching checksums
        // are declarations, so only complete reads can establish equality.
        row["reason"] = json!(if time_changed == Some(true) {
            "time"
        } else {
            "metadata"
        });
        Ok("unverified")
    }
    fn run(&mut self, directories: [&str; 2]) -> Result<Vec<u8>> {
        let mut pairs = Pairs::new();
        for (side, source) in self.sources.iter().enumerate() {
            source.index(&mut pairs, side, directories[side], self.control)?
        }
        let mut summary =
            json!({"added":0,"removed":0,"changed":0,"unverified":0,"failed":0,"equal":0});
        let mut rows = Vec::new();
        let mut ids = Vec::new();
        let mut bytes = 0;
        for [a, b] in pairs.into_values() {
            for index in 0..a.len().max(b.len()) {
                check(self.control)?;
                let (old, new) = (a.get(index), b.get(index));
                let mut row = json!({"path":new.or(old).ok_or("invalid_archive")?.name,
                     "occurrence":index+1, "copies":a.len().max(b.len()),
                     "old":old.map(File::metadata),"new":new.map(File::metadata)});
                let status = match self.classify(old, new, &mut row) {
                    Ok(status) => status,
                    Err("cancelled") => return Err("cancelled"),
                    Err(err) => {
                        row["reason"] = json!(err);
                        "failed"
                    }
                };
                summary[status] = json!(summary[status].as_u64().unwrap_or(0) + 1);
                if matches!(status, "added" | "changed")
                    && let (Source::Archive(_), Some(file)) = (&self.sources[1], new)
                {
                    ids.push(file.id);
                }
                row["status"] = json!(status);
                bytes += serde_json::to_vec(&row)
                    .map_err(|_| "invalid_archive")?
                    .len()
                    + 1;
                if bytes > REPORT_BYTES {
                    return Err("resource_limit");
                }
                rows.push(row)
            }
        }
        check(self.control)?;
        if summary["failed"] != 0 {
            ids.clear();
        }
        serde_json::to_vec(
            &json!({"exact":self.exact,"summary":summary,"entries":rows,"extract_ids":ids}),
        )
        .map_err(|_| "invalid_archive")
    }
}
impl Archive {
    pub(crate) fn compare_locations(
        &self,
        other: Option<&Archive>,
        roots: &[String; 2],
        local: bool,
        exact: bool,
        control: &Cancellation,
    ) -> Result<Vec<u8>> {
        let scan = |path: &str| {
            InputTree::scan(&[path.into()], vec![], &|| control.check().is_err())
                .map_err(|e| e.code())
        };
        let (left, right);
        let baseline = if let Some(a) = other {
            Source::Archive(a)
        } else {
            right = scan(&roots[0])?;
            Source::Directory(&right)
        };
        let current = if local {
            left = scan(&roots[1])?;
            Source::Directory(&left)
        } else {
            Source::Archive(self)
        };
        let mut cmp = Compare {
            sources: [baseline, current],
            control,
            exact,
            remaining: READ_BYTES,
            cells: 16 << 20,
            text_budget: if exact { 1 << 20 } else { 0 },
        };
        let validate = |cmp: &Compare<'_>| -> Result<()> {
            for source in &cmp.sources {
                match source {
                    Source::Archive(a) => a.source.validate().map_err(|_| "source_changed")?,
                    Source::Directory(t) => t
                        .validate(&|| control.check().is_err())
                        .map_err(|e| e.code())?,
                }
            }
            check(control)
        };
        validate(&cmp)?;
        let data = cmp.run([&roots[0], &roots[1]])?;
        validate(&cmp)?;
        Ok(data)
    }
    pub(crate) fn compare(
        &self,
        path: &Path,
        exact: bool,
        text: bool,
        reverse: bool,
        control: &Cancellation,
    ) -> Result<Vec<u8>> {
        check(control)?;
        self.source.validate().map_err(|_| "source_changed")?;
        let directory;
        let other;
        let baseline = if path.is_dir() {
            directory = InputTree::scan(&[path.to_owned()], vec![], &|| control.check().is_err())
                .map_err(|e| e.code())?;
            Source::Directory(&directory)
        } else {
            other = Self::scan_source(
                path,
                control,
                None,
                crate::ScanMode::Catalog,
                None,
                None,
                None,
            )
            .map_err(|err| match err {
                ScanError::SourceChanged => "source_io",
                _ => crate::service::scan_error(err),
            })?;
            Source::Archive(&other)
        };
        let mut sources = [baseline, Source::Archive(self)];
        if reverse {
            sources.swap(0, 1)
        }
        let mut comparison = Compare {
            sources,
            exact,
            control,
            remaining: READ_BYTES,
            cells: 16 << 20,
            text_budget: if text { 1 << 20 } else { 0 },
        };
        let bytes = comparison.run(["", ""])?;
        check(control)?;
        match &comparison.sources[usize::from(reverse)] {
            Source::Archive(a) => a.source.validate().map_err(|_| "source_io")?,
            Source::Directory(t) => t.validate(&|| control.check().is_err()).map_err(|e| {
                if e.code() == "cancelled" {
                    "cancelled"
                } else {
                    "source_io"
                }
            })?,
        }
        self.source.validate().map_err(|_| "source_changed")?;
        check(control)?;
        Ok(bytes)
    }
}

/// Reuse the same no-follow directory enumeration and bounded content reads as exact comparison.
pub(crate) fn sync_files(
    archive: &Archive,
    tree: &InputTree,
    cancel: &Cancellation,
) -> Result<Vec<SyncFile>> {
    let sources = [Source::Archive(archive), Source::Directory(tree)];
    let mut pairs = Pairs::new();
    for (side, src) in sources.iter().enumerate() {
        src.index(&mut pairs, side, "", cancel)?;
    }
    let mut budget = READ_BYTES;
    let mut result = Vec::new();
    for (key, pair) in pairs {
        let mut hashes = [None, None];
        for (i, list) in pair.iter().enumerate() {
            if list.len() > 1 {
                return Err("name_collision");
            }
            if let Some(file) = list.first() {
                if file.unsafe_member {
                    return Err("unsafe_input");
                }
                let len = file.size.ok_or("unknown_size")?;
                if len > FILE_BYTES as u64 {
                    return Err("resource_limit");
                }
                budget = budget.checked_sub(len).ok_or("resource_limit")?;
                let bytes = sources[i].read(file, cancel)?;
                if bytes.len() as u64 != len {
                    return Err("source_changed");
                }
                hashes[i] = Some(blake3::hash(&bytes));
            }
        }
        result.push(SyncFile {
            name: String::from_utf8(key).map_err(|_| "unsafe_name")?,
            old: pair[0].first().map(|f| f.id as usize - 1),
            new: pair[1].first().map(|f| f.id as usize - 1),
            hashes,
        });
    }
    Ok(result)
}
pub(crate) struct SyncFile {
    pub name: String,
    pub old: Option<usize>,
    pub new: Option<usize>,
    pub hashes: [Option<blake3::Hash>; 2],
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/zip/normal.zip")
    }
    #[test]
    fn pane_comparison_uses_relative_names_and_rejects_expired_directories() {
        let stop = Cancellation::default();
        let a = Archive::open(&fixture(), &stop).unwrap();
        let b = Archive::open(&fixture(), &stop).unwrap();
        let dir = a
            .directories
            .as_ref()
            .unwrap()
            .iter()
            .find(|n| n.path == "旅行/")
            .unwrap();
        let id = format!("d{}", dir.id);
        let output = a
            .compare_locations(Some(&b), &[id.clone(), id.clone()], false, true, &stop)
            .unwrap();
        let report: Value = serde_json::from_slice(&output).unwrap();
        assert_eq!(report["entries"][0]["path"], "说明.txt");
        assert_eq!(report["summary"]["equal"], 1);
        assert_eq!(
            a.compare_locations(Some(&b), &[id, "d999999".into()], false, false, &stop),
            Err("invalid_selection")
        );
    }
    #[test]
    fn matching_metadata_needs_verification_and_duplicate_ids_survive() {
        let stop = Cancellation::default();
        let a = Archive::open(&fixture(), &stop).unwrap();
        for exact in [false, true] {
            let report: Value =
                serde_json::from_slice(&a.compare(&fixture(), exact, true, false, &stop).unwrap())
                    .unwrap();
            assert_eq!(
                report["summary"][if exact { "equal" } else { "unverified" }],
                4
            );
            let rows = report["entries"].as_array().unwrap();
            let ids: Vec<_> = rows
                .iter()
                .filter(|row| row["path"] == "notes.txt")
                .map(|row| row["new"]["id"].as_u64().unwrap())
                .collect();
            assert_eq!(ids, [3, 4]);
            assert_eq!(report["extract_ids"], json!([]));
        }
    }
    #[test]
    fn cancellation_discards_result_and_leaves_source_usable() {
        let stop = Cancellation::default();
        let a = Archive::open(&fixture(), &stop).unwrap();
        stop.cancel();
        assert_eq!(
            a.compare(&fixture(), true, true, false, &stop),
            Err("cancelled")
        );
        assert_eq!(a.entry(3).unwrap().display_name, "notes.txt");
        let fresh = Cancellation::default();
        assert!(a.compare(&fixture(), false, false, false, &fresh).is_ok());
    }
    #[test]
    fn text_diff_preserves_line_numbers_and_rejects_binary_or_oversized_work() {
        let stop = Cancellation::default();
        let mut bytes = 4096;
        let mut cells = 128;
        let lines = text_diff(
            b"one\ntwo\n",
            b"one\nadded\ntwo\n",
            &mut bytes,
            &mut cells,
            &stop,
        )
        .unwrap();
        assert_eq!(lines, json!([{"sign":"+","line":2,"text":"added"}]));
        assert!(text_diff(b"\x00", b"x", &mut bytes, &mut cells, &stop).is_none());
        assert!(text_diff(&[b'\n'; 80], &[b'\n'; 80], &mut bytes, &mut cells, &stop).is_none());
        assert!(text_diff(b"a", b"b", &mut 0, &mut cells, &stop).is_none());
    }
}
