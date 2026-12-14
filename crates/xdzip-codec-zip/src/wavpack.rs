//! ZIP method 97 restores the WavPack RIFF wrapper and the original PCM bytes.
use md5::{Digest, Md5};
mod model;
use model::{HEADER_LEN, Header, Metadata};
use std::io::{self, Cursor, Read};
use xdzip_codec_api::{Cancellation, ScanError};

const MAX_BLOCK: usize = 2 * 1024 * 1024;
const MAX_SAMPLES: u32 = 131_072;
const MAX_CHANNELS: usize = 32;
const MAX_WRAPPER: usize = 16 * 1024 * 1024;

pub(crate) struct WavPackReader<'a, R> {
    source: R,
    control: &'a Cancellation,
    packed_left: u64,
    expected: u64,
    prefix: Vec<u8>,
    prefix_size: u64,
    suffix: Vec<u8>,
    wave: Option<Wave>,
    frames: u64,
    md5: Md5,
    expected_md5: Option<[u8; 16]>,
    pending: Cursor<Vec<u8>>,
    ended: bool,
    failed: bool,
}

impl<'a, R: Read> WavPackReader<'a, R> {
    pub(crate) fn new(source: R, packed: u64, size: u64, control: &'a Cancellation) -> Self {
        Self {
            source,
            control,
            packed_left: packed,
            expected: size,
            prefix: Vec::new(),
            prefix_size: 0,
            suffix: Vec::new(),
            wave: None,
            frames: 0,
            md5: Md5::new(),
            expected_md5: None,
            pending: Cursor::default(),
            ended: false,
            failed: false,
        }
    }

    fn read_block(&mut self) -> io::Result<(Header, Vec<u8>)> {
        self.control.check().map_err(io::Error::other)?;
        if self.packed_left < HEADER_LEN as u64 {
            return Err(invalid());
        }
        let mut fixed = [0; HEADER_LEN];
        self.source.read_exact(&mut fixed)?;
        let header = Header::parse(&fixed)?;
        let length = header.length;
        if length > self.packed_left {
            return Err(invalid());
        }
        if length > MAX_BLOCK as u64 || header.samples > MAX_SAMPLES {
            return Err(io::Error::other(ScanError::Limit));
        }
        let length = length as usize;
        let mut bytes = Vec::new();
        bytes.try_reserve_exact(length).map_err(limit)?;
        bytes.extend_from_slice(&fixed);
        bytes.resize(length, 0);
        self.source.read_exact(&mut bytes[HEADER_LEN..])?;
        self.packed_left -= length as u64;
        Ok((header, bytes))
    }

    fn metadata(&mut self, bytes: &[u8], checksum_required: bool) -> io::Result<()> {
        let mut remaining = &bytes[HEADER_LEN..];
        let mut checksum = false;
        for _ in 0..256 {
            if remaining.is_empty() {
                break;
            }
            let start = bytes.len() - remaining.len();
            let (field, rest) = Metadata::parse(remaining)?;
            remaining = rest;
            match field.id {
                0x21 if self.wave.is_none() => {
                    append_wrapper(&mut self.prefix, field.payload)?;
                }
                0x22 => append_wrapper(&mut self.suffix, field.payload)?,
                0x26 if self.expected_md5.is_none() => {
                    self.expected_md5 = Some(field.payload.try_into().map_err(|_| invalid())?);
                }
                0x2f if !checksum => {
                    if !remaining.is_empty() {
                        return Err(invalid());
                    }
                    verify_block_checksum(&bytes[..start], field.payload)?;
                    checksum = true;
                }
                0x21 | 0x26 | 0x2f => {
                    return Err(invalid());
                }
                0x23 | 0x24 | 0x01 | 0x0f..=0x1f => {
                    return Err(unsupported());
                }
                _ => {}
            }
        }
        if !remaining.is_empty() {
            return Err(io::Error::other(ScanError::Limit));
        }
        if checksum_required && !checksum {
            return Err(invalid());
        }
        Ok(())
    }

    fn prepare(&mut self) -> io::Result<()> {
        let mut output = Vec::new();
        let mut members = Vec::new();
        let mut channels = 0usize;
        let mut frames = 0usize;
        while self.packed_left != 0 {
            let (header, bytes) = self.read_block()?;
            self.metadata(&bytes, header.has_block_check())?;
            if header.samples == 0 {
                if !members.is_empty() {
                    return Err(invalid());
                }
                continue;
            }
            if header.lossy_or_dsd() {
                return Err(unsupported());
            }
            if self.wave.is_none() {
                let wave = Wave::parse(&self.prefix, self.expected)?;
                self.prefix_size = self.prefix.len() as u64;
                output = std::mem::take(&mut self.prefix);
                self.wave = Some(wave);
            }
            let wave = self.wave.as_ref().ok_or_else(invalid)?;
            let count = header.samples as usize;
            let member_channels = header.channels();
            channels += member_channels;
            if header.first() != members.is_empty()
                || (!members.is_empty() && count != frames)
                || header.index != self.frames
                || channels > wave.channels
                || header.width() != wave.width
                || header.float() != wave.float
                || header.total.is_some_and(|n| n != wave.frames)
                || self.frames + count as u64 > wave.frames
            {
                return Err(invalid());
            }
            frames = count;
            let (samples, sample_rate) =
                model::decode(&header, &bytes[HEADER_LEN..], self.control)?;
            if samples.len() != frames * member_channels
                || sample_rate.is_some_and(|rate| rate != wave.rate)
            {
                return Err(invalid());
            }
            members.push((samples, member_channels));
            if header.last() {
                if channels != wave.channels {
                    return Err(invalid());
                }
                let audio_start = output.len();
                output
                    .try_reserve_exact(frames * channels * wave.width)
                    .map_err(limit)?;
                for frame in 0..frames {
                    if frame & 1023 == 0 {
                        self.control.check().map_err(io::Error::other)?;
                    }
                    for (samples, width) in &members {
                        for &sample in &samples[frame * width..(frame + 1) * width] {
                            wave.write_sample(sample, &mut output)?;
                        }
                    }
                }
                self.md5.update(&output[audio_start..]);
                self.frames += frames as u64;
                self.pending = Cursor::new(output);
                return Ok(());
            }
        }
        let wave = self.wave.as_ref().ok_or_else(invalid)?;
        let size_without_pad = self.prefix_size + wave.audio_size + self.suffix.len() as u64;
        let padding = if size_without_pad == self.expected {
            0
        } else {
            wave.audio_size & 1
        };
        if !members.is_empty()
            || self.frames != wave.frames
            || size_without_pad + padding != self.expected
            || self
                .expected_md5
                .is_some_and(|expected| self.md5.clone().finalize().as_slice() != expected)
        {
            return Err(invalid());
        }
        self.ended = true;
        let mut trailer = std::mem::take(&mut self.suffix);
        if padding != 0 {
            trailer.try_reserve_exact(1).map_err(limit)?;
            // The reference encoder omits RIFF's zero pad byte from the trailer.
            trailer.insert(0, 0);
        }
        self.pending = Cursor::new(trailer);
        Ok(())
    }
}

impl<R: Read> Read for WavPackReader<'_, R> {
    fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
        if output.is_empty() {
            return Ok(0);
        }
        if self.failed {
            return Err(invalid());
        }
        if self.pending.position() == self.pending.get_ref().len() as u64
            && !self.ended
            && let Err(error) = self.prepare()
        {
            self.failed = true;
            return Err(error);
        }
        self.pending.read(output)
    }
}

struct Wave {
    channels: usize,
    width: usize,
    rate: u32,
    float: bool,
    frames: u64,
    audio_size: u64,
}

impl Wave {
    fn parse(bytes: &[u8], expected: u64) -> io::Result<Self> {
        let Some([b'R', b'I', b'F', b'F', size @ .., b'W', b'A', b'V', b'E']) = bytes.get(..12)
        else {
            return Err(unsupported());
        };
        let riff_end = u64::from(le32(size)) + 8;
        let mut chunks = &bytes[12..];
        let mut format: Option<Self> = None;
        while let Some((header, rest)) = chunks.split_first_chunk::<8>() {
            let size = le32(&header[4..]);
            if &header[..4] == b"data" {
                let end = bytes.len() as u64 + u64::from(size);
                if !rest.is_empty() || end > riff_end || riff_end > expected {
                    return Err(invalid());
                }
                let mut wave = format.ok_or_else(invalid)?;
                let align = (wave.width * wave.channels) as u64;
                if !u64::from(size).is_multiple_of(align) {
                    return Err(invalid());
                }
                wave.frames = u64::from(size) / align;
                wave.audio_size = u64::from(size);
                return Ok(wave);
            }
            let (payload, tail) = rest.split_at_checked(size as usize).ok_or_else(invalid)?;
            chunks = tail.get((size & 1) as usize..).ok_or_else(invalid)?;
            if &header[..4] == b"fmt " {
                if format.is_some() {
                    return Err(invalid());
                }
                format = Some(Self::format(payload)?);
            }
        }
        Err(invalid())
    }

    fn format(bytes: &[u8]) -> io::Result<Self> {
        let header = bytes.first_chunk::<16>().ok_or_else(invalid)?;
        let format = le16(&header[..2]);
        let encoding = if format == 0xfffe {
            let extension = bytes.get(16..40).ok_or_else(invalid)?;
            if le16(extension) < 22
                || extension[10..] != [0, 0, 0, 0, 0x10, 0, 0x80, 0, 0, 0xaa, 0, 0x38, 0x9b, 0x71]
            {
                return Err(unsupported());
            }
            le16(&extension[8..10])
        } else {
            format
        };
        let channels = usize::from(le16(&header[2..4]));
        let rate = le32(&header[4..8]);
        let width = usize::from(le16(&header[14..16]).div_ceil(8));
        if !(1..=MAX_CHANNELS).contains(&channels)
            || !(1..=4).contains(&width)
            || !matches!(encoding, 1 | 3)
            || (encoding == 3 && width != 4)
        {
            return Err(unsupported());
        }
        let align = channels * width;
        if rate == 0
            || usize::from(le16(&header[12..14])) != align
            || rate.checked_mul(align as u32) != Some(le32(&header[8..12]))
        {
            return Err(invalid());
        }
        Ok(Self {
            channels,
            width,
            rate,
            float: encoding == 3,
            frames: 0,
            audio_size: 0,
        })
    }

    fn write_sample(&self, sample: i32, bytes: &mut Vec<u8>) -> io::Result<()> {
        if self.width < 4 {
            let maximum = 1i32 << (8 * self.width - 1);
            if !(-maximum..maximum).contains(&sample) {
                return Err(invalid());
            }
        }
        let sample = if self.width == 1 {
            sample + 128
        } else {
            sample
        };
        bytes.extend_from_slice(&sample.to_le_bytes()[..self.width]);
        Ok(())
    }
}

fn verify_block_checksum(prefix: &[u8], checksum: &[u8]) -> io::Result<()> {
    let folded = prefix
        .as_chunks::<2>()
        .0
        .iter()
        .fold(u32::MAX, |sum, word| {
            sum.wrapping_mul(3).wrapping_add(u32::from(le16(word)))
        });
    let correct = match checksum.len() {
        2 => (folded ^ (folded >> 16)) as u16 == le16(checksum),
        4 => folded == le32(checksum),
        _ => false,
    };
    correct.then_some(()).ok_or_else(invalid)
}

fn append_wrapper(buffer: &mut Vec<u8>, bytes: &[u8]) -> io::Result<()> {
    if buffer.len() + bytes.len() > MAX_WRAPPER {
        return Err(io::Error::other(ScanError::Limit));
    }
    buffer.try_reserve(bytes.len()).map_err(limit)?;
    buffer.extend_from_slice(bytes);
    Ok(())
}

fn le16(data: &[u8]) -> u16 {
    u16::from_le_bytes([data[0], data[1]])
}

fn le32(data: &[u8]) -> u32 {
    u32::from_le_bytes([data[0], data[1], data[2], data[3]])
}

fn invalid() -> io::Error {
    io::ErrorKind::InvalidData.into()
}

fn unsupported() -> io::Error {
    io::ErrorKind::Unsupported.into()
}

fn limit(_: std::collections::TryReserveError) -> io::Error {
    io::Error::other(ScanError::Limit)
}
