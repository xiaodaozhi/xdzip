//! PCOMPRESS1–3 use independently stored or RFC 1950-compressed blocks.
use crate::{decode_error, read_u32};
use adler2::Adler32;
use std::{io::Read, ops::Range};
use xdzip_codec_api::{
    Cancellation, ScanError,
    payload::{DecodeError, DecodedSink},
};
use xdzip_compression::DeflateReader;

pub(crate) const MAX_BLOCKS: usize = 100_000;

pub(crate) struct Block {
    range: Range<usize>,
    decoded: usize,
}

pub(crate) fn scan(
    bytes: &[u8],
    cursor: &mut usize,
    size: usize,
    buffer: usize,
    left: &mut usize,
    control: &Cancellation,
) -> Result<Vec<Block>, ScanError> {
    let count = size.div_ceil(buffer);
    *left = left.checked_sub(count).ok_or(ScanError::Limit)?;
    let mut blocks = Vec::new();
    blocks
        .try_reserve_exact(count)
        .map_err(|_| ScanError::Limit)?;
    let mut remaining = size;
    while remaining != 0 {
        control.check()?;
        let decoded = remaining.min(buffer);
        let packed = read_u32(bytes, *cursor)? as usize;
        if !(1..=decoded).contains(&packed) {
            return Err(ScanError::Invalid);
        }
        let start = *cursor + 4;
        let end = start.checked_add(packed).ok_or(ScanError::Limit)?;
        bytes.get(start..end).ok_or(ScanError::Invalid)?;
        blocks.push(Block {
            range: start..end,
            decoded,
        });
        *cursor = end;
        remaining -= decoded;
        if remaining == 0 {
            if read_u32(bytes, *cursor)? as usize != decoded {
                return Err(ScanError::Invalid);
            }
            *cursor += 4;
        }
    }
    Ok(blocks)
}

impl Block {
    pub(crate) fn size_field<'a>(&self, bytes: &'a [u8]) -> &'a [u8] {
        &bytes[self.range.start - 4..self.range.start]
    }

    #[cfg(test)]
    pub(crate) fn damage_checksum(&self, bytes: &mut [u8]) {
        assert!(self.range.len() < self.decoded);
        bytes[self.range.end - 1] ^= 1;
    }

    pub(crate) fn decode(
        &self,
        bytes: &[u8],
        sink: &mut dyn DecodedSink,
        control: &Cancellation,
    ) -> Result<(), DecodeError> {
        let input = bytes
            .get(self.range.clone())
            .ok_or(DecodeError::Integrity)?;
        sink.charge_auxiliary(input.len() as u64)?;
        if input.len() == self.decoded {
            return deliver(input, sink, control);
        }
        if input.len() < 6 {
            return Err(DecodeError::Integrity);
        }
        let [cmf, flag] = [input[0], input[1]];
        if cmf & 15 != 8 || cmf >> 4 > 7 || u16::from_be_bytes([cmf, flag]) % 31 != 0 {
            return Err(DecodeError::Integrity);
        }
        if flag & 0x20 != 0 {
            return Err(DecodeError::Unsupported);
        }
        let end = input.len() - 4;
        let expected_adler =
            u32::from_be_bytes(input[end..].try_into().expect("four-byte Adler-32"));
        let packed = &input[2..end];
        let mut reader =
            DeflateReader::with_window_bits(packed, packed.len() as u64, (cmf >> 4) + 8)
                .map_err(|_| DecodeError::Integrity)?;
        let mut work = [0; 8192];
        let mut decoded = 0;
        let mut adler = Adler32::new();
        loop {
            control.check().map_err(decode_error)?;
            let n = reader.read(&mut work).map_err(|_| DecodeError::Integrity)?;
            if n == 0 {
                break;
            }
            decoded += n;
            if decoded > self.decoded {
                return Err(DecodeError::Integrity);
            }
            adler.write_slice(&work[..n]);
            sink.write_chunk(&work[..n])?;
        }
        if decoded != self.decoded || adler.checksum() != expected_adler {
            return Err(DecodeError::Integrity);
        }
        Ok(())
    }
}

pub(crate) fn deliver(
    data: &[u8],
    sink: &mut dyn DecodedSink,
    control: &Cancellation,
) -> Result<(), DecodeError> {
    for part in data.chunks(8192) {
        control.check().map_err(decode_error)?;
        sink.write_chunk(part)?;
    }
    Ok(())
}
