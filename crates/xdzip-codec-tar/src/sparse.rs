//! GNU pax sparse 1.0 records. Physical extents are checked before indexing
//! and the logical file is delivered through the ordinary bounded host sink.

use crate::{ScanInput, decode_error, deliver, padded};
use std::io::Read;
use xdzip_codec_api::{
    Cancellation, ScanError,
    payload::{DecodeError, DecodedSink},
};

pub(super) const MAX_EXTENTS: usize = 100_000;

#[derive(Default)]
pub(super) struct PaxSparse {
    pub seen: bool,
    pub major: Option<u64>,
    pub minor: Option<u64>,
    pub size: Option<u64>,
    pub name: Option<Vec<u8>>,
}
impl PaxSparse {
    pub fn read(&mut self, key: &[u8], value: &[u8]) -> Result<bool, ScanError> {
        self.seen = true;
        let field = match key {
            b"GNU.sparse.major" => &mut self.major,
            b"GNU.sparse.minor" => &mut self.minor,
            b"GNU.sparse.realsize" => &mut self.size,
            b"GNU.sparse.name" => {
                if value.is_empty() || self.name.replace(value.to_vec()).is_some() {
                    return Err(ScanError::Invalid);
                }
                return Ok(true);
            }
            _ => return Ok(false),
        };
        if field.replace(decimal(value)?).is_some() {
            return Err(ScanError::Invalid);
        }
        Ok(true)
    }
}

#[derive(Clone, Copy)]
pub(super) struct Extent {
    offset: u64,
    length: u64,
}

fn decimal(bytes: &[u8]) -> Result<u64, ScanError> {
    if bytes.is_empty() || !bytes.iter().all(u8::is_ascii_digit) {
        return Err(ScanError::Invalid);
    }
    std::str::from_utf8(bytes)
        .map_err(|_| ScanError::Invalid)?
        .parse()
        .map_err(|_| ScanError::Invalid)
}

fn line(input: &mut impl ScanInput, end: u64) -> Result<u64, ScanError> {
    let mut digits = [0; 20];
    let mut used = 0;
    loop {
        if input.scan_position() >= end {
            return Err(ScanError::Invalid);
        }
        let mut byte = [0];
        input
            .read_exact(&mut byte)
            .map_err(|error| ScanError::from_source_error(&error))?;
        if byte[0] == b'\n' {
            return decimal(&digits[..used]);
        }
        let digit = digits.get_mut(used).ok_or(ScanError::Invalid)?;
        *digit = byte[0];
        used += 1;
    }
}

pub(super) fn map(
    input: &mut impl ScanInput,
    packed: u64,
    logical: u64,
    remaining: &mut usize,
) -> Result<Vec<Extent>, ScanError> {
    let start = input.scan_position();
    let end = start.checked_add(packed).ok_or(ScanError::Invalid)?;
    let count = usize::try_from(line(input, end)?).map_err(|_| ScanError::Limit)?;
    *remaining = remaining.checked_sub(count).ok_or(ScanError::Limit)?;
    let mut extents = Vec::new();
    extents
        .try_reserve_exact(count)
        .map_err(|_| ScanError::Limit)?;
    let mut previous_end = 0u64;
    let mut actual = 0u64;
    for index in 0..count {
        input.scan_control().check()?;
        let offset = line(input, end)?;
        let length = line(input, end)?;
        if offset < previous_end || (length == 0 && (offset != logical || index + 1 != count)) {
            return Err(ScanError::Invalid);
        }
        previous_end = offset
            .checked_add(length)
            .filter(|end| *end <= logical)
            .ok_or(ScanError::Invalid)?;
        actual = actual.checked_add(length).ok_or(ScanError::Invalid)?;
        extents.push(Extent { offset, length });
    }
    let map_size = input.scan_position() - start;
    let aligned = padded(map_size)?;
    if aligned.checked_add(actual) != Some(packed) {
        return Err(ScanError::Invalid);
    }
    let mut padding = [0; 512];
    let padding = &mut padding[..(aligned - map_size) as usize];
    input
        .read_exact(padding)
        .map_err(|error| ScanError::from_source_error(&error))?;
    if padding.iter().any(|byte| *byte != 0) {
        return Err(ScanError::Invalid);
    }
    Ok(extents)
}

fn zeros(
    mut count: u64,
    sink: &mut dyn DecodedSink,
    cancel: &Cancellation,
) -> Result<(), DecodeError> {
    let bytes = [0; 8192];
    while count != 0 {
        cancel.check().map_err(decode_error)?;
        let size = count.min(bytes.len() as u64) as usize;
        sink.write_chunk(&bytes[..size])?;
        count -= size as u64;
    }
    Ok(())
}

pub(super) fn decode(
    input: &mut impl Read,
    extents: &[Extent],
    logical: u64,
    sink: &mut dyn DecodedSink,
    cancel: &Cancellation,
) -> Result<(), DecodeError> {
    let mut position = 0;
    for extent in extents {
        zeros(extent.offset - position, sink, cancel)?;
        deliver(input, extent.length, sink, cancel)?;
        position = extent.offset + extent.length;
    }
    zeros(logical - position, sink, cancel)
}
