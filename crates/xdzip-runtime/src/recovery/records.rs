use super::*;
use crate::extraction::{MAX_FILE_BYTES, auxiliary::AuxiliaryBudget};
use std::io::Write;
use xdzip_codec_api::payload::{DecodeError, DecodedSink};

pub(super) enum Replay {
    Zip(recovery::Candidate),
    Indexed(Box<Entry>),
    None,
}
pub(super) struct Candidate {
    pub offset: Option<u64>,
    pub name: String,
    pub size: u64,
    pub status: Status,
    pub replay: Replay,
}
impl Candidate {
    pub fn zip(item: recovery::Candidate) -> Self {
        Self {
            offset: Some(item.offset),
            name: item.name.clone(),
            size: item.size().into(),
            status: item.status,
            replay: Replay::Zip(item),
        }
    }
}

pub(super) fn tar(source: &mut Source, cancel: &Cancellation) -> Result<Vec<Candidate>> {
    let mut items = Vec::new();
    let mut limits = crate::formats::limits(Format::Tar);
    limits.entries = 20000;
    limits.total_name_bytes = 3 << 20;
    let result = xdzip_codec_tar::inspect_prefix(source, cancel, limits, &mut |entry, complete| {
        if entry.directory {
            return;
        }
        let name = std::str::from_utf8(&entry.raw_name).unwrap_or_default();
        let status = if !complete {
            Status::Failed("truncated")
        } else if entry.warning || entry.link || PortablePath::parse(name).is_none() {
            Status::Failed("unsafe_name")
        } else {
            Status::Unverified("structure_only")
        };
        items.push(Candidate {
            offset: None,
            name: if name.is_empty() {
                xdzip_codec_api::names::escaped_bytes(&entry.raw_name)
            } else {
                xdzip_codec_api::names::display(name)
            },
            size: entry.size,
            status,
            replay: Replay::None,
        });
    });
    if let Err(error) = result {
        if error != ScanError::Invalid || items.is_empty() {
            return Err(scan_error(error));
        }
        if items
            .last()
            .is_some_and(|c| c.status != Status::Failed("truncated"))
        {
            items.push(Candidate {
                offset: Some(
                    source
                        .stream_position()
                        .map_err(|_| "source_io")?
                        .saturating_sub(512),
                ),
                name: String::new(),
                size: 0,
                status: Status::Failed("integrity_error"),
                replay: Replay::None,
            });
        }
    }
    Ok(items)
}

#[derive(Default)]
pub(super) struct Budget {
    decoded: u64,
    auxiliary: AuxiliaryBudget,
}
struct Sink<'a> {
    budget: &'a mut Budget,
    output: &'a mut dyn Write,
    crc: crc32fast::Hasher,
    left: u64,
    cancel: &'a Cancellation,
}
impl DecodedSink for Sink<'_> {
    fn charge_skipped(&mut self, n: u64) -> std::result::Result<(), DecodeError> {
        self.cancel.check().map_err(|_| DecodeError::Cancelled)?;
        self.budget.decoded = self
            .budget
            .decoded
            .checked_add(n)
            .filter(|n| *n <= 8 << 30)
            .ok_or(DecodeError::Limit)?;
        Ok(())
    }
    fn charge_auxiliary(&mut self, n: u64) -> std::result::Result<(), DecodeError> {
        self.cancel.check().map_err(|_| DecodeError::Cancelled)?;
        self.budget.auxiliary.charge(n)
    }
    fn write_chunk(&mut self, bytes: &[u8]) -> std::result::Result<(), DecodeError> {
        self.charge_skipped(bytes.len() as u64)?;
        self.left = self
            .left
            .checked_sub(bytes.len() as u64)
            .ok_or(DecodeError::Integrity)?;
        self.crc.update(bytes);
        self.output
            .write_all(bytes)
            .map_err(|_| DecodeError::Output)
    }
}
impl Budget {
    pub fn verify(
        &mut self,
        reader: &mut dyn PayloadReader,
        e: &Entry,
        out: &mut dyn Write,
        cancel: &Cancellation,
    ) -> Result<()> {
        let Some((crc, 32)) = e.details.crc else {
            return Err("unsupported_feature");
        };
        let mut sink = Sink {
            budget: self,
            output: out,
            crc: crc32fast::Hasher::new(),
            left: e.size,
            cancel,
        };
        reader.decode(e, &mut sink, cancel).map_err(decoding)?;
        if sink.left != 0 || sink.crc.finalize() != crc {
            return Err("integrity_error");
        }
        Ok(())
    }
    pub fn scan(
        &mut self,
        rows: &[Entry],
        reader: &mut dyn PayloadReader,
        cancel: &Cancellation,
    ) -> Result<Vec<Candidate>> {
        let mut items = Vec::new();
        let mut failures = 0;
        let mut names = 0;
        for e in rows.iter().filter(|e| !e.directory) {
            check(cancel)?;
            names += e.display_name.len();
            if names > 3 << 20 {
                return Err("resource_limit");
            }
            let status = if e.link
                || e.warning
                || e.name_bytes() != e.display_name.as_bytes()
                || PortablePath::parse(&e.display_name).is_none()
            {
                Status::Failed("unsafe_name")
            } else if e.encrypted {
                Status::Unverified("encrypted")
            } else if !e.payload_supported() || e.size > MAX_FILE_BYTES {
                Status::Unverified("unsupported_feature")
            } else if !matches!(e.details.crc, Some((_, 32))) {
                Status::Unverified("structure_only")
            } else {
                match self.verify(reader, e, &mut std::io::sink(), cancel) {
                    Ok(()) => Status::Verified,
                    Err(error @ ("cancelled" | "source_io" | "resource_limit")) => {
                        return Err(error);
                    }
                    Err(error) => {
                        // A corrupt solid stream can force a fresh decoder for every following record.
                        failures += 1;
                        if failures > 64 {
                            return Err("resource_limit");
                        }
                        Status::Failed(error)
                    }
                }
            };
            let replay = if status == Status::Verified {
                Replay::Indexed(Box::new(e.clone()))
            } else {
                Replay::None
            };
            items.push(Candidate {
                offset: None,
                name: e.display_name.clone(),
                size: e.size,
                status,
                replay,
            });
        }
        Ok(items)
    }
}
