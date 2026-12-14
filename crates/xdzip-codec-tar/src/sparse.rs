//! GNU sparse records. Physical extents are checked before indexing
//! and the logical file is delivered through the ordinary bounded host sink.

use crate::{ScanInput, decode_error, deliver, padded, record};
use std::io::Read;
use xdzip_codec_api::{
    Cancellation, ScanError,
    payload::{DecodeError, DecodedSink},
};

pub(super) const MAX_EXTENTS: usize = 100_000;

#[derive(Default)]
pub(super) struct PaxSparse {
    pub seen: bool,
    major: Option<u64>,
    minor: Option<u64>,
    real_size: Option<u64>,
    name: Option<Vec<u8>>,
    old_size: Option<u64>,
    count: Option<u64>,
    offset: Option<u64>,
    pairs: Vec<Extent>,
    map: Option<Vec<Extent>>,
}
impl PaxSparse {
    pub fn read(&mut self, key: &[u8], value: &[u8]) -> Result<bool, ScanError> {
        self.seen = true;
        let field = match key {
            b"GNU.sparse.major" => &mut self.major,
            b"GNU.sparse.minor" => &mut self.minor,
            b"GNU.sparse.realsize" => &mut self.real_size,
            b"GNU.sparse.size" => &mut self.old_size,
            b"GNU.sparse.numblocks" => &mut self.count,
            b"GNU.sparse.name" => {
                if value.is_empty() || self.name.replace(value.to_vec()).is_some() {
                    return Err(ScanError::Invalid);
                }
                return Ok(true);
            }
            b"GNU.sparse.offset" => &mut self.offset,
            b"GNU.sparse.numbytes" => {
                let offset = self.offset.take().ok_or(ScanError::Invalid)?;
                push_extent(
                    &mut self.pairs,
                    Extent {
                        offset,
                        length: decimal(value)?,
                    },
                    MAX_EXTENTS,
                )?;
                return Ok(true);
            }
            b"GNU.sparse.map" => {
                if self.map.is_some() {
                    return Err(ScanError::Invalid);
                }
                let mut map = Vec::new();
                if !value.is_empty() {
                    let mut parts = value.split(|byte| *byte == b',');
                    while let Some(offset) = parts.next() {
                        let offset = decimal(offset)?;
                        let length = decimal(parts.next().ok_or(ScanError::Invalid)?)?;
                        push_extent(&mut map, Extent { offset, length }, MAX_EXTENTS)?;
                    }
                }
                self.map = Some(map);
                return Ok(true);
            }
            _ => return Ok(false),
        };
        if field.replace(decimal(value)?).is_some() {
            return Err(ScanError::Invalid);
        }
        Ok(true)
    }

    pub fn finish(self) -> Result<Option<PaxMap>, ScanError> {
        let old = self.old_size.is_some()
            || self.count.is_some()
            || self.map.is_some()
            || !self.pairs.is_empty()
            || self.offset.is_some();
        let (size, extents) = match (self.major, self.minor) {
            (Some(1), Some(0)) => {
                if old || self.name.is_none() {
                    return Err(ScanError::Invalid);
                }
                (self.real_size.ok_or(ScanError::Invalid)?, None)
            }
            (None, None) if old => {
                if self.real_size.is_some()
                    || self.offset.is_some()
                    || (self.map.is_some() && (!self.pairs.is_empty() || self.name.is_none()))
                {
                    return Err(ScanError::Invalid);
                }
                let extents = self.map.unwrap_or(self.pairs);
                if Some(extents.len() as u64) != self.count {
                    return Err(ScanError::Invalid);
                }
                (self.old_size.ok_or(ScanError::Invalid)?, Some(extents))
            }
            _ => return Ok(None),
        };
        Ok(Some(PaxMap {
            size,
            name: self.name,
            extents,
        }))
    }
}

pub(super) struct PaxMap {
    pub size: u64,
    pub name: Option<Vec<u8>>,
    pub extents: Option<Vec<Extent>>,
}

#[derive(Clone, Copy)]
pub(super) struct Extent {
    offset: u64,
    length: u64,
}

fn push_extent(extents: &mut Vec<Extent>, extent: Extent, limit: usize) -> Result<(), ScanError> {
    if extents.len() == limit {
        return Err(ScanError::Limit);
    }
    extents.try_reserve(1).map_err(|_| ScanError::Limit)?;
    extents.push(extent);
    Ok(())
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
    for _ in 0..count {
        input.scan_control().check()?;
        let offset = line(input, end)?;
        let length = line(input, end)?;
        extents.push(Extent { offset, length });
    }
    let map_size = input.scan_position() - start;
    let aligned = padded(map_size)?;
    validate(
        &extents,
        logical,
        packed.checked_sub(aligned).ok_or(ScanError::Invalid)?,
        input.scan_control(),
    )?;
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

pub(super) fn header_map(
    extents: Vec<Extent>,
    logical: u64,
    packed: u64,
    remaining: &mut usize,
    cancel: &Cancellation,
) -> Result<Vec<Extent>, ScanError> {
    *remaining = remaining
        .checked_sub(extents.len())
        .ok_or(ScanError::Limit)?;
    validate(&extents, logical, packed, cancel)?;
    Ok(extents)
}

fn validate(
    extents: &[Extent],
    logical: u64,
    packed: u64,
    cancel: &Cancellation,
) -> Result<(), ScanError> {
    let mut previous_end = 0u64;
    let mut actual = 0u64;
    for (index, &Extent { offset, length }) in extents.iter().enumerate() {
        cancel.check()?;
        if offset < previous_end
            || (length == 0 && (offset != logical || index + 1 != extents.len()))
        {
            return Err(ScanError::Invalid);
        }
        previous_end = offset
            .checked_add(length)
            .filter(|end| *end <= logical)
            .ok_or(ScanError::Invalid)?;
        actual = actual.checked_add(length).ok_or(ScanError::Invalid)?;
    }
    if actual != packed {
        return Err(ScanError::Invalid);
    }
    Ok(())
}

pub(super) fn old_gnu(
    input: &mut impl ScanInput,
    header: &record::Record<'_>,
    packed: u64,
    remaining: &mut usize,
) -> Result<(u64, Vec<Extent>), ScanError> {
    let logical = record::number(&header.0[483..495])?;
    let mut extents = Vec::new();
    let mut slots = &header.0[386..482];
    let mut more = header.0[482];
    let mut extension = [0; record::BLOCK];
    loop {
        let mut empty = false;
        for slot in slots.as_chunks::<24>().0 {
            input.scan_control().check()?;
            if slot.iter().all(|byte| *byte == 0) {
                empty = true;
                continue;
            }
            if empty {
                return Err(ScanError::Invalid);
            }
            let offset = record::number(&slot[..12])?;
            let length = record::number(&slot[12..])?;
            push_extent(&mut extents, Extent { offset, length }, *remaining)?;
        }
        match more {
            0 => break,
            1 if !empty => {}
            _ => return Err(ScanError::Invalid),
        }
        input
            .read_exact(&mut extension)
            .map_err(|error| ScanError::from_source_error(&error))?;
        slots = &extension[..504];
        more = extension[504];
    }
    Ok((
        logical,
        header_map(extents, logical, packed, remaining, input.scan_control())?,
    ))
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
