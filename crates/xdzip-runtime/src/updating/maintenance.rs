//! Plans never grant authority. Rebuild them from the live session at confirmation.
use super::*;
use serde_json::{Value, json};
use std::collections::BTreeSet;

type Result<T> = std::result::Result<T, &'static str>;
pub(crate) struct Request {
    pub mode: u8,
    pub path: String,
    pub proof: String,
    pub selected: Vec<String>,
}
pub(crate) enum Outcome {
    Report(Vec<u8>),
    Apply(Box<Job>),
}
fn report(data: Value) -> Result<Outcome> {
    let bytes = serde_json::to_vec(&data).map_err(|_| "resource_limit")?;
    if bytes.len() > 8 << 20 {
        return Err("resource_limit");
    }
    Ok(Outcome::Report(bytes))
}
fn basic_job(a: &Archive, op: Operation) -> Result<Outcome> {
    Ok(Outcome::Apply(Box::new(Job {
        parent: None,
        history: None,
        volume_output: None,
        source: a.source.fork().map_err(|_| "source_changed")?,
        rows: a.rows.clone(),
        format: a.format,
        password: a.password.clone(),
        options: Options {
            inputs: vec![],
            directory: String::new(),
            conflict: ConflictPolicy::Ask,
        },
        prefix: String::new(),
        session: a.key.session.get(),
        operation: op,
    })))
}
impl Request {
    pub(crate) fn execute(
        self,
        a: &Archive,
        history: &history::Shared,
        cancel: &Cancellation,
    ) -> Result<Outcome> {
        a.source.validate().map_err(|_| "source_changed")?;
        if matches!(self.mode, 0 | 3) {
            let mut h = history.lock().unwrap();
            if self.mode == 3 && h.report(&a.source, false)["proof"] != self.proof {
                return Err("stale_session");
            }
            return report(h.report(&a.source, self.mode == 3));
        }
        if self.mode == 8 {
            let cache = std::path::Path::new(&self.path);
            if !cache.is_absolute() {
                return Err("unsafe_input");
            }
            let list =
                |approved: &[String]| xdzip_io::inspect_cache(cache, approved).map_err(output);
            let mut items = list(&[])?;
            let token = |items: &[xdzip_io::CacheItem]| {
                let mut keys = items
                    .iter()
                    .filter(|i| i.state == "available")
                    .map(|i| i.key.clone())
                    .collect::<Vec<_>>();
                keys.sort();
                (
                    blake3::hash(keys.join("\n").as_bytes())
                        .to_hex()
                        .to_string(),
                    keys,
                )
            };
            let (proof, keys) = token(&items);
            let mut skipped = 0;
            if !self.proof.is_empty() {
                if self.proof != proof {
                    skipped = 1;
                } else {
                    cancel.check().map_err(|_| "cancelled")?;
                    items = list(&keys)?;
                    skipped = items.iter().filter(|i| keys.contains(&i.key)).count();
                }
            }
            let rows = items
                .iter()
                .map(|i| json!({"kind":i.kind,"size":i.size,"state":i.state,"modified":i.modified}))
                .collect::<Vec<_>>();
            return report(json!({"rows":rows,"proof":token(&items).0,"skipped":skipped}));
        }
        if self.mode == 7 {
            if self.path.trim().is_empty() || self.path.len() > 1024 {
                return Err("invalid_search");
            }
            return report(
                json!({"ranges":a.matching_ranges(Some(&self.path),&BTreeSet::new(),cancel)?}),
            );
        }
        // A report only reads physical IDs. Do not require writable names
        // or a rewrite-capable format until a deletion is actually requested.
        if self.mode == 4 && self.proof.is_empty() && self.selected.is_empty() {
            let view;
            let source = if a.disk.is_some() {
                view = a.task_view(&[], true, "", cancel)?;
                &view
            } else {
                a
            };
            let result = self.duplicates(source, cancel)?;
            a.source.validate().map_err(|_| "source_changed")?;
            return Ok(result);
        }
        if !a.can_update() {
            return Err("unsupported_feature");
        }
        let result = match self.mode {
            1 | 2 => {
                let redo = self.mode == 2;
                history
                    .lock()
                    .unwrap()
                    .check(&a.source, redo, &self.proof)?;
                basic_job(a, Operation::Restore(redo))
            }
            4 => self.duplicates(a, cancel),
            5 | 6 => self.sync(a, cancel),
            _ => Err("invalid_options"),
        };
        a.source.validate().map_err(|_| "source_changed")?;
        result
    }
    fn duplicates(self, a: &Archive, cancel: &Cancellation) -> Result<Outcome> {
        if !self.proof.is_empty() || !self.selected.is_empty() {
            existing_names(&a.rows, cancel)?;
        }
        let mut candidates = BTreeMap::<u64, Vec<&Entry>>::new();
        let mut skipped = 0;
        for row in a.rows.iter().filter(|r| !r.directory) {
            if row.link || row.warning || !row.size_known || row.size > 64 << 20 {
                skipped += 1;
                continue;
            }
            candidates.entry(row.size).or_default().push(row);
        }
        let mut budget = 512u64 << 20;
        let mut groups = vec![];
        let mut fingerprint = blake3::Hasher::new();
        let mut removals: BTreeSet<_> = self.selected.iter().cloned().collect();
        let mut count = 0;
        for (size, rows) in candidates.into_iter().filter(|(_, r)| r.len() > 1) {
            let mut equal = BTreeMap::new();
            for row in rows {
                cancel.check().map_err(|_| "cancelled")?;
                let Some(left) = budget.checked_sub(size) else {
                    skipped += 1;
                    continue;
                };
                budget = left;
                let data = match a.comparison_bytes(row.id.get(), cancel, 64 << 20) {
                    Ok(v) if v.len() as u64 == size => v,
                    Err("cancelled") => return Err("cancelled"),
                    _ => {
                        skipped += 1;
                        continue;
                    }
                };
                let hash = blake3::hash(&data);
                equal
                    .entry(*hash.as_bytes())
                    .or_insert_with(Vec::new)
                    .push(row);
            }
            for (hash, mut members) in equal.into_iter().filter(|(_, m)| m.len() > 1) {
                members.sort_by_key(|r| r.name_bytes());
                fingerprint.update(&hash);
                count += members.len();
                if count > 10000 {
                    return Err("resource_limit");
                }
                let mut keep = false;
                let mut items = vec![];
                for row in members {
                    let id = row.id.get().to_string();
                    keep |= !removals.remove(&id);
                    items.push(json!({"id":id,"name":row.display_name,"modified":row.modified_dos,"size":row.size}));
                }
                if !keep {
                    return Err("invalid_selection");
                }
                groups.push(items);
            }
        }
        if !removals.is_empty() {
            return Err("invalid_selection");
        }
        let mut data = json!({"groups":groups,"skipped":skipped});
        fingerprint.update(data.to_string().as_bytes());
        let proof = fingerprint.finalize().to_hex().to_string();
        if self.proof.is_empty() {
            data["proof"] = json!(proof);
            return report(data);
        }
        if proof != self.proof {
            return Err("source_changed");
        }
        let options = EntryEditOptions {
            selected: self.selected,
            directory: String::new(),
            action: EntryEdit::SearchDelete,
        };
        Ok(Outcome::Apply(Box::new(
            a.edit_entries_job(options, cancel)?,
        )))
    }
    fn sync(self, a: &Archive, cancel: &Cancellation) -> Result<Outcome> {
        let path = PathBuf::from(self.path);
        if !path.is_absolute() || !path.is_dir() {
            return Err("unsafe_input");
        }
        let tree = InputTree::scan(&[path], vec![], &|| cancel.check().is_err())
            .map_err(addition_input_error)?;
        for id in a.source.identities().map_err(|_| "source_changed")? {
            if tree.contains_identity(id) {
                return Err("protected_source");
            }
        }
        let mirror = self.mode == 6;
        let files = crate::comparison::sync_files(a, &tree, cancel)?;
        let (names, _) = existing_names(&a.rows, cancel)?;
        let mut fingerprint = blake3::Hasher::new();
        fingerprint.update(&[self.mode]);
        let mut rows = vec![];
        let mut remove = vec![];
        let mut insert = vec![];
        for file in files {
            let [old, new] = file.hashes;
            let name = file.name;
            let status = match (old, new) {
                (None, Some(_)) => "added",
                (Some(_), None) => "removed",
                _ if old == new => "equal",
                _ => "changed",
            };
            for hash in [old, new].into_iter().flatten() {
                fingerprint.update(hash.as_bytes());
            }
            if old != new {
                if let Some(i) = file.old
                    && (mirror || new.is_some())
                {
                    remove.push(i);
                }
                if let Some(i) = file.new {
                    insert.push(i);
                }
            }
            rows.push(json!({"name":name,"status":status}));
        }
        for (index, item) in tree
            .entries()
            .iter()
            .enumerate()
            .filter(|(_, e)| e.directory)
        {
            let Some((_, name)) = item.name.split_once('/') else {
                continue;
            };
            let name = name.trim_end_matches('/');
            if name.is_empty() {
                continue;
            }
            if !names.contains_key(name) {
                rows.push(json!({"name":format!("{name}/"),"status":"added"}));
                insert.push(index);
            }
        }
        let sync = Sync {
            tree,
            remove,
            insert,
        };
        sync.validate(cancel)?;
        let mut data = json!({"rows":rows,"changes":sync.remove.len()+sync.insert.len(),"rebuild":a.source.length()});
        fingerprint.update(data.to_string().as_bytes());
        let proof = fingerprint.finalize().to_hex().to_string();
        if self.proof.is_empty() {
            data["proof"] = json!(proof);
            return report(data);
        }
        if self.proof != proof {
            return Err("source_changed");
        }
        if sync.remove.is_empty() && sync.insert.is_empty() {
            return Err("invalid_selection");
        }
        basic_job(a, Operation::Sync(Box::new(sync)))
    }
}
pub(super) struct Sync {
    pub(super) tree: InputTree,
    remove: Vec<usize>,
    insert: Vec<usize>,
}
impl Sync {
    pub(super) fn bytes(&self) -> usize {
        self.tree
            .entries()
            .iter()
            .map(|e| e.name.capacity() + 256)
            .sum::<usize>()
            + (self.remove.capacity() + self.insert.capacity()) * 8
    }
    pub(super) fn validate(&self, cancel: &Cancellation) -> Result<()> {
        self.tree
            .validate(&|| cancel.check().is_err())
            .map_err(addition_input_error)
    }
    pub(super) fn plan(&self, p: &mut Planner<'_>, additions: &mut Additions<'_>) -> Result<()> {
        self.validate(&p.control.cancel)?;
        for &i in &self.remove {
            p.keep[i] = false;
            let name = std::str::from_utf8(p.rows[i].name_bytes()).map_err(|_| "unsafe_name")?;
            p.names.remove(name);
        }
        for &index in &self.insert {
            let e = &self.tree.entries()[index];
            let name = e
                .name
                .split_once('/')
                .ok_or("unsafe_input")?
                .1
                .trim_end_matches('/');
            archive_components(name.as_bytes(), false).ok_or("unsafe_name")?;
            insert_name(
                &mut p.names,
                &mut p.namespace_bytes,
                name,
                e.directory,
                Some(index),
            )?;
            additions.entries.push(EncodeEntry {
                name: name.to_owned(),
                size: e.size,
                directory: e.directory,
                modified_unix: e
                    .modified
                    .duration_since(UNIX_EPOCH)
                    .map_or(0, |d| d.as_secs() as i64),
            });
            additions.indices.push(index);
        }
        Ok(())
    }
}
