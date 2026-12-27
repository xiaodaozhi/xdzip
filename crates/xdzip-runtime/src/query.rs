//! One cached immutable query order; transport batches only resolve row identities.
use crate::{Archive, index::RowRef, listing::ListingRow};
use xdzip_codec_api::{Cancellation, ScanError};
use xdzip_domain::identity::{QueryGeneration, QueryId};
use xdzip_domain::query::{PageRequest, QueryKey};

/// Name bytes per transport batch, in addition to the 128-row bound.
pub const MAX_BATCH_NAME_BYTES: usize = 64 * 1024;
/// Bound raw optional comments before display decoding and cross-thread conversion.
pub const MAX_BATCH_COMMENT_BYTES: usize = 1024 * 1024;

/// Query failure distinct from a codec failure.
#[derive(Debug, Eq, PartialEq)]
pub enum QueryError {
    /// Metadata, source version or admission failure.
    Scan(ScanError),
    /// Continuation refers to a superseded result or generation.
    Stale,
}
impl std::fmt::Display for QueryError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Scan(error) => error.fmt(formatter),
            Self::Stale => formatter.write_str("stale_query"),
        }
    }
}
impl std::error::Error for QueryError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Scan(error) => Some(error),
            Self::Stale => None,
        }
    }
}
impl From<ScanError> for QueryError {
    fn from(error: ScanError) -> Self {
        Self::Scan(error)
    }
}
pub(crate) struct QuerySnapshot {
    pub key: QueryKey,
    directory: String,
    text: String,
    sort: u8,
    rows: Vec<RowRef>,
    disk: Option<crate::disk_index::DiskQuery>,
}
#[derive(Default)]
pub(crate) struct Selections {
    // Bound both the number of visited directories and the stored physical identities.
    visits: std::collections::VecDeque<(u64, String, String, std::collections::BTreeSet<String>)>,
}
impl Selections {
    pub(crate) fn remember(
        &mut self,
        archive: &Archive,
        selectors: &[String],
        cancel: &Cancellation,
    ) -> Result<(), &'static str> {
        let Some(q) = &archive.cached_query else {
            return Ok(());
        };
        let session = archive.key().session.get();
        let selected = archive.resolve_query_selectors(selectors, cancel)?;
        self.visits
            .retain(|(s, d, t, _)| *s != session || d != &q.directory || t != &q.text);
        if !selected.is_empty() {
            self.visits.push_front((
                session,
                q.directory.clone(),
                q.text.clone(),
                selected.into_iter().collect(),
            ));
            while self.visits.len() > 16
                || self.visits.iter().map(|v| v.3.len()).sum::<usize>()
                    > xdzip_codec_api::MAX_ENTRIES
            {
                self.visits.pop_back();
            }
        }
        Ok(())
    }
    pub(crate) fn restore(
        &self,
        a: &Archive,
        cancel: &Cancellation,
    ) -> Result<Vec<u32>, &'static str> {
        let Some(q) = &a.cached_query else {
            return Ok(vec![]);
        };
        let Some((_, _, _, ids)) = self
            .visits
            .iter()
            .find(|(s, d, t, _)| *s == a.key().session.get() && d == &q.directory && t == &q.text)
        else {
            return Ok(vec![]);
        };
        a.matching_ranges(None, ids, cancel)
    }
}
impl Archive {
    pub(crate) fn matching_ranges(
        &self,
        rule: Option<&str>,
        ids: &std::collections::BTreeSet<String>,
        cancel: &Cancellation,
    ) -> Result<Vec<u32>, &'static str> {
        use crate::search::{Metadata, Search};
        let q = self.cached_query.as_ref().ok_or("stale_query")?;
        let search = rule
            .map(Search::parse)
            .transpose()
            .map_err(|_| "invalid_search")?;
        let mut ranges = vec![];
        let mut add = |at: usize, row: RowRef| -> Result<(), &'static str> {
            let yes = if let Some(search) = &search {
                match row {
                    RowRef::Directory(i) => {
                        let dir = self
                            .directories
                            .as_ref()
                            .and_then(|d| d.get(i))
                            .ok_or("stale_query")?;
                        search.matches(Metadata {
                            name: &dir.path,
                            directory: true,
                            size: None,
                            date: 0,
                            method: 0,
                            encrypted: false,
                            warning: false,
                        })
                    }
                    RowRef::Physical(i) => {
                        if let Some(disk) = &self.disk {
                            let item = disk.get(i as u64 + 1).map_err(|_| "source_io")?;
                            search.matches((&item).into())
                        } else {
                            search.matches(self.rows.get(i).ok_or("stale_query")?.into())
                        }
                    }
                }
            } else {
                ids.contains(&match row {
                    RowRef::Physical(i) => (i + 1).to_string(),
                    RowRef::Directory(i) => format!("d{}", i + 1),
                })
            };
            if yes {
                let index = at as u32;
                if let Some(end) = ranges.last_mut()
                    && *end + 1 == index
                {
                    *end = index
                } else if ranges.len() < 8192 {
                    ranges.extend([index, index])
                } else {
                    return Err("resource_limit");
                }
            }
            Ok(())
        };
        if let Some(disk) = &q.disk {
            let mut offset = 0;
            while offset < disk.total {
                cancel.check().map_err(|_| "cancelled")?;
                let page = disk.page(offset).map_err(|_| "source_io")?;
                if page.is_empty() {
                    return Err("stale_query");
                }
                for token in page {
                    let row = if let Some(i) = crate::disk_index::navigation_token(token) {
                        RowRef::Directory(i)
                    } else {
                        RowRef::Physical(token as usize - 1)
                    };
                    add(offset, row)?;
                    offset += 1;
                }
            }
        } else {
            for (at, &row) in q.rows.iter().enumerate() {
                cancel.check().map_err(|_| "cancelled")?;
                add(at, row)?;
            }
        }
        self.source.validate().map_err(|_| "source_changed")?;
        Ok(ranges)
    }
}

/// Owned metadata for one bounded result page, independent of the index storage.
#[allow(
    clippy::large_enum_variant,
    reason = "The transport batch is capped at 128 rows and keeps physical rows inline to avoid one allocation per entry."
)]
pub enum QueryRow {
    /// Physical identity and metadata.
    Physical(xdzip_codec_api::Entry),
    /// Navigation identity without output authority.
    Directory(crate::navigation::Directory),
}
impl QueryRow {
    /// Escaped archive-relative display path.
    pub fn path(&self) -> &str {
        match self {
            Self::Physical(e) => &e.display_name,
            Self::Directory(d) => &d.path,
        }
    }
}
/// A complete identity and bounded slice of one worker-owned result.
pub struct QueryPage {
    /// Zero-based position of the requested physical entry in a newly sorted result.
    pub focus: Option<usize>,
    /// Stable across all batches of this query.
    pub key: QueryKey,
    /// Total presentation rows before transport slicing.
    pub total: usize,
    /// Borrowed rows, copied only when published across the native boundary.
    pub rows: Vec<QueryRow>,
}
/// Validated at the worker boundary, with a complete continuation identity.
pub struct QueryRequest<'a> {
    /// Session-local directory ID, or root.
    pub directory: &'a str,
    /// Archive-relative substring or metadata search.
    pub text: &'a str,
    /// Shared sort code.
    pub sort: u8,
    /// First row of this transport batch.
    pub offset: u64,
    /// Exact result identity for a continuation; None starts a new result.
    pub expected: Option<QueryKey>,
    /// Nonzero UI intent generation for a new result.
    pub generation: u64,
}
impl Archive {
    pub(crate) fn validate_directory_selectors(
        &self,
        selected: &[String],
        directory: &str,
    ) -> Result<(), &'static str> {
        if selected.iter().any(|id| id.starts_with('q'))
            && !self
                .cached_query
                .as_ref()
                .is_some_and(|query| query.directory == directory && query.text.is_empty())
        {
            return Err("stale_query");
        }
        Ok(())
    }

    /// Freeze logical ranges against the complete immutable query identity.
    /// Returned selectors retain the independent 100,000-item task limit.
    pub(crate) fn resolve_query_selectors(
        &self,
        selected: &[String],
        control: &Cancellation,
    ) -> Result<Vec<String>, &'static str> {
        let mut result = std::collections::BTreeSet::new();
        for selector in selected {
            control.check().map_err(|_| "cancelled")?;
            let Some(range) = selector.strip_prefix('q') else {
                result.insert(selector.clone());
                continue;
            };
            let mut fields = range.split(':');
            let identity = fields.next().ok_or("invalid_selection")?;
            let first = fields
                .next()
                .and_then(|n| n.parse::<usize>().ok())
                .ok_or("invalid_selection")?;
            let last = fields
                .next()
                .and_then(|n| n.parse::<usize>().ok())
                .ok_or("invalid_selection")?;
            if fields.next().is_some()
                || first > last
                || last - first >= xdzip_codec_api::MAX_ENTRIES
            {
                return Err("resource_limit");
            }
            let cache = self.cached_query.as_ref().ok_or("stale_query")?;
            if identity
                != format!(
                    "{}.{}.{}",
                    cache.key.query.get(),
                    cache.key.generation.get(),
                    cache.key.revision.get()
                )
            {
                return Err("stale_query");
            }
            let total = cache.disk.as_ref().map_or(cache.rows.len(), |q| q.total);
            if last >= total {
                return Err("invalid_selection");
            }
            let mut offset = first;
            while offset <= last {
                control.check().map_err(|_| "cancelled")?;
                if let Some(disk) = &cache.disk {
                    let page = disk.page(offset).map_err(|_| "resource_limit")?;
                    for token in page.into_iter().take(last - offset + 1) {
                        result.insert(
                            if let Some(at) = crate::disk_index::navigation_token(token) {
                                format!("d{}", at + 1)
                            } else {
                                token.to_string()
                            },
                        );
                        offset += 1;
                    }
                } else {
                    match cache.rows[offset] {
                        RowRef::Physical(at) => {
                            result.insert((at + 1).to_string());
                        }
                        RowRef::Directory(at) => {
                            result.insert(format!("d{}", at + 1));
                        }
                    }
                    offset += 1;
                }
                if result.len() > xdzip_codec_api::MAX_ENTRIES {
                    return Err("resource_limit");
                }
            }
        }
        Ok(result.into_iter().collect())
    }
    /// A missing expected identity starts a new result. Continuations supply its exact key.
    pub fn query_page(
        &mut self,
        request: QueryRequest<'_>,
        control: &Cancellation,
    ) -> Result<QueryPage, QueryError> {
        self.query_with_focus(request, 0, control)
    }

    pub(crate) fn query_with_focus(
        &mut self,
        request: QueryRequest<'_>,
        focus_entry: u64,
        control: &Cancellation,
    ) -> Result<QueryPage, QueryError> {
        let mut focus = None;
        let QueryRequest {
            directory,
            text,
            sort,
            offset,
            expected,
            generation,
        } = request;
        control.check()?;
        self.source.validate()?;
        if let Some(expected) = expected {
            let cache = self.cached_query.as_ref().ok_or(QueryError::Stale)?;
            if cache.key != expected
                || cache.directory != directory
                || cache.text != text
                || cache.sort != sort
            {
                return Err(QueryError::Stale);
            }
        } else {
            if offset != 0 {
                return Err(QueryError::Stale);
            }
            let generation =
                QueryGeneration::try_from(generation).map_err(|_| QueryError::Stale)?;
            if self
                .cached_query
                .as_ref()
                .is_some_and(|cache| generation <= cache.key.generation)
            {
                return Err(QueryError::Stale);
            }
            let id = self.next_query.checked_add(1).ok_or(ScanError::Limit)?;
            let key = QueryKey {
                query: QueryId::try_from(id).map_err(|_| ScanError::Limit)?,
                generation,
                ..self.key
            };
            let (rows, disk) = if let Some(index) = &self.disk {
                let prefix = self.index_prefix(directory)?;
                (
                    Vec::new(),
                    Some(index.query(
                        &prefix,
                        text,
                        sort,
                        self.directories.as_deref().unwrap_or_default(),
                        control,
                    )?),
                )
            } else {
                (
                    self.listing_rows(directory, text, sort, control)?
                        .into_iter()
                        .map(RowRef::from_row)
                        .collect(),
                    None,
                )
            };
            if focus_entry != 0 {
                // Resolve the exact physical token in the final order before replacing
                // the old result. Names can be identical, even in the same directory.
                if let Some(order) = &disk {
                    for offset in (0..order.total).step_by(128) {
                        control.check()?;
                        if let Some(at) =
                            order.page(offset)?.iter().position(|&id| id == focus_entry)
                        {
                            focus = Some(offset + at);
                            break;
                        }
                    }
                } else {
                    focus = rows.iter().position(
                        |row| matches!(row, RowRef::Physical(at) if *at as u64 + 1 == focus_entry),
                    );
                }
                if focus.is_none() {
                    return Err(QueryError::Stale);
                }
            }
            self.source.validate()?;
            control.check()?;
            self.cached_query = Some(QuerySnapshot {
                key,
                directory: directory.into(),
                text: text.into(),
                sort,
                rows,
                disk,
            });
            self.next_query = id;
        }
        let cache = self.cached_query.as_ref().expect("validated query");
        let request = PageRequest::new(cache.key, offset, 128).map_err(|_| ScanError::Limit)?;
        let total = cache.disk.as_ref().map_or(cache.rows.len(), |q| q.total);
        if offset > total as u64 {
            return Err(ScanError::Limit.into());
        }
        let mut rows = Vec::new();
        let mut bytes = 0;
        let mut comment_bytes = 0;
        let tokens = cache
            .disk
            .as_ref()
            .map(|q| q.page(offset as usize))
            .transpose()?;
        let mut candidates = if let Some(tokens) = tokens {
            tokens
                .into_iter()
                .map(|token| {
                    if let Some(at) = crate::disk_index::navigation_token(token) {
                        Ok(QueryRow::Directory(
                            self.directories
                                .as_ref()
                                .and_then(|d| d.get(at))
                                .ok_or(ScanError::Invalid)?
                                .clone(),
                        ))
                    } else {
                        Ok(QueryRow::Physical(
                            self.disk.as_ref().ok_or(ScanError::Invalid)?.get(token)?,
                        ))
                    }
                })
                .collect::<Result<Vec<_>, ScanError>>()?
        } else {
            cache
                .rows
                .iter()
                .skip(request.offset() as usize)
                .take(usize::from(request.limit()))
                .map(|row| match row.resolve(self) {
                    ListingRow::Physical(e) => QueryRow::Physical(e.clone()),
                    ListingRow::Directory(d) => QueryRow::Directory(d.clone()),
                })
                .collect()
        };
        // Fetch the candidate page in one isolated worker. The existing limit
        // below still bounds the comments emitted across the application bridge.
        let mut rar_ids = Vec::new();
        for row in &candidates {
            if let QueryRow::Physical(entry) = row
                && entry.format == xdzip_codec_api::Format::Rar
                && entry.details.comment_region.is_some()
            {
                rar_ids.push(entry.id.get());
            }
        }
        if !rar_ids.is_empty() {
            let mut source = self.source.fork()?;
            let codec = xdzip_codec_native::NativeCodec {
                format: xdzip_codec_api::Format::Rar,
            };
            let comments = codec.rar_comments(
                &mut source,
                control,
                &rar_ids,
                self.password
                    .as_ref()
                    .map(crate::extraction::Password::expose),
            )?;
            let mut comments = comments.into_iter();
            for row in &mut candidates {
                if let QueryRow::Physical(entry) = row
                    && entry.format == xdzip_codec_api::Format::Rar
                    && entry.details.comment_region.is_some()
                {
                    entry.details.comment = comments.next().ok_or(ScanError::Invalid)?;
                    entry.details.comment_utf8 = true;
                    entry.details.comment_region = None;
                }
            }
            if comments.next().is_some() {
                return Err(ScanError::Invalid.into());
            }
        }
        let mut comment_source = None;
        for mut row in candidates {
            control.check()?;
            if let QueryRow::Physical(entry) = &mut row
                && let Some(region) = entry.details.comment_region
            {
                if entry.format != xdzip_codec_api::Format::Egg {
                    return Err(ScanError::Invalid.into());
                }
                if comment_source.is_none() {
                    comment_source = Some(self.source.fork()?);
                }
                let source = comment_source.as_mut().expect("initialized comment source");
                let (comment, truncated) = xdzip_codec_egg::read_comment(source, control, region)?;
                entry.details.comment = comment;
                entry.details.comment_utf8 = true;
                entry.details.comment_truncated = truncated;
            }
            let next = bytes + row.path().len();
            let next_comments = comment_bytes
                + match &row {
                    QueryRow::Physical(entry) => entry.details.comment.len(),
                    QueryRow::Directory(_) => 0,
                };
            if !rows.is_empty()
                && (next > MAX_BATCH_NAME_BYTES || next_comments > MAX_BATCH_COMMENT_BYTES)
            {
                break;
            }
            if next > MAX_BATCH_NAME_BYTES || next_comments > MAX_BATCH_COMMENT_BYTES {
                return Err(ScanError::Limit.into());
            }
            bytes = next;
            comment_bytes = next_comments;
            rows.push(row);
        }
        self.source.validate()?;
        Ok(QueryPage {
            focus,
            key: cache.key,
            total,
            rows,
        })
    }
}

#[cfg(test)]
#[path = "../../../tests/support/zip64.rs"]
mod zip64_fixture;
#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};
    #[test]
    fn logical_selection_freezes_query_identity_and_resolves_sorted_rows() {
        let (_owned, path) = owned(&zip64_fixture::archive(1200));
        let control = Cancellation::default();
        let mut archive = Archive::open(&path, &control).unwrap();
        let page = archive
            .query_page(
                QueryRequest {
                    directory: "",
                    text: "",
                    sort: 2,
                    offset: 0,
                    expected: None,
                    generation: 1,
                },
                &control,
            )
            .unwrap();
        let identity = format!(
            "{}.{}.{}",
            page.key.query.get(),
            page.key.generation.get(),
            page.key.revision.get()
        );
        let selected = format!("q{identity}:127:129");
        let mut memory = Selections::default();
        memory
            .remember(&archive, std::slice::from_ref(&selected), &control)
            .unwrap();
        assert_eq!(memory.restore(&archive, &control).unwrap(), [127, 129]);
        assert_eq!(
            archive
                .matching_ranges(Some("type:file"), &Default::default(), &control)
                .unwrap(),
            [0, 1199]
        );
        assert_eq!(
            archive
                .resolve_query_selectors(std::slice::from_ref(&selected), &control)
                .unwrap(),
            ["1071", "1072", "1073"]
        );
        archive
            .query_page(
                QueryRequest {
                    directory: "",
                    text: "1199",
                    sort: 0,
                    offset: 0,
                    expected: None,
                    generation: 2,
                },
                &control,
            )
            .unwrap();
        assert_eq!(
            archive.resolve_query_selectors(&[selected], &control),
            Err("stale_query")
        );
    }
    struct Owned(PathBuf);
    impl Drop for Owned {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn owned(bytes: &[u8]) -> (Owned, PathBuf) {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let serial = NEXT.fetch_add(1, Ordering::Relaxed);
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "xdzip-m2-query-{}-{nonce}-{serial}",
            std::process::id()
        ));
        std::fs::create_dir(&root).unwrap();
        let path = root.join("archive.zip");
        std::fs::write(&path, bytes).unwrap();
        (Owned(root), path)
    }
    #[test]
    fn escaped_names_split_batches_by_bytes_without_dropping_records() {
        let names = vec!["\u{1}".repeat(4000); 4];
        let (_owned, path) = owned(&zip64_fixture::archive_names(&names));
        let control = Cancellation::default();
        let mut archive = Archive::open(&path, &control).unwrap();
        let request = |offset, expected| QueryRequest {
            directory: "",
            text: "",
            sort: 0,
            offset,
            expected,
            generation: 1,
        };
        let first = archive.query_page(request(0, None), &control).unwrap();
        assert_eq!(first.total, 4);
        assert_eq!(first.rows.len(), 3);
        let key = first.key;
        assert!(
            first.rows.iter().map(|row| row.path().len()).sum::<usize>() <= MAX_BATCH_NAME_BYTES
        );
        let last = archive.query_page(request(3, Some(key)), &control).unwrap();
        assert_eq!(last.rows.len(), 1);
        assert_eq!(last.total, 4);
    }
    #[test]
    fn comments_split_batches_without_losing_physical_rows() {
        let (_owned, path) = owned(&zip64_fixture::archive(20));
        let control = Cancellation::default();
        let mut archive = Archive::open(&path, &control).unwrap();
        for entry in std::sync::Arc::make_mut(&mut archive.rows) {
            entry.details.comment = vec![b'x'; u16::MAX as usize];
        }
        let request = |offset, expected| QueryRequest {
            directory: "",
            text: "",
            sort: 0,
            offset,
            expected,
            generation: 1,
        };
        let first = archive.query_page(request(0, None), &control).unwrap();
        assert_eq!(first.rows.len(), 16);
        assert_eq!(first.total, 20);
        let last = archive
            .query_page(request(16, Some(first.key)), &control)
            .unwrap();
        assert_eq!(last.rows.len(), 4);
        assert_eq!(last.total, 20);
    }
    #[test]
    fn hundred_thousand_rows_share_one_order_and_reject_each_stale_key() {
        let mut bytes = zip64_fixture::archive(100_001);
        let comment = b"indexed ZIP64 comment";
        let len = bytes.len();
        bytes[len - 2..].copy_from_slice(&(comment.len() as u16).to_le_bytes());
        bytes.extend(comment);
        let (_owned, path) = owned(&bytes);
        let control = Cancellation::default();
        let mut archive = Archive::open(&path, &control).unwrap();
        assert!(archive.index_disk_bytes() > 0);
        let note = archive.archive_comment(&control).unwrap();
        assert_eq!(note.text.as_bytes(), comment);
        assert!(!note.editable);
        let request = |offset, expected, generation, text| QueryRequest {
            directory: "",
            text,
            sort: 2,
            offset,
            expected,
            generation,
        };
        let page = archive
            .query_page(request(0, None, 1, ""), &control)
            .unwrap();
        assert_eq!(page.total, 100_001);
        assert_eq!(page.rows[0].path(), "item-100000.txt");
        let key = page.key;
        let mut received = page.rows.len();
        while received < 100_001 {
            let page = archive
                .query_page(request(received as u64, Some(key), 1, ""), &control)
                .unwrap();
            assert_eq!(page.key, key);
            received += page.rows.len();
        }
        assert_eq!(archive.next_query, 1);
        assert_eq!(received, 100_001);
        let mut stale = [key; 4];
        stale[0].session = (key.session.get() + 1).try_into().unwrap();
        stale[1].query = 2.try_into().unwrap();
        stale[2].generation = 2.try_into().unwrap();
        stale[3].revision = 2.try_into().unwrap();
        for key in stale {
            assert!(matches!(
                archive.query_page(request(128, Some(key), 1, ""), &control),
                Err(QueryError::Stale)
            ));
        }
        let latest = archive
            .query_page(request(0, None, 2, "099999"), &control)
            .unwrap();
        assert_eq!(latest.total, 1);
        assert_ne!(latest.key, key);
        let filter = "item-09*.txt ext:txt,png -item-099999.txt";
        let filtered = archive
            .query_with_focus(request(0, None, 3, filter), 90001, &control)
            .unwrap();
        assert_eq!(filtered.total, 9999);
        assert_eq!(filtered.focus, Some(9998));
        let saved = filtered.key;
        let last = archive
            .query_page(request(9998, Some(saved), 3, filter), &control)
            .unwrap();
        assert_eq!(last.rows[0].path(), "item-090000.txt");
        let all = format!(
            "q{}.{}.{}:0:9998",
            saved.query.get(),
            saved.generation.get(),
            saved.revision.get()
        );
        let ids = archive.resolve_query_selectors(&[all], &control).unwrap();
        assert_eq!(ids.len(), 9999);
        assert!(ids.iter().any(|id| id == "90001"));
        assert!(!ids.iter().any(|id| id == "100000"));
        let stopped = Cancellation::default();
        stopped.cancel();
        assert!(matches!(
            archive.query_page(request(0, None, 4, "*.txt"), &stopped),
            Err(QueryError::Scan(ScanError::Cancelled))
        ));
        assert_eq!(
            archive
                .query_page(request(0, Some(saved), 3, filter), &control)
                .unwrap()
                .total,
            9999
        );
        assert!(matches!(
            archive.query_page(request(128, Some(key), 1, ""), &control),
            Err(QueryError::Stale)
        ));
    }
    #[test]
    fn source_modified_or_replaced_never_returns_cached_rows() {
        let bytes = zip64_fixture::archive(2);
        let (_owned, path) = owned(&bytes);
        let control = Cancellation::default();
        let mut archive = Archive::open(&path, &control).unwrap();
        let request = |expected, generation| QueryRequest {
            directory: "",
            text: "",
            sort: 0,
            offset: 0,
            expected,
            generation,
        };
        let key = archive.query_page(request(None, 1), &control).unwrap().key;
        std::fs::write(&path, b"changed").unwrap();
        assert!(matches!(
            archive.query_page(request(Some(key), 1), &control),
            Err(QueryError::Scan(ScanError::SourceChanged))
        ));
        assert!(matches!(
            archive.preflight(&[1.try_into().unwrap()], &control),
            Err(ScanError::SourceChanged)
        ));
        std::fs::write(&path, &bytes).unwrap();
        let mut archive = Archive::open(&path, &control).unwrap();
        let key = archive.query_page(request(None, 1), &control).unwrap().key;
        let old = path.with_extension("old");
        std::fs::rename(&path, &old).unwrap();
        std::fs::write(&path, &bytes).unwrap();
        {
            let modified = std::fs::metadata(&old).unwrap().modified().unwrap();
            std::fs::File::options()
                .write(true)
                .open(&path)
                .unwrap()
                .set_times(std::fs::FileTimes::new().set_modified(modified))
                .unwrap();
        }
        assert!(matches!(
            archive.query_page(request(Some(key), 1), &control),
            Err(QueryError::Scan(ScanError::SourceChanged))
        ));
    }
}
