//! Permit edits only after reproducing the entire XDZip data-image layout.
//! Never use an offset supplied by the image to decide which bytes to retain.
use super::*;
use std::cell::RefCell;
use std::io::{self, SeekFrom};
use xdzip_codec_api::encode::{RewriteCodec, RewriteInput, RewriteOutput};
use xdzip_codec_api::{Entry, ReadSource, ScanError};

/// Validated source extents in the isolated reader's ordinal order.
pub struct IsoLayout {
    entries: Vec<EncodeEntry>,
    offsets: Vec<u64>,
}

fn read_at(source: &mut dyn ReadSource, offset: u64, data: &mut [u8]) -> Result<(), ScanError> {
    source
        .seek(SeekFrom::Start(offset))
        .and_then(|_| source.read_exact(data))
        .map_err(|_| ScanError::Io)
}

// Directory timestamps in worker records have DOS precision. Recover the
// exact UTC second from the primary record and require a lossless round trip.
fn utc(raw: [u8; 7]) -> Option<i64> {
    let mut lo = 0;
    let mut hi = 4_102_444_799;
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if timestamp(mid) < raw {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    (timestamp(lo) == raw).then_some(lo)
}

impl IsoLayout {
    /// Validate the canonical data profile, including unused sectors, primary
    /// aliases, Joliet identifiers, both path tables and every file's padding.
    /// A different valid layout stays readable but has no rewrite authority.
    pub fn inspect(
        source: &mut dyn ReadSource,
        rows: &[Entry],
        cancel: &Cancellation,
    ) -> Result<Option<Self>, ScanError> {
        cancel.check()?;
        let len = source.seek(SeekFrom::End(0)).map_err(|_| ScanError::Io)?;
        if len > IMAGE
            || rows.len() > 100_000
            || rows.iter().map(|r| r.name_bytes().len()).sum::<usize>() > (4 << 20) + rows.len()
        {
            return Ok(None);
        }
        let mut entries = Vec::with_capacity(rows.len());
        for row in rows {
            if row.link
                || row.warning
                || row.encrypted
                || row.details.sparse
                || row.details.hard_link_target.is_some()
            {
                return Ok(None);
            }
            let Ok(name) = std::str::from_utf8(row.name_bytes()) else {
                return Ok(None);
            };
            entries.push(EncodeEntry {
                name: name.trim_end_matches('/').into(),
                directory: row.directory,
                size: row.size,
                modified_unix: 0,
            });
        }
        let mut plan = match Plan::new(&entries, cancel) {
            Ok(p) => p,
            Err(EncodeError::Cancelled) => return Err(ScanError::Cancelled),
            Err(_) => return Ok(None),
        };
        if u64::from(plan.total_blocks) * SECTOR as u64 != len {
            return Ok(None);
        }
        let mut offsets = vec![0; rows.len()];
        for &dir in &plan.dirs[0] {
            cancel.check()?;
            let parent = &plan.nodes[dir];
            let mut data = vec![0; parent.length[0] as usize];
            read_at(
                source,
                u64::from(parent.block[0]) * SECTOR as u64,
                &mut data,
            )?;
            let mut children = parent.children.clone();
            children.sort_by(|&a, &b| plan.nodes[a].alias.cmp(&plan.nodes[b].alias));
            let mut pos = 68usize; // two 34-byte self and parent records
            for child in children {
                let node = &mut plan.nodes[child];
                let width = record(node, 0, &node.alias).len();
                if pos % SECTOR + width > SECTOR {
                    pos = pos.next_multiple_of(SECTOR);
                }
                let mut raw = [0; 7];
                raw.copy_from_slice(&data[pos + 18..pos + 25]);
                let Some(time) = utc(raw) else {
                    return Ok(None);
                };
                let index = node.input.ok_or(ScanError::Invalid)?;
                entries[index].modified_unix = time;
                node.time = raw;
                offsets[index] = u64::from(node.block[0]) * SECTOR as u64;
                pos += width;
            }
        }
        let meta = plan.metadata(cancel).map_err(|_| ScanError::Cancelled)?;
        let mut buffer = vec![0; 128 << 10];
        for (i, chunk) in meta.chunks(buffer.len()).enumerate() {
            cancel.check()?;
            let offset = (i * buffer.len()) as u64;
            let part = &mut buffer[..chunk.len()];
            read_at(source, offset, part)?;
            if part != chunk {
                return Ok(None);
            }
        }
        for (e, &offset) in entries.iter().zip(&offsets) {
            cancel.check()?;
            let pad = (SECTOR - e.size as usize % SECTOR) % SECTOR;
            if pad != 0 {
                read_at(source, offset + e.size, &mut buffer[..pad])?;
                if buffer[..pad].iter().any(|b| *b != 0) {
                    return Ok(None);
                }
            }
        }
        Ok(Some(Self { entries, offsets }))
    }

    /// Independently compare a staged record with its original extent.
    pub fn original<'a>(
        &self,
        source: &'a mut dyn ReadSource,
        index: usize,
    ) -> Result<Box<dyn Read + 'a>, EncodeError> {
        let offset = *self.offsets.get(index).ok_or(EncodeError::Invalid)?;
        source
            .seek(SeekFrom::Start(offset))
            .map_err(|_| EncodeError::Source)?;
        Ok(Box::new(source.take(self.entries[index].size)))
    }
}

struct Selection<'a> {
    entries: Vec<EncodeEntry>,
    retained: Vec<usize>,
    layout: &'a IsoLayout,
    source: RefCell<&'a mut dyn ReadSource>,
    additions: &'a dyn EncodeInput,
}
struct ExtentReader<'a, 'b> {
    source: &'a RefCell<&'b mut dyn ReadSource>,
    at: u64,
    remaining: u64,
}
impl Read for ExtentReader<'_, '_> {
    fn read(&mut self, data: &mut [u8]) -> io::Result<usize> {
        if self.remaining == 0 {
            return Ok(0);
        }
        let mut source = self.source.borrow_mut();
        source.seek(SeekFrom::Start(self.at))?;
        let limit = data.len().min(self.remaining as usize);
        let count = source.read(&mut data[..limit])?;
        self.at += count as u64;
        self.remaining -= count as u64;
        Ok(count)
    }
}
impl EncodeInput for Selection<'_> {
    fn entries(&self) -> &[EncodeEntry] {
        &self.entries
    }
    fn open(&self, index: usize) -> Result<Box<dyn Read + '_>, EncodeError> {
        if let Some(&old) = self.retained.get(index) {
            Ok(Box::new(ExtentReader {
                source: &self.source,
                at: self.layout.offsets[old],
                remaining: self.entries[index].size,
            }))
        } else {
            self.additions.open(index - self.retained.len())
        }
    }
}

impl RewriteCodec for IsoLayout {
    fn rewrite(
        &self,
        original: &mut dyn ReadSource,
        input: RewriteInput<'_>,
        output: &mut dyn RewriteOutput,
        cancel: &Cancellation,
        progress: &mut dyn FnMut(EncodeProgress<'_>),
    ) -> Result<(), EncodeError> {
        if input.keep.len() != self.entries.len() || input.renames.len() != self.entries.len() {
            return invalid();
        }
        let mut files = Selection {
            entries: vec![],
            retained: vec![],
            layout: self,
            source: RefCell::new(original),
            additions: input.additions,
        };
        for (i, entry) in self.entries.iter().enumerate() {
            checked(cancel)?;
            if input.keep[i] {
                let mut e = entry.clone();
                if let Some(name) = &input.renames[i] {
                    e.name = name.trim_end_matches('/').to_owned();
                }
                files.entries.push(e);
                files.retained.push(i);
            }
        }
        files.entries.extend_from_slice(input.additions.entries());
        encode(&files, output, input.settings, cancel, progress)
    }
}
