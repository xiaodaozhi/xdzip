//! Bounded, read-only Microsoft Compound File (CFB) metadata and stream access.
//!
//! MSI files use CFB as their outer container. This codec exposes storage and
//! stream names and can copy raw stream bytes, while deliberately interpreting
//! no MSI tables, transforms, scripts, custom actions, or embedded executables.

//! Version 3 uses 512-byte sectors and 32-bit stream sizes. Version 4 uses
//! 4096-byte sectors and 64-bit sizes. Directory entries retain in-order sibling
//! and storage-child order under the caller's entry and name limits.

use std::collections::HashSet;
use std::io::{ErrorKind, SeekFrom};

use xdzip_codec_api::encode::{
    CreationCodec, EncodeError, EncodeInput, EncodeOutput, EncodeProgress, EncodeSettings,
    RewriteCodec, RewriteInput, RewriteOutput,
};
use xdzip_codec_api::names::{self, NameEncoding};
use xdzip_codec_api::payload::{DecodeError, DecodedSink, PayloadCodec, PayloadReader};
use xdzip_codec_api::{
    Cancellation, Entry, Format, MetadataCodec, ReadSource, ScanError, ScanLimits,
};
use xdzip_domain::identity::EntryId;

const SIGNATURE: [u8; 8] = [0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1];
const FREESECT: u32 = 0xffff_ffff;
const ENDOFCHAIN: u32 = 0xffff_fffe;
const FATSECT: u32 = 0xffff_fffd;
const DIFSECT: u32 = 0xffff_fffc;
const NOSTREAM: u32 = FREESECT;
const MAXREGSECT: u32 = 0xffff_fffa;
const MINI_STREAM_CUTOFF: u64 = 4096;
const MINI_SECTOR_SIZE: usize = 64;
const METADATA_LIMIT: u64 = 64 * 1024 * 1024;
const PAYLOAD_LIMIT: u64 = 512 * 1024 * 1024;

/// Read-only CFB codec. MSI execution and mutation are intentionally absent.
pub struct CfbCodec;

#[derive(Clone)]
struct Locator {
    size: u64,
    mini: bool,
    sectors: Vec<u32>,
}

#[derive(Clone)]
struct Record {
    entry: Entry,
    locator: Option<Locator>,
}

struct Parsed {
    rows: Vec<Entry>,
    records: Vec<Record>,
    mini_stream: Vec<u8>,
    sector_size: usize,
    sector_base: usize,
}

#[derive(Clone)]
struct DirEntry {
    kind: u8,
    name: String,
    name_warning: bool,
    left: u32,
    right: u32,
    child: u32,
    start_sector: u32,
    size: u64,
}

impl CfbCodec {
    /// Confirm the CFB signature without trusting a filename extension.
    pub fn candidate(
        source: &mut dyn ReadSource,
        control: &Cancellation,
    ) -> Result<bool, ScanError> {
        control.check()?;
        source.seek(SeekFrom::Start(0)).map_err(|_| ScanError::Io)?;
        let mut signature = [0u8; 8];
        let result = match source.read_exact(&mut signature) {
            Ok(()) => Ok(signature == SIGNATURE),
            Err(error) if error.kind() == ErrorKind::UnexpectedEof => Ok(false),
            Err(error) => Err(ScanError::from_source_error(&error)),
        };
        source.seek(SeekFrom::Start(0)).map_err(|_| ScanError::Io)?;
        result
    }
}

impl MetadataCodec for CfbCodec {
    fn scan(
        &self,
        source: &mut dyn ReadSource,
        control: &Cancellation,
        limits: ScanLimits,
    ) -> Result<Vec<Entry>, ScanError> {
        parse(
            &read_source(source, control, limits.read_bytes.min(METADATA_LIMIT))?,
            control,
            limits,
        )
        .map(|parsed| parsed.rows)
    }
}

impl PayloadCodec for CfbCodec {
    fn open_payload<'a>(
        &self,
        source: &'a mut dyn ReadSource,
        snapshot: &[Entry],
        control: &'a Cancellation,
    ) -> Result<Box<dyn PayloadReader + 'a>, DecodeError> {
        let bytes = read_source(source, control, PAYLOAD_LIMIT).map_err(decode_error)?;
        let parsed = parse(&bytes, control, ScanLimits::default()).map_err(decode_error)?;
        if parsed.rows != snapshot {
            return Err(DecodeError::Integrity);
        }
        Ok(Box::new(Payload {
            bytes,
            parsed,
            failure: None,
        }))
    }
}

impl CreationCodec for CfbCodec {
    fn encode(
        &self,
        _input: &dyn EncodeInput,
        _output: &mut dyn EncodeOutput,
        _settings: EncodeSettings<'_>,
        _cancel: &Cancellation,
        _progress: &mut dyn FnMut(EncodeProgress<'_>),
    ) -> Result<(), EncodeError> {
        Err(EncodeError::Unsupported)
    }
}

impl RewriteCodec for CfbCodec {
    fn rewrite(
        &self,
        _original: &mut dyn ReadSource,
        _input: RewriteInput<'_>,
        _output: &mut dyn RewriteOutput,
        _cancel: &Cancellation,
        _progress: &mut dyn FnMut(EncodeProgress<'_>),
    ) -> Result<(), EncodeError> {
        Err(EncodeError::Unsupported)
    }
}

struct Payload {
    bytes: Vec<u8>,
    parsed: Parsed,
    failure: Option<DecodeError>,
}

impl PayloadReader for Payload {
    fn decode(
        &mut self,
        entry: &Entry,
        sink: &mut dyn DecodedSink,
        control: &Cancellation,
    ) -> Result<(), DecodeError> {
        if let Some(error) = self.failure {
            return Err(error);
        }
        let result = (|| {
            control.check().map_err(decode_error)?;
            let index = entry
                .id
                .get()
                .checked_sub(1)
                .and_then(|value| usize::try_from(value).ok())
                .ok_or(DecodeError::Integrity)?;
            let record = self
                .parsed
                .records
                .get(index)
                .ok_or(DecodeError::Integrity)?;
            if &record.entry != entry {
                return Err(DecodeError::Integrity);
            }
            if !entry.payload_supported() {
                return Err(DecodeError::Unsupported);
            }
            // An admitted storage is an explicit directory with no stream.
            // Its record and storage tree were already verified on opening.
            if entry.directory && entry.size == 0 && record.locator.is_none() {
                return Ok(());
            }
            let locator = record.locator.as_ref().ok_or(DecodeError::Integrity)?;
            let mut remaining = locator.size;
            for &sector in &locator.sectors {
                control.check().map_err(decode_error)?;
                if remaining == 0 {
                    break;
                }
                let (offset, width) = if locator.mini {
                    let offset = usize::try_from(sector)
                        .ok()
                        .and_then(|value| value.checked_mul(MINI_SECTOR_SIZE))
                        .ok_or(DecodeError::Integrity)?;
                    (offset, MINI_SECTOR_SIZE)
                } else {
                    let offset = sector_offset(
                        sector,
                        self.parsed.sector_size,
                        self.parsed.sector_base,
                        self.bytes.len(),
                    )
                    .map_err(|_| DecodeError::Integrity)?;
                    (offset, self.parsed.sector_size)
                };
                let data = if locator.mini {
                    self.parsed.mini_stream.get(offset..offset + width)
                } else {
                    self.bytes.get(offset..offset + width)
                }
                .ok_or(DecodeError::Integrity)?;
                let take = remaining.min(data.len() as u64) as usize;
                sink.write_chunk(&data[..take])?;
                remaining -= take as u64;
            }
            if remaining != 0 {
                return Err(DecodeError::Integrity);
            }
            Ok(())
        })();
        if let Err(error) = result {
            self.failure = Some(error);
        }
        result
    }
}

fn decode_error(error: ScanError) -> DecodeError {
    match error {
        ScanError::Io | ScanError::SourceChanged => DecodeError::SourceIo,
        ScanError::Limit => DecodeError::Limit,
        ScanError::Cancelled => DecodeError::Cancelled,
        ScanError::Unsupported => DecodeError::Unsupported,
        _ => DecodeError::Integrity,
    }
}

fn read_source(
    source: &mut dyn ReadSource,
    control: &Cancellation,
    limit: u64,
) -> Result<Vec<u8>, ScanError> {
    let length = source.seek(SeekFrom::End(0)).map_err(|_| ScanError::Io)?;
    if length < 512 {
        return Err(ScanError::Invalid);
    }
    if length > limit {
        return Err(ScanError::Limit);
    }
    source.seek(SeekFrom::Start(0)).map_err(|_| ScanError::Io)?;
    let capacity = usize::try_from(length).map_err(|_| ScanError::Limit)?;
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(capacity)
        .map_err(|_| ScanError::Limit)?;
    bytes.resize(capacity, 0);
    let mut offset = 0usize;
    while offset != capacity {
        control.check()?;
        let read = match source.read(&mut bytes[offset..]) {
            Ok(read) => read,
            Err(error) if error.kind() == ErrorKind::Interrupted && error.get_ref().is_none() => {
                continue;
            }
            Err(error) => return Err(ScanError::from_source_error(&error)),
        };
        if read == 0 {
            return Err(ScanError::Invalid);
        }
        offset = offset.checked_add(read).ok_or(ScanError::Limit)?;
    }
    source.seek(SeekFrom::Start(0)).map_err(|_| ScanError::Io)?;
    Ok(bytes)
}

fn parse(bytes: &[u8], control: &Cancellation, limits: ScanLimits) -> Result<Parsed, ScanError> {
    if bytes.get(..8) != Some(&SIGNATURE) {
        return Err(ScanError::Invalid);
    }
    let major = read_u16(bytes, 26)?;
    let sector_shift = read_u16(bytes, 30)?;
    let mini_sector_shift = read_u16(bytes, 32)?;
    if !matches!((major, sector_shift), (3, 9) | (4, 12)) || mini_sector_shift != 6 {
        return Err(ScanError::Unsupported);
    }
    if read_u16(bytes, 28)? != 0xfffe {
        return Err(ScanError::Invalid);
    }
    let sector_size = 1usize << sector_shift;
    let sector_base = if sector_size == 4096 { 4096 } else { 512 };
    if bytes.len() < sector_base || !(bytes.len() - sector_base).is_multiple_of(sector_size) {
        return Err(ScanError::Invalid);
    }
    let sector_count = (bytes.len() - sector_base) / sector_size;
    if sector_count == 0 || sector_count > usize::try_from(MAXREGSECT).unwrap_or(usize::MAX) {
        return Err(ScanError::Limit);
    }
    let num_fat = usize::try_from(read_u32(bytes, 44)?).map_err(|_| ScanError::Limit)?;
    let first_dir = read_u32(bytes, 48)?;
    let mini_cutoff = read_u32(bytes, 56)? as u64;
    if mini_cutoff != MINI_STREAM_CUTOFF {
        return Err(ScanError::Unsupported);
    }
    let first_mini_fat = read_u32(bytes, 60)?;
    let num_mini_fat = usize::try_from(read_u32(bytes, 64)?).map_err(|_| ScanError::Limit)?;
    let first_difat = read_u32(bytes, 68)?;
    let num_difat = usize::try_from(read_u32(bytes, 72)?).map_err(|_| ScanError::Limit)?;
    if num_fat == 0
        || num_fat
            .checked_add(num_difat)
            .is_none_or(|n| n > sector_count)
        || num_fat < sector_count.div_ceil(sector_size / 4)
    {
        return Err(ScanError::Invalid);
    }
    let mut fat_sectors = Vec::new();
    let mut metadata = HashSet::new();
    let mut add_fat = |id: u32, metadata: &mut HashSet<u32>| -> Result<(), ScanError> {
        if id != FREESECT {
            if id as usize >= sector_count || fat_sectors.len() == num_fat || !metadata.insert(id) {
                return Err(ScanError::Invalid);
            }
            fat_sectors.push(id);
        }
        Ok(())
    };
    for slot in 0..109usize {
        add_fat(read_u32(bytes, 76 + slot * 4)?, &mut metadata)?;
    }
    let mut current = first_difat;
    let mut difat_sectors = Vec::new();
    for _ in 0..num_difat {
        control.check()?;
        if !metadata.insert(current) {
            return Err(ScanError::Invalid);
        }
        difat_sectors.push(current);
        let sector = read_sector(bytes, current, sector_size, sector_base)?;
        for slot in 0..sector_size / 4 - 1 {
            add_fat(read_u32(sector, slot * 4)?, &mut metadata)?;
        }
        current = read_u32(sector, sector_size - 4)?;
    }
    if fat_sectors.len() != num_fat
        || (current != ENDOFCHAIN && !(num_difat == 0 && current == FREESECT))
    {
        return Err(ScanError::Invalid);
    }
    let mut fat = Vec::new();
    fat.try_reserve_exact(
        num_fat
            .checked_mul(sector_size / 4)
            .ok_or(ScanError::Limit)?,
    )
    .map_err(|_| ScanError::Limit)?;
    for &sector in &fat_sectors {
        let data = read_sector(bytes, sector, sector_size, sector_base)?;
        for slot in 0..sector_size / 4 {
            fat.push(read_u32(data, slot * 4)?);
        }
    }
    if fat_sectors.iter().any(|&id| fat[id as usize] != FATSECT)
        || difat_sectors.iter().any(|&id| fat[id as usize] != DIFSECT)
    {
        return Err(ScanError::Invalid);
    }
    let dir_chain = collect_chain(first_dir, &fat, sector_count)?;
    if dir_chain.is_empty() || dir_chain.len() > limits.entries.saturating_mul(4).max(1024) {
        return Err(ScanError::Limit);
    }
    let directory = chain_bytes(bytes, &dir_chain, sector_size, sector_base)?;
    if directory.len() % 128 != 0 {
        return Err(ScanError::Invalid);
    }
    let mut entries = Vec::new();
    let (directory_chunks, directory_remainder) = directory.as_chunks::<128>();
    if !directory_remainder.is_empty() {
        return Err(ScanError::Invalid);
    }
    for chunk in directory_chunks {
        control.check()?;
        if let Some(entry) = parse_dir_entry(chunk, major)? {
            entries.push(entry);
        } else {
            entries.push(DirEntry {
                kind: 0,
                name: String::new(),
                name_warning: false,
                left: NOSTREAM,
                right: NOSTREAM,
                child: NOSTREAM,
                start_sector: ENDOFCHAIN,
                size: 0,
            });
        }
    }
    if entries.first().map(|entry| entry.kind) != Some(5) {
        return Err(ScanError::Invalid);
    }
    let mini_fat = if num_mini_fat == 0 {
        if first_mini_fat != ENDOFCHAIN {
            return Err(ScanError::Invalid);
        }
        Vec::new()
    } else {
        let chain = collect_chain(first_mini_fat, &fat, sector_count)?;
        if chain.len() < num_mini_fat {
            return Err(ScanError::Invalid);
        }
        let data = chain_bytes(bytes, &chain[..num_mini_fat], sector_size, sector_base)?;
        let (chunks, remainder) = data.as_chunks::<4>();
        if !remainder.is_empty() {
            return Err(ScanError::Invalid);
        }
        chunks
            .iter()
            .map(|chunk| read_u32(chunk, 0))
            .collect::<Result<Vec<_>, _>>()?
    };
    let root = &entries[0];
    let mini_stream = if root.size == 0 {
        if root.start_sector != ENDOFCHAIN {
            return Err(ScanError::Invalid);
        }
        Vec::new()
    } else {
        let needed = sectors_for(root.size, sector_size)?;
        let chain = collect_chain(root.start_sector, &fat, sector_count)?;
        if chain.len() < needed {
            return Err(ScanError::Invalid);
        }
        let mut data = chain_bytes(bytes, &chain[..needed], sector_size, sector_base)?;
        data.truncate(usize::try_from(root.size).map_err(|_| ScanError::Limit)?);
        data
    };
    let mut records = Vec::new();
    records
        .try_reserve(entries.len().min(limits.entries))
        .map_err(|_| ScanError::Limit)?;
    let mut visited = vec![false; entries.len()];
    walk_tree(
        entries[0].child,
        &entries,
        &fat,
        &mini_fat,
        &mini_stream,
        bytes,
        sector_size,
        &mut visited,
        &mut records,
        control,
        limits,
        sector_base,
    )?;
    let rows = records.iter().map(|record| record.entry.clone()).collect();
    Ok(Parsed {
        rows,
        records,
        mini_stream,
        sector_size,
        sector_base,
    })
}

#[allow(clippy::too_many_arguments)]
fn walk_tree(
    node: u32,
    entries: &[DirEntry],
    fat: &[u32],
    mini_fat: &[u32],
    mini_stream: &[u8],
    bytes: &[u8],
    sector_size: usize,
    visited: &mut [bool],
    records: &mut Vec<Record>,
    control: &Cancellation,
    limits: ScanLimits,
    sector_base: usize,
) -> Result<(), ScanError> {
    // Keep in-order sibling traversal and child paths without consuming the call stack.
    enum Action {
        Visit(u32),
        Emit(usize),
        RestorePath(usize),
    }
    let mut pending = vec![Action::Visit(node)];
    let mut path = String::new();
    let mut remaining_entries = limits.entries;
    let mut raw_names = 0usize;
    let mut display_names = 0usize;
    while let Some(action) = pending.pop() {
        control.check()?;
        let index = match action {
            Action::Visit(NOSTREAM) => continue,
            Action::Visit(node) => {
                let index = node as usize;
                let entry = entries.get(index).ok_or(ScanError::Invalid)?;
                if !matches!(entry.kind, 1 | 2) || visited[index] {
                    return Err(ScanError::Invalid);
                }
                remaining_entries = remaining_entries.checked_sub(1).ok_or(ScanError::Limit)?;
                visited[index] = true;
                pending.push(Action::Visit(entry.right));
                pending.push(Action::Emit(index));
                pending.push(Action::Visit(entry.left));
                continue;
            }
            Action::RestorePath(length) => {
                path.truncate(length);
                continue;
            }
            Action::Emit(index) => index,
        };
        let entry = &entries[index];
        let parent_len = path.len();
        if parent_len != 0 {
            path.push('/');
        }
        path.push_str(&entry.name);
        let full_name_len = path.len() + usize::from(entry.kind == 1);
        raw_names = raw_names
            .checked_add(full_name_len)
            .ok_or(ScanError::Limit)?;
        if full_name_len > limits.name_bytes || raw_names > limits.total_name_bytes {
            return Err(ScanError::Limit);
        }
        if entry.kind == 1 {
            path.push('/');
        }
        let warning = entry.name_warning || names::suspicious(&path, entry.kind == 1);
        let id = EntryId::try_from(records.len() as u64 + 1).map_err(|_| ScanError::Limit)?;
        let row = Entry {
            details: Default::default(),
            format: Format::Compound,
            id,
            raw_name: path.as_bytes().to_vec(),
            decoded_name: None,
            name_encoding: NameEncoding::Utf8,
            display_name: names::display(&path),
            directory: entry.kind == 1,
            link: false,
            unix_mode: 0,
            size: entry.size,
            size_known: true,
            packed_size: entry.size,
            method: 0,
            modified_dos: 0,
            encrypted: false,
            password_supported: false,
            warning,
        };
        display_names = display_names
            .checked_add(row.display_name.len())
            .ok_or(ScanError::Limit)?;
        if display_names > limits.display_name_bytes {
            return Err(ScanError::Limit);
        }
        let locator = if entry.kind == 2 {
            Some(locator(
                entry,
                fat,
                mini_fat,
                mini_stream,
                bytes,
                sector_size,
                sector_base,
            )?)
        } else {
            None
        };
        records.push(Record {
            entry: row,
            locator,
        });
        if entry.kind == 1 {
            path.pop();
            pending.push(Action::RestorePath(parent_len));
            pending.push(Action::Visit(entry.child));
        } else {
            if entry.child != NOSTREAM {
                return Err(ScanError::Invalid);
            }
            path.truncate(parent_len);
        }
    }
    Ok(())
}

fn locator(
    entry: &DirEntry,
    fat: &[u32],
    mini_fat: &[u32],
    mini_stream: &[u8],
    bytes: &[u8],
    sector_size: usize,
    sector_base: usize,
) -> Result<Locator, ScanError> {
    if entry.size == 0 {
        if entry.start_sector != ENDOFCHAIN {
            return Err(ScanError::Invalid);
        }
        return Ok(Locator {
            size: 0,
            mini: entry.size < MINI_STREAM_CUTOFF,
            sectors: Vec::new(),
        });
    }
    if entry.size < MINI_STREAM_CUTOFF {
        let needed = sectors_for(entry.size, MINI_SECTOR_SIZE)?;
        let chain = collect_chain(entry.start_sector, mini_fat, mini_fat.len())?;
        if chain.len() < needed
            || chain[..needed].iter().any(|&sector| {
                usize::try_from(sector)
                    .ok()
                    .and_then(|id| id.checked_mul(MINI_SECTOR_SIZE))
                    .is_none_or(|offset| offset >= mini_stream.len())
            })
        {
            return Err(ScanError::Invalid);
        }
        Ok(Locator {
            size: entry.size,
            mini: true,
            sectors: chain[..needed].to_vec(),
        })
    } else {
        let needed = sectors_for(entry.size, sector_size)?;
        let chain = collect_chain(
            entry.start_sector,
            fat,
            bytes.len().saturating_sub(sector_base) / sector_size,
        )?;
        if chain.len() < needed {
            return Err(ScanError::Invalid);
        }
        Ok(Locator {
            size: entry.size,
            mini: false,
            sectors: chain[..needed].to_vec(),
        })
    }
}

fn parse_dir_entry(bytes: &[u8], major: u16) -> Result<Option<DirEntry>, ScanError> {
    let kind = *bytes.get(66).ok_or(ScanError::Invalid)?;
    if kind == 0 {
        return Ok(None);
    }
    if !matches!(kind, 1 | 2 | 5) {
        return Err(ScanError::Unsupported);
    }
    let name_bytes = usize::from(read_u16(bytes, 64)?);
    if !(4..=64).contains(&name_bytes)
        || name_bytes % 2 != 0
        || read_u16(bytes, name_bytes - 2)? != 0
    {
        return Err(ScanError::Invalid);
    }
    let units = name_bytes / 2 - 1;
    let mut raw_units = Vec::with_capacity(units);
    for index in 0..units {
        raw_units.push(read_u16(bytes, index * 2)?);
    }
    let mut warning = false;
    let name = match String::from_utf16(&raw_units) {
        Ok(text) => text,
        Err(_) => {
            warning = true;
            String::from_utf16_lossy(&raw_units)
        }
    };
    Ok(Some(DirEntry {
        kind,
        name,
        name_warning: warning,
        left: read_u32(bytes, 68)?,
        right: read_u32(bytes, 72)?,
        child: read_u32(bytes, 76)?,
        start_sector: read_u32(bytes, 116)?,
        size: if major == 3 {
            u64::from(read_u32(bytes, 120)?)
        } else {
            read_u64(bytes, 120)?
        },
    }))
}

fn collect_chain(start: u32, table: &[u32], max: usize) -> Result<Vec<u32>, ScanError> {
    if start == ENDOFCHAIN {
        return Ok(Vec::new());
    }
    let mut chain = Vec::new();
    let mut seen = HashSet::new();
    let mut current = start;
    while current != ENDOFCHAIN {
        let index = usize::try_from(current).map_err(|_| ScanError::Invalid)?;
        if index >= table.len() || chain.len() == max || !seen.insert(current) {
            return Err(ScanError::Invalid);
        }
        let next = table[index];
        if matches!(next, FREESECT | FATSECT | DIFSECT | MAXREGSECT) {
            return Err(ScanError::Invalid);
        }
        chain.push(current);
        current = next;
    }
    Ok(chain)
}

fn chain_bytes(
    bytes: &[u8],
    chain: &[u32],
    sector_size: usize,
    sector_base: usize,
) -> Result<Vec<u8>, ScanError> {
    let length = chain
        .len()
        .checked_mul(sector_size)
        .ok_or(ScanError::Limit)?;
    let mut output = Vec::new();
    output
        .try_reserve_exact(length)
        .map_err(|_| ScanError::Limit)?;
    for &sector in chain {
        output.extend_from_slice(read_sector(bytes, sector, sector_size, sector_base)?);
    }
    Ok(output)
}

fn sectors_for(size: u64, sector_size: usize) -> Result<usize, ScanError> {
    let width = u64::try_from(sector_size).map_err(|_| ScanError::Limit)?;
    usize::try_from(size.checked_add(width - 1).ok_or(ScanError::Limit)? / width)
        .map_err(|_| ScanError::Limit)
}

fn sector_offset(
    sector: u32,
    sector_size: usize,
    sector_base: usize,
    length: usize,
) -> Result<usize, ScanError> {
    let offset = sector_base
        .checked_add(
            usize::try_from(sector)
                .map_err(|_| ScanError::Invalid)?
                .checked_mul(sector_size)
                .ok_or(ScanError::Limit)?,
        )
        .ok_or(ScanError::Limit)?;
    if offset
        .checked_add(sector_size)
        .is_none_or(|end| end > length)
    {
        Err(ScanError::Invalid)
    } else {
        Ok(offset)
    }
}

fn read_sector(
    bytes: &[u8],
    sector: u32,
    sector_size: usize,
    sector_base: usize,
) -> Result<&[u8], ScanError> {
    let offset = sector_offset(sector, sector_size, sector_base, bytes.len())?;
    bytes
        .get(offset..offset + sector_size)
        .ok_or(ScanError::Invalid)
}

fn read_u16(bytes: &[u8], offset: usize) -> Result<u16, ScanError> {
    let raw = bytes.get(offset..offset + 2).ok_or(ScanError::Invalid)?;
    Ok(u16::from_le_bytes([raw[0], raw[1]]))
}

fn read_u32(bytes: &[u8], offset: usize) -> Result<u32, ScanError> {
    let raw = bytes.get(offset..offset + 4).ok_or(ScanError::Invalid)?;
    Ok(u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]))
}

fn read_u64(bytes: &[u8], offset: usize) -> Result<u64, ScanError> {
    let raw = bytes.get(offset..offset + 8).ok_or(ScanError::Invalid)?;
    Ok(u64::from_le_bytes([
        raw[0], raw[1], raw[2], raw[3], raw[4], raw[5], raw[6], raw[7],
    ]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn fixture() -> Vec<u8> {
        fixture_with(3, 512)
    }

    fn fixture_with(major: u16, sector_size: usize) -> Vec<u8> {
        let sector_base = if sector_size == 4096 { 4096 } else { 512 };
        let mut bytes = vec![0u8; sector_base + sector_size * 4];
        bytes[..8].copy_from_slice(&SIGNATURE);
        bytes[24..26].copy_from_slice(&0x003e_u16.to_le_bytes());
        bytes[26..28].copy_from_slice(&major.to_le_bytes());
        bytes[28..30].copy_from_slice(&0xfffe_u16.to_le_bytes());
        bytes[30..32].copy_from_slice(
            &u16::try_from(sector_size.trailing_zeros())
                .unwrap()
                .to_le_bytes(),
        );
        bytes[32..34].copy_from_slice(&6u16.to_le_bytes());
        bytes[44..48].copy_from_slice(&1u32.to_le_bytes());
        bytes[48..52].copy_from_slice(&1u32.to_le_bytes());
        bytes[56..60].copy_from_slice(&(MINI_STREAM_CUTOFF as u32).to_le_bytes());
        bytes[60..64].copy_from_slice(&3u32.to_le_bytes());
        bytes[64..68].copy_from_slice(&1u32.to_le_bytes());
        bytes[68..72].copy_from_slice(&ENDOFCHAIN.to_le_bytes());
        bytes[72..76].copy_from_slice(&0u32.to_le_bytes());
        bytes[76..80].copy_from_slice(&0u32.to_le_bytes());
        for slot in 1..109 {
            bytes[76 + slot * 4..80 + slot * 4].copy_from_slice(&FREESECT.to_le_bytes());
        }
        let fat = sector_base;
        bytes[fat..fat + 4].copy_from_slice(&FATSECT.to_le_bytes());
        bytes[fat + 4..fat + 8].copy_from_slice(&ENDOFCHAIN.to_le_bytes());
        bytes[fat + 8..fat + 12].copy_from_slice(&ENDOFCHAIN.to_le_bytes());
        bytes[fat + 12..fat + 16].copy_from_slice(&ENDOFCHAIN.to_le_bytes());
        let directory = sector_base + sector_size;
        let root = directory;
        write_name(&mut bytes[root..root + 128], "Root Entry", 5);
        bytes[root + 76..root + 80].copy_from_slice(&1u32.to_le_bytes());
        bytes[root + 116..root + 120].copy_from_slice(&2u32.to_le_bytes());
        bytes[root + 120..root + 128].copy_from_slice(&64u64.to_le_bytes());
        let stream = directory + 128;
        write_name(&mut bytes[stream..stream + 128], "hello", 2);
        bytes[stream + 68..stream + 72].copy_from_slice(&NOSTREAM.to_le_bytes());
        bytes[stream + 72..stream + 76].copy_from_slice(&NOSTREAM.to_le_bytes());
        bytes[stream + 76..stream + 80].copy_from_slice(&NOSTREAM.to_le_bytes());
        bytes[stream + 116..stream + 120].copy_from_slice(&0u32.to_le_bytes());
        bytes[stream + 120..stream + 128].copy_from_slice(&5u64.to_le_bytes());
        let payload = sector_base + sector_size * 2;
        bytes[payload..payload + 5].copy_from_slice(b"world");
        let mini_fat = sector_base + sector_size * 3;
        bytes[mini_fat..mini_fat + 4].copy_from_slice(&ENDOFCHAIN.to_le_bytes());
        bytes
    }

    fn regular_major4_fixture() -> Vec<u8> {
        let sector_size = 4096usize;
        let sector_base = 4096usize;
        let mut bytes = vec![0u8; sector_base + sector_size * 5];
        bytes[..8].copy_from_slice(&SIGNATURE);
        bytes[24..26].copy_from_slice(&0x003e_u16.to_le_bytes());
        bytes[26..28].copy_from_slice(&4u16.to_le_bytes());
        bytes[28..30].copy_from_slice(&0xfffe_u16.to_le_bytes());
        bytes[30..32].copy_from_slice(&12u16.to_le_bytes());
        bytes[32..34].copy_from_slice(&6u16.to_le_bytes());
        bytes[44..48].copy_from_slice(&1u32.to_le_bytes());
        bytes[48..52].copy_from_slice(&1u32.to_le_bytes());
        bytes[56..60].copy_from_slice(&(MINI_STREAM_CUTOFF as u32).to_le_bytes());
        bytes[60..64].copy_from_slice(&ENDOFCHAIN.to_le_bytes());
        bytes[64..68].copy_from_slice(&0u32.to_le_bytes());
        bytes[68..72].copy_from_slice(&ENDOFCHAIN.to_le_bytes());
        bytes[72..76].copy_from_slice(&0u32.to_le_bytes());
        bytes[76..80].copy_from_slice(&0u32.to_le_bytes());
        for slot in 1..109 {
            bytes[76 + slot * 4..80 + slot * 4].copy_from_slice(&FREESECT.to_le_bytes());
        }

        let fat = sector_base;
        bytes[fat..fat + 4].copy_from_slice(&FATSECT.to_le_bytes());
        bytes[fat + 4..fat + 8].copy_from_slice(&ENDOFCHAIN.to_le_bytes());
        bytes[fat + 8..fat + 12].copy_from_slice(&3u32.to_le_bytes());
        bytes[fat + 12..fat + 16].copy_from_slice(&ENDOFCHAIN.to_le_bytes());

        let directory = sector_base + sector_size;
        let root = directory;
        write_name(&mut bytes[root..root + 128], "Root Entry", 5);
        bytes[root + 76..root + 80].copy_from_slice(&1u32.to_le_bytes());
        bytes[root + 116..root + 120].copy_from_slice(&ENDOFCHAIN.to_le_bytes());
        let stream = directory + 128;
        write_name(&mut bytes[stream..stream + 128], "large", 2);
        bytes[stream + 68..stream + 72].copy_from_slice(&NOSTREAM.to_le_bytes());
        bytes[stream + 72..stream + 76].copy_from_slice(&NOSTREAM.to_le_bytes());
        bytes[stream + 76..stream + 80].copy_from_slice(&NOSTREAM.to_le_bytes());
        bytes[stream + 116..stream + 120].copy_from_slice(&2u32.to_le_bytes());
        bytes[stream + 120..stream + 128].copy_from_slice(&4097u64.to_le_bytes());

        let payload = sector_base + sector_size * 2;
        bytes[payload..payload + sector_size].fill(b'a');
        bytes[payload + sector_size] = b'b';
        bytes
    }

    fn write_name(slot: &mut [u8], name: &str, kind: u8) {
        let units: Vec<u16> = name.encode_utf16().collect();
        for (index, unit) in units.iter().enumerate() {
            slot[index * 2..index * 2 + 2].copy_from_slice(&unit.to_le_bytes());
        }
        slot[units.len() * 2..units.len() * 2 + 2].copy_from_slice(&0u16.to_le_bytes());
        slot[64..66].copy_from_slice(&u16::try_from((units.len() + 1) * 2).unwrap().to_le_bytes());
        slot[66] = kind;
    }

    struct Sink(Vec<u8>);
    impl DecodedSink for Sink {
        fn write_chunk(&mut self, bytes: &[u8]) -> Result<(), DecodeError> {
            self.0.extend_from_slice(bytes);
            Ok(())
        }
    }

    #[test]
    fn parses_stream_and_decodes_payload() {
        let bytes = fixture();
        let cancel = Cancellation::default();
        let mut source = Cursor::new(bytes.clone());
        let rows = CfbCodec
            .scan(&mut source, &cancel, ScanLimits::default())
            .unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].display_name, "hello");
        assert_eq!(rows[0].format, Format::Compound);
        assert!(rows[0].payload_supported());
        let mut source = Cursor::new(bytes);
        let mut payload = CfbCodec.open_payload(&mut source, &rows, &cancel).unwrap();
        let mut sink = Sink(Vec::new());
        payload.decode(&rows[0], &mut sink, &cancel).unwrap();
        assert_eq!(sink.0, b"world");
    }

    #[test]
    fn parses_major4_4096_byte_sector_base() {
        let bytes = fixture_with(4, 4096);
        let cancel = Cancellation::default();
        let mut source = Cursor::new(bytes.clone());
        let rows = CfbCodec
            .scan(&mut source, &cancel, ScanLimits::default())
            .unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].display_name, "hello");
        let mut source = Cursor::new(bytes);
        let mut payload = CfbCodec.open_payload(&mut source, &rows, &cancel).unwrap();
        let mut sink = Sink(Vec::new());
        payload.decode(&rows[0], &mut sink, &cancel).unwrap();
        assert_eq!(sink.0, b"world");
    }

    #[test]
    fn decodes_major4_regular_stream_across_sectors() {
        let bytes = regular_major4_fixture();
        let cancel = Cancellation::default();
        let mut source = Cursor::new(bytes.clone());
        let rows = CfbCodec
            .scan(&mut source, &cancel, ScanLimits::default())
            .unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].display_name, "large");
        assert_eq!(rows[0].size, 4097);
        let mut source = Cursor::new(bytes);
        let mut payload = CfbCodec.open_payload(&mut source, &rows, &cancel).unwrap();
        let mut sink = Sink(Vec::new());
        payload.decode(&rows[0], &mut sink, &cancel).unwrap();
        assert_eq!(sink.0.len(), 4097);
        assert!(sink.0[..4096].iter().all(|&byte| byte == b'a'));
        assert_eq!(sink.0[4096], b'b');
    }

    #[test]
    fn directory_admission_checks_header_geometry_and_name_terminators() {
        let scan = |bytes| {
            CfbCodec.scan(
                &mut Cursor::new(bytes),
                &Cancellation::default(),
                ScanLimits::default(),
            )
        };
        let mut bytes = fixture();
        bytes[26..28].copy_from_slice(&4u16.to_le_bytes());
        assert_eq!(scan(bytes), Err(ScanError::Unsupported));
        let mut bytes = fixture();
        let stream = 2 * 512 + 128;
        bytes[stream + 10] = b'!';
        assert_eq!(scan(bytes), Err(ScanError::Invalid));
    }

    #[test]
    fn version_three_stream_sizes_ignore_the_reserved_high_word() {
        let mut bytes = fixture();
        let stream = 2 * 512 + 128;
        bytes[stream + 124..stream + 128].fill(0xff);
        let rows = CfbCodec
            .scan(
                &mut Cursor::new(bytes),
                &Cancellation::default(),
                ScanLimits::default(),
            )
            .unwrap();
        assert_eq!(rows[0].size, 5);
    }

    #[test]
    fn preserves_storage_paths_and_sibling_order_with_exact_name_budgets() {
        let mut bytes = fixture();
        let directory = 2 * 512;
        let original = bytes[directory + 128..directory + 256].to_vec();
        bytes[directory + 256..directory + 384].copy_from_slice(&original);
        let folder = &mut bytes[directory + 128..directory + 256];
        write_name(folder, "dir", 1);
        folder[72..76].copy_from_slice(&3u32.to_le_bytes());
        folder[76..80].copy_from_slice(&2u32.to_le_bytes());
        folder[116..120].copy_from_slice(&ENDOFCHAIN.to_le_bytes());
        folder[120..128].fill(0);
        let sibling = &mut bytes[directory + 384..directory + 512];
        write_name(sibling, "last", 2);
        sibling[68..80].fill(0xff);
        sibling[116..120].copy_from_slice(&ENDOFCHAIN.to_le_bytes());
        let scan = |entries, total_name_bytes| {
            CfbCodec.scan(
                &mut Cursor::new(&bytes),
                &Cancellation::default(),
                ScanLimits {
                    entries,
                    total_name_bytes,
                    ..ScanLimits::default()
                },
            )
        };
        let rows = scan(3, 17).unwrap();
        assert_eq!(
            rows.iter()
                .map(|row| row.display_name.as_str())
                .collect::<Vec<_>>(),
            ["dir/", "dir/hello", "last"]
        );
        assert_eq!(scan(2, 17), Err(ScanError::Limit));
        assert_eq!(scan(3, 16), Err(ScanError::Limit));
        let mut source = Cursor::new(&bytes);
        let cancel = Cancellation::default();
        let mut payload = CfbCodec.open_payload(&mut source, &rows, &cancel).unwrap();
        let mut sink = Sink(Vec::new());
        payload.decode(&rows[0], &mut sink, &cancel).unwrap();
        assert!(sink.0.is_empty());
        payload.decode(&rows[1], &mut sink, &cancel).unwrap();
        assert_eq!(sink.0, b"world");
    }

    #[test]
    fn rejects_bad_signature_and_cycles() {
        let cancel = Cancellation::default();
        let mut source = Cursor::new(vec![0u8; 512]);
        assert_eq!(CfbCodec::candidate(&mut source, &cancel), Ok(false));
        let mut bad = fixture();
        bad[512 + 1..512 + 5].copy_from_slice(&1u32.to_le_bytes());
        let mut source = Cursor::new(bad);
        assert_eq!(
            CfbCodec.scan(&mut source, &cancel, ScanLimits::default()),
            Err(ScanError::Invalid)
        );
    }
}
