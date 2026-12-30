//! Decode only the frozen selection. One uncommitted file holds verified ranges;
//! member names never become host paths, even for empty or implicit directories.
use super::{AuxiliaryBudget, Control, Interaction, Job, Meter, Snapshot, decoding};
use crate::source::Source;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::io::{self, Read, Seek, SeekFrom};
use std::time::Instant;
use xdzip_codec_api::encode::EncodeEntry;
use xdzip_io::Stage;

pub(crate) struct Prepared {
    pub source: Source,
    data: RefCell<Stage>,
    offsets: Vec<u64>,
}

struct Range<'a> {
    data: &'a RefCell<Stage>,
    position: u64,
    remaining: u64,
}

impl Read for Range<'_> {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        if self.remaining == 0 || bytes.is_empty() {
            return Ok(0);
        }
        let mut file = self.data.borrow_mut();
        // Encoders may interleave or reopen inputs. Each reader has its own cursor.
        file.seek(SeekFrom::Start(self.position))?;
        let n = bytes
            .len()
            .min(self.remaining.try_into().unwrap_or(usize::MAX));
        let count = file.read(&mut bytes[..n])?;
        if count == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        self.position += count as u64;
        self.remaining -= count as u64;
        Ok(count)
    }
}
impl Prepared {
    pub(crate) fn from_stage(source: Source, data: Stage, offsets: Vec<u64>) -> Self {
        Self {
            source,
            data: RefCell::new(data),
            offsets,
        }
    }
    pub fn open(&self, index: usize, size: u64) -> Result<Box<dyn Read + '_>, &'static str> {
        Ok(Box::new(Range {
            data: &self.data,
            position: *self.offsets.get(index).ok_or("invalid_selection")?,
            remaining: size,
        }))
    }
}

// Preserve the calendar fields when available. Containers do not share a timezone
// or subsecond representation, so the UI explicitly warns about metadata loss.
pub(crate) fn modified(dos: u32) -> i64 {
    let year = 1980 + (dos >> 25) as i32;
    let month = ((dos >> 21) & 15) as u8;
    let day = ((dos >> 16) & 31) as u8;
    let date = xdzip_codec_api::time::Calendar {
        year,
        month,
        day,
        hour: ((dos >> 11) & 31) as u8,
        minute: ((dos >> 5) & 63) as u8,
        second: ((dos & 31) * 2) as u8,
    };
    if !date.is_valid() {
        return 0;
    }
    let leap = |y: i32| y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let days = (year - 1970) * 365
        + (1970..year).filter(|y| leap(*y)).count() as i32
        + [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334][usize::from(month) - 1]
        + i32::from(month > 2 && leap(year))
        + i32::from(day)
        - 1;
    i64::from(days) * 86400
        + i64::from(date.hour) * 3600
        + i64::from(date.minute) * 60
        + i64::from(date.second)
}

pub(crate) fn prepare(
    job: Job,
    mut data: Stage,
    single: bool,
    control: &Control,
    stats: &mut Snapshot,
    start: Instant,
    publish: &mut dyn FnMut(Snapshot),
) -> Result<(Prepared, Vec<EncodeEntry>), &'static str> {
    let mut names = BTreeMap::new();
    let mut bytes = 0usize;
    let mut offset = 0u64;
    let mut offsets = Vec::new();
    if job.planned.is_empty() {
        return Err("invalid_selection");
    }
    for item in &job.planned {
        control.cancel.check().map_err(|_| "cancelled")?;
        let row = &job.rows[item.index];
        if row.link || row.details.hard_link_target.is_some() {
            return Err("unsupported_link");
        }
        if single && (job.planned.len() != 1 || row.directory) {
            return Err("unsupported_feature");
        }
        let parts = item.path.parts();
        for depth in (if single { parts.len() } else { 1 })..=parts.len() {
            let name = parts[..depth].join("/");
            let explicit = depth == parts.len();
            let directory = !explicit || row.directory;
            if let Some((entry, _)) = names.get_mut(&name) {
                let entry: &mut EncodeEntry = entry;
                if !directory || !entry.directory {
                    return Err("name_collision");
                }
                if explicit {
                    entry.modified_unix = modified(row.modified_dos);
                }
                continue;
            }
            bytes += name.len() + 32;
            if bytes > 4 * 1024 * 1024 || names.len() >= 100_000 {
                return Err("resource_limit");
            }
            let size = if directory { 0 } else { row.size };
            names.insert(
                name.clone(),
                (
                    EncodeEntry {
                        name,
                        directory,
                        size,
                        modified_unix: if explicit {
                            modified(row.modified_dos)
                        } else {
                            0
                        },
                    },
                    offset,
                ),
            );
            offset += size;
        }
    }
    stats.files = names.values().filter(|(entry, _)| !entry.directory).count() as u64;
    stats.declared_bytes = offset;
    stats.total_known = true;
    job.source.validate().map_err(|_| "source_changed")?;
    let mut source = job.source.fork().map_err(|_| "source_changed")?;
    let mut decoder = if job.subset {
        xdzip_codec_zip::ZipCodec.open_selected_payload(source.file(), &job.rows, &control.cancel)
    } else {
        crate::formats::open_payload(
            job.format,
            source.file(),
            &job.rows,
            &control.cancel,
            job.password.as_ref(),
        )
    }
    .map_err(decoding)?;
    let mut interaction = Interaction::with_password(job.password.clone());
    let (mut precharged, mut output_bytes, mut auxiliary) = (0, 0, AuxiliaryBudget::default());
    let mut position = 0;
    for item in &job.planned {
        control.cancel.check().map_err(|_| "cancelled")?;
        let entry = &job.rows[item.index];
        stats.current = item.path.display();
        let size = if entry.directory { 0 } else { entry.size };
        interaction.decode(
            entry,
            control,
            stats,
            start,
            publish,
            |password, stats, publish| {
                // Retries overwrite the private range and remain charged to the same work budget.
                data.seek(SeekFrom::Start(position))
                    .map_err(|_| "output_io")?;
                let mut meter = Meter {
                    space: None,
                    writer: &mut data,
                    stats,
                    control,
                    precharged: &mut precharged,
                    output_bytes: &mut output_bytes,
                    auxiliary: &mut auxiliary,
                    file_bytes: 0,
                    file_limit: size,
                    task_limit: crate::extraction::MAX_TASK_BYTES,
                    count_written: false,
                    error: None,
                    start,
                    last: Instant::now(),
                    publish,
                };
                let result =
                    decoder.decode_with_password(entry, &mut meter, &control.cancel, password);
                result.map_err(|e| meter.error.unwrap_or_else(|| decoding(e)))?;
                if meter.file_bytes != size {
                    return Err("integrity_error");
                }
                Ok(())
            },
        )?;
        position += size;
    }
    drop(decoder);
    source.validate().map_err(|_| "source_changed")?;
    job.source.validate().map_err(|_| "source_changed")?;
    if position != offset {
        return Err("integrity_error");
    }
    let mut entries = Vec::with_capacity(names.len());
    for (entry, offset) in names.into_values() {
        entries.push(entry);
        offsets.push(offset);
    }
    Ok((Prepared::from_stage(job.source, data, offsets), entries))
}
