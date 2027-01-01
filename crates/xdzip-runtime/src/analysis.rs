//! Physical metadata only. Never create a payload reader or change the active query.
use crate::Archive;
use serde_json::{Value, json};
use std::cmp::Reverse;
use std::collections::BTreeMap;
use xdzip_codec_api::{Cancellation, Entry, ScanError};

const LEADERS: usize = 20;
const GROUPS: usize = 8192;
const LABEL_BYTES: usize = 4 << 20;

#[derive(Default, Clone, Copy)]
pub(crate) struct Stats {
    files: u64,
    size: u64,
    packed: u64,
    unknown: u64,
    shared: u64,
    representative: Option<(u64, Reverse<u64>)>,
}
impl Stats {
    fn file(row: &Entry) -> Self {
        let size = if row.size_known { row.size } else { 0 };
        let packed = row.packed_size_known();
        Self {
            files: 1,
            size,
            packed: if packed { row.packed_size } else { 0 },
            unknown: u64::from(!row.size_known),
            shared: u64::from(!packed),
            representative: Some((size, Reverse(row.id.get()))),
        }
    }
    fn add(&mut self, value: Self) -> Result<(), ScanError> {
        self.files += value.files;
        self.size = self.size.checked_add(value.size).ok_or(ScanError::Limit)?;
        self.packed = self
            .packed
            .checked_add(value.packed)
            .ok_or(ScanError::Limit)?;
        self.unknown += value.unknown;
        self.shared += value.shared;
        self.representative = self.representative.max(value.representative);
        Ok(())
    }
    // A display estimate must never reject an otherwise browsable archive.
    pub(crate) fn observe(&mut self, row: &Entry) {
        if !row.directory && !row.link && self.add(Self::file(row)).is_err() {
            self.unknown = 1;
            self.shared = 1;
        }
    }
    fn summary(self) -> crate::service::ArchiveSummary {
        crate::service::ArchiveSummary {
            stream_bytes: 0,
            volume_edit_bytes: 0,
            size: (self.unknown == 0).then_some(self.size),
            packed: (self.shared == 0).then_some(self.packed),
            ratio_percent: (self.unknown == 0 && self.shared == 0 && self.size != 0)
                .then(|| (u128::from(self.packed) * 10_000 / u128::from(self.size)) as f64 / 100.0),
        }
    }
    fn json(&self) -> Value {
        let ratio = self.summary().ratio_percent;
        json!({
            "files":self.files, "size":(self.unknown==0).then_some(self.size),
            "known_size":self.size, "unknown_sizes":self.unknown,
            "packed_size":(self.shared==0).then_some(self.packed),
            "unknown_packed":self.shared, "ratio_percent":ratio,
        })
    }
}

// Keep exact totals even when a million distinct paths cannot be retained.
#[derive(Default)]
struct Groups {
    values: BTreeMap<String, Stats>,
    bytes: usize,
    other: Stats,
}
impl Groups {
    fn push(&mut self, label: &str, value: Stats) -> Result<(), ScanError> {
        if let Some(group) = self.values.get_mut(label) {
            group.add(value)
        } else if self.values.len() >= GROUPS || self.bytes + label.len() > LABEL_BYTES {
            self.other.add(value)
        } else {
            self.bytes += label.len();
            self.values.insert(label.to_owned(), value);
            Ok(())
        }
    }
    fn finish(
        mut self,
        archive: &Archive,
        control: &Cancellation,
    ) -> Result<Vec<Value>, ScanError> {
        let mut groups: Vec<_> = self.values.into_iter().collect();
        groups.sort_unstable_by(|a, b| b.1.size.cmp(&a.1.size).then_with(|| a.0.cmp(&b.0)));
        let mut result = Vec::new();
        for (label, stats) in groups {
            control.check()?;
            if result.len() == LEADERS {
                self.other.add(stats)?;
                continue;
            }
            let mut value = stats.json();
            value["name"] = json!(label);
            if let Some((_, Reverse(id))) = stats.representative {
                let row = archive.entry(id)?;
                locate(&mut value, &row);
            }
            result.push(value);
        }
        if self.other.files != 0 {
            let mut other = self.other.json();
            other["other"] = json!(true);
            result.push(other);
        }
        Ok(result)
    }
}

pub(crate) fn locate(value: &mut Value, row: &Entry) {
    value["id"] = json!(row.id.get());
    // The physical ID is the only selection authority. The parent is a
    // navigation hint, never a destination for extraction.
    if let Ok(path) = std::str::from_utf8(row.name_bytes()) {
        value["parent"] = json!(
            path.rsplit_once('/')
                .map_or(String::new(), |(dir, _)| format!("{dir}/"))
        );
    }
}
fn file(archive: &Archive, id: u64) -> Result<Value, ScanError> {
    let row = archive.entry(id)?;
    let mut value = Stats::file(&row).json();
    value["name"] = json!(row.display_name);
    locate(&mut value, &row);
    Ok(value)
}

#[derive(Clone, Copy)]
struct Ranked {
    size: u64,
    packed: u64,
    id: u64,
}
fn rank(rows: &mut Vec<Ranked>, item: Ranked, by_ratio: bool) {
    let position = rows.partition_point(|other| {
        let ratio = if by_ratio {
            (u128::from(other.packed) * u128::from(item.size))
                .cmp(&(u128::from(item.packed) * u128::from(other.size)))
        } else {
            std::cmp::Ordering::Equal
        };
        ratio
            .then(other.size.cmp(&item.size))
            .then(item.id.cmp(&other.id))
            .is_gt()
    });
    if position < LEADERS {
        rows.insert(position, item);
        rows.truncate(LEADERS);
    }
}

#[derive(Default)]
struct Analysis {
    image_details: std::collections::BTreeSet<String>,
    total: Stats,
    directories: Groups,
    types: Groups,
    largest: Vec<Ranked>,
    low: Vec<Ranked>,
    // Fixed-width keys only, 24 MiB or less for a million indexed records.
    checksums: Vec<(Reverse<u64>, u32, u64)>,
}
impl Analysis {
    fn visit(&mut self, row: &Entry) -> Result<(), ScanError> {
        if self.image_details.len() < 1024
            && let Some(description) = &row.details.attributes
            && description.len() <= 256
        {
            self.image_details.insert(description.clone());
        }
        if row.directory || row.link {
            return Ok(());
        }
        let stats = Stats::file(row);
        self.total.add(stats)?;
        let (dir, leaf) = row
            .display_name
            .rsplit_once('/')
            .unwrap_or(("", &row.display_name));
        self.directories.push(dir, stats)?;
        let extension = leaf
            .rsplit_once('.')
            .filter(|(stem, _)| !stem.is_empty())
            .map_or("", |(_, ext)| ext);
        self.types.push(&extension.to_lowercase(), stats)?;
        if row.size_known {
            let item = Ranked {
                size: row.size,
                packed: row.packed_size,
                id: row.id.get(),
            };
            rank(&mut self.largest, item, false);
            if row.size > 0 {
                if row.packed_size_known()
                    && u128::from(row.packed_size) * 10 >= u128::from(row.size) * 9
                {
                    rank(&mut self.low, item, true);
                }
                if let Some((crc, 32)) = row.details.crc {
                    self.checksums.push((Reverse(row.size), crc, item.id));
                }
            }
        }
        Ok(())
    }
    fn finish(mut self, archive: &Archive, control: &Cancellation) -> Result<Vec<u8>, ScanError> {
        control.check()?;
        self.checksums.sort_unstable();
        let mut duplicates = Vec::new();
        let mut candidate_groups = 0;
        for group in self.checksums.chunk_by(|x, y| x.0 == y.0 && x.1 == y.1) {
            control.check()?;
            if group.len() < 2 {
                continue;
            }
            candidate_groups += 1;
            if duplicates.len() < LEADERS {
                duplicates.push(json!({"size":group[0].0.0,"crc32":format!("{:08X}",group[0].1),
                    "files":group.len(),"examples":[file(archive,group[0].2)?,file(archive,group[1].2)?]}));
            }
        }
        let files = |ranked: Vec<Ranked>| {
            ranked
                .into_iter()
                .map(|r| {
                    control.check()?;
                    file(archive, r.id)
                })
                .collect::<Result<Vec<Value>, ScanError>>()
        };
        let mut report = json!({
            "schema_version":1,"metadata_only":true,"format":archive.format().label(),
            "records":archive.len(),"total":self.total.json(),"ranking_limit":LEADERS,
            "directories":self.directories.finish(archive,control)?,
            "types":self.types.finish(archive,control)?,
            "largest":files(self.largest)?,"low_savings":files(self.low)?,
            "duplicate_groups":candidate_groups,"duplicate_candidates":duplicates,
        });
        if matches!(
            archive.format(),
            xdzip_codec_api::Format::Wim
                | xdzip_codec_api::Format::Gho
                | xdzip_codec_api::Format::Vhd
                | xdzip_codec_api::Format::Vhdx
        ) {
            report["image"] = json!({"descriptions":self.image_details,"source_bytes":archive.source.length(),"parts":archive.source.retry_versions().len()});
        }
        let bytes = serde_json::to_vec(&report).map_err(|_| ScanError::Invalid)?;
        if bytes.len() > 8 << 20 {
            return Err(ScanError::Limit);
        }
        Ok(bytes)
    }
}
impl Archive {
    pub(crate) fn status_summary(
        &self,
        control: &Cancellation,
    ) -> Result<crate::service::ArchiveSummary, ScanError> {
        if let Some(index) = &self.disk {
            return Ok(index.summary.summary());
        }
        let mut stats = Stats::default();
        for rows in self.rows.chunks(1024) {
            control.check()?;
            for entry in rows {
                stats.observe(entry);
            }
        }
        Ok(stats.summary())
    }

    pub(crate) fn analyze(&self, control: &Cancellation) -> Result<Vec<u8>, ScanError> {
        control.check()?;
        self.source.validate()?;
        let mut analysis = Analysis::default();
        analysis
            .checksums
            .try_reserve_exact(self.len())
            .map_err(|_| ScanError::Limit)?;
        if let Some(disk) = &self.disk {
            disk.each(control, &mut |entry| analysis.visit(entry))?;
        } else {
            for row in self.rows.iter() {
                control.check()?;
                analysis.visit(row)?;
            }
        }
        let bytes = analysis.finish(self, control)?;
        control.check()?;
        self.source.validate()?;
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use xdzip_domain::identity::EntryId;
    fn fixture() -> Archive {
        Archive::open(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../tests/fixtures/zip/normal.zip"),
            &Cancellation::default(),
        )
        .unwrap()
    }
    fn report(a: &Archive) -> Value {
        serde_json::from_slice(&a.analyze(&Cancellation::default()).unwrap()).unwrap()
    }
    #[test]
    fn same_names_keep_identity_zero_denominators_and_unknown_spans() {
        let mut a = fixture();
        let result = report(&a);
        assert_eq!(result["records"], 5);
        assert_eq!(result["total"]["files"], 4);
        assert_eq!(result["largest"][1]["id"], 4);
        assert_eq!(result["largest"][2]["id"], 3);
        assert_eq!(result["largest"][1]["name"], result["largest"][2]["name"]);
        assert!(result["largest"][3]["ratio_percent"].is_null());
        assert_eq!(result["duplicate_groups"], 0);
        let rows = Arc::make_mut(&mut a.rows);
        rows[1].details.shared_packed_data = true;
        rows[2].size_known = false;
        let result = report(&a);
        assert!(result["total"]["packed_size"].is_null());
        assert!(result["total"]["size"].is_null());
        assert_eq!(result["total"]["known_size"], 18);
        assert_eq!(result["low_savings"].as_array().unwrap().len(), 1);
        assert_eq!(result["low_savings"][0]["id"], 4);
    }
    #[test]
    fn status_matches_analysis_and_preserves_unknowns() {
        let a = fixture();
        let stats = a.status_summary(&Cancellation::default()).unwrap();
        let full = report(&a);
        assert_eq!(full["total"]["ratio_percent"].as_f64(), stats.ratio_percent);
        assert_eq!(full["total"]["size"].as_u64(), stats.size);
        assert_eq!(full["total"]["packed_size"].as_u64(), stats.packed);
        let mut row = a.rows.iter().find(|row| !row.directory).unwrap().clone();
        let mut stats = Stats::default();
        row.size = 0;
        stats.observe(&row);
        assert_eq!(stats.summary().size, Some(0));
        assert_eq!(stats.summary().ratio_percent, None);
        row.size_known = false;
        stats.observe(&row);
        assert_eq!(stats.summary().size, None);
        assert_eq!(stats.summary().ratio_percent, None);
    }
    #[test]
    fn crc_candidates_are_metadata_only_and_keep_both_ids() {
        let mut a = fixture();
        let rows = Arc::make_mut(&mut a.rows);
        for row in &mut rows[2..=3] {
            row.size = 10;
            row.details.crc = Some((0, 32));
        }
        rows[1].size = 10;
        rows[1].details.crc = Some((0, 16));
        let result = report(&a);
        let group = &result["duplicate_candidates"][0];
        assert_eq!(group["files"], 2);
        assert_eq!(group["examples"][0]["id"], 3);
        assert_eq!(group["examples"][1]["id"], 4);
        assert_eq!(result["duplicate_groups"], 1);
        assert_eq!(result["metadata_only"], true);
        let stop = Cancellation::default();
        stop.cancel();
        assert_eq!(a.analyze(&stop), Err(ScanError::Cancelled));
    }
    #[test]
    fn bounded_groups_conserve_bytes_and_sort_exact_ratios() {
        let mut a = fixture();
        let template = a.rows[1].clone();
        a.rows = Arc::new(
            (1..=GROUPS + 3)
                .map(|id| {
                    let mut row = template.clone();
                    row.id = EntryId::try_from(id as u64).unwrap();
                    row.display_name = format!("d{id}/file.X{id}");
                    row.size = 100;
                    row.packed_size = if id == 23 { 125 } else { 90 };
                    row
                })
                .collect(),
        );
        let data = report(&a);
        for key in ["directories", "types"] {
            let groups = data[key].as_array().unwrap();
            assert_eq!(groups.len(), LEADERS + 1);
            assert_eq!(groups[LEADERS]["other"], true);
            assert_eq!(
                groups
                    .iter()
                    .map(|v| v["size"].as_u64().unwrap())
                    .sum::<u64>(),
                (GROUPS as u64 + 3) * 100
            );
        }
        assert_eq!(data["low_savings"][0]["id"], 23);
        assert_eq!(data["low_savings"][1]["ratio_percent"], 90.0);
        a.rows = Arc::new(Vec::new());
        let empty = report(&a);
        assert_eq!(empty["total"]["files"], 0);
        assert!(empty["total"]["ratio_percent"].is_null());
        assert_eq!(empty["largest"], json!([]));
    }
}
