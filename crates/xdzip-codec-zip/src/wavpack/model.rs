//! Sample decoding for lossless WavPack PCM blocks.
mod precision;
mod words;

use super::{invalid, le16, le32, limit, unsupported};
use precision::Precision;
use std::io;
use words::{Bits, Residuals, signed_exponent};
use xdzip_codec_api::Cancellation;

pub(super) const HEADER_LEN: usize = 32;
const JOINT_STEREO: u32 = 1 << 4;
const INT32: u32 = 1 << 8;
const FALSE_STEREO: u32 = 1 << 30;
const RATES: [u32; 15] = [
    6000, 8000, 9600, 11025, 12000, 16000, 22050, 24000, 32000, 44100, 48000, 64000, 88200, 96000,
    192000,
];

pub(super) struct Header {
    pub length: u64,
    pub samples: u32,
    pub index: u64,
    pub total: Option<u64>,
    flags: u32,
    crc: u32,
}

impl Header {
    pub(super) fn parse(bytes: &[u8; HEADER_LEN]) -> io::Result<Self> {
        if &bytes[..4] != b"wvpk" {
            return Err(invalid());
        }
        let length = u64::from(le32(&bytes[4..8])) + 8;
        if length < HEADER_LEN as u64 || length & 1 != 0 {
            return Err(invalid());
        }
        if !(0x402..=0x410).contains(&le16(&bytes[8..10])) {
            return Err(unsupported());
        }
        // Classic RIFF length limits keep ZIP's original sample indices in 32 bits.
        let total = le32(&bytes[12..16]);
        if bytes[10] != 0 || (total != u32::MAX && bytes[11] != 0) {
            return Err(unsupported());
        }
        Ok(Self {
            length,
            samples: le32(&bytes[20..24]),
            index: u64::from(le32(&bytes[16..20])),
            total: (total != u32::MAX).then_some(u64::from(total)),
            flags: le32(&bytes[24..28]),
            crc: le32(&bytes[28..32]),
        })
    }

    pub(super) fn width(&self) -> usize {
        (self.flags & 3) as usize + 1
    }

    pub(super) fn channels(&self) -> usize {
        if self.flags & 4 != 0 { 1 } else { 2 }
    }

    pub(super) fn lossy_or_dsd(&self) -> bool {
        self.flags & ((1 << 3) | (1 << 31)) != 0
    }

    pub(super) fn float(&self) -> bool {
        self.flags & (1 << 7) != 0
    }

    pub(super) fn first(&self) -> bool {
        self.flags & (1 << 11) != 0
    }

    pub(super) fn last(&self) -> bool {
        self.flags & (1 << 12) != 0
    }

    pub(super) fn has_block_check(&self) -> bool {
        self.flags & (1 << 28) != 0
    }
}

pub(super) struct Metadata<'a> {
    pub id: u8,
    pub payload: &'a [u8],
}

impl<'a> Metadata<'a> {
    pub(super) fn parse(bytes: &'a [u8]) -> io::Result<(Self, &'a [u8])> {
        let (&flags, rest) = bytes.split_first().ok_or_else(invalid)?;
        let (words, rest) = if flags & 0x80 != 0 {
            let (size, rest) = rest.split_first_chunk::<3>().ok_or_else(invalid)?;
            (u32::from_le_bytes([size[0], size[1], size[2], 0]), rest)
        } else {
            let (&size, rest) = rest.split_first().ok_or_else(invalid)?;
            (u32::from(size), rest)
        };
        let padded = (2 * words) as usize;
        let length = padded
            .checked_sub(usize::from(flags & 0x40 != 0))
            .ok_or_else(invalid)?;
        let (payload, rest) = rest.split_at_checked(padded).ok_or_else(invalid)?;
        Ok((
            Self {
                id: flags & 0x3f,
                payload: &payload[..length],
            },
            rest,
        ))
    }
}

pub(super) fn decode(
    header: &Header,
    mut bytes: &[u8],
    control: &Cancellation,
) -> io::Result<(Vec<i32>, Option<u32>)> {
    let false_stereo = header.flags & FALSE_STEREO != 0;
    let channels = if false_stereo { 1 } else { header.channels() };
    let mut fields: [Option<&[u8]>; 16] = [None; 16];
    let mut extra = None;
    let mut rate = RATES.get(((header.flags >> 23) & 15) as usize).copied();
    while !bytes.is_empty() {
        let (record, remaining) = Metadata::parse(bytes)?;
        bytes = remaining;
        match record.id {
            2..=5 | 8..=10 => {
                if fields[usize::from(record.id)]
                    .replace(record.payload)
                    .is_some()
                {
                    return Err(invalid());
                }
            }
            0x0c | 0x2c => {
                if extra.replace((record.payload, record.id == 0x2c)).is_some() {
                    return Err(invalid());
                }
            }
            0x27 => {
                let [a, b, c] = <[u8; 3]>::try_from(record.payload).map_err(|_| invalid())?;
                rate = Some(u32::from_le_bytes([a, b, c, 0]));
            }
            _ => {}
        }
    }
    let mut stages = predictors(fields[2], fields[3], fields[4], channels)?;
    let mut words = Residuals::new(fields[5].ok_or_else(invalid)?, channels)?;
    let mut stream = Bits::new(fields[10].ok_or_else(invalid)?);
    let mut crc = u32::MAX;
    let shift = (header.flags >> 13) & 31;
    let profile = if header.float() {
        fields[8]
    } else if header.flags & INT32 != 0 {
        fields[9]
    } else {
        None
    };
    if profile.is_none() && (header.float() || header.flags & INT32 != 0) {
        return Err(invalid());
    }
    let mut precision = Precision::new(header.float(), shift, profile, extra)?;
    let mut samples = Vec::new();
    samples
        .try_reserve_exact(header.samples as usize * header.channels())
        .map_err(limit)?;
    for frame in 0..header.samples {
        if frame & 1023 == 0 {
            control.check().map_err(io::Error::other)?;
        }
        let mut values = [words.next(0, &mut stream)?, 0];
        if channels == 2 {
            values[1] = words.next(1, &mut stream)?;
        }
        for stage in &mut stages {
            stage.restore(&mut values, channels, frame);
        }
        if channels == 2 && header.flags & JOINT_STEREO != 0 {
            values[1] = values[1].wrapping_sub(values[0] >> 1);
            values[0] = values[0].wrapping_add(values[1]);
        }
        for value in &values[..channels] {
            crc = crc.wrapping_mul(3).wrapping_add(*value as u32);
            samples.push(precision.restore(*value)?);
        }
        if false_stereo {
            samples.push(*samples.last().ok_or_else(invalid)?);
        }
    }
    if crc != header.crc || words.has_unconsumed_zero_run() || !precision.check() {
        return Err(invalid());
    }
    Ok((samples, rate))
}

struct Predictor {
    term: i8,
    delta: i32,
    weight: [i32; 2],
    history: [[i32; 8]; 2],
}

fn predictors(
    terms: Option<&[u8]>,
    weights: Option<&[u8]>,
    history: Option<&[u8]>,
    channels: usize,
) -> io::Result<Vec<Predictor>> {
    let terms = terms.unwrap_or_default();
    if terms.len() > 16 {
        return Err(invalid());
    }
    let mut stages = Vec::with_capacity(terms.len());
    for byte in terms.iter().rev() {
        let term = (byte & 31) as i8 - 5;
        if !matches!(term, -3..=-1 | 1..=8 | 17 | 18) || (channels == 1 && term < 0) {
            return Err(invalid());
        }
        stages.push(Predictor {
            term,
            delta: i32::from(byte >> 5),
            weight: [0; 2],
            history: [[0; 8]; 2],
        });
    }
    let weights = weights.unwrap_or_default();
    if weights.len() > stages.len() * channels || !weights.len().is_multiple_of(channels) {
        return Err(invalid());
    }
    for (stage, weights) in stages.iter_mut().rev().zip(weights.chunks_exact(channels)) {
        for (weight, &byte) in stage.weight.iter_mut().zip(weights) {
            let scaled = i32::from(byte as i8) * 8;
            *weight = scaled + if scaled > 0 { (scaled + 64) >> 7 } else { 0 };
        }
    }
    let mut data = history.unwrap_or_default();
    for stage in stages.iter_mut().rev() {
        if data.is_empty() {
            break;
        }
        if stage.term > 8 {
            for channel in &mut stage.history[..channels] {
                for value in &mut channel[..2] {
                    *value = take_log(&mut data)?;
                }
            }
        } else if stage.term < 0 {
            stage.history[0][0] = take_log(&mut data)?;
            stage.history[1][0] = take_log(&mut data)?;
        } else {
            for slot in 0..stage.term as usize {
                for channel in &mut stage.history[..channels] {
                    channel[slot] = take_log(&mut data)?;
                }
            }
        }
    }
    if !data.is_empty() {
        return Err(invalid());
    }
    Ok(stages)
}

fn take_log(data: &mut &[u8]) -> io::Result<i32> {
    let (word, remainder) = data.split_first_chunk::<2>().ok_or_else(invalid)?;
    *data = remainder;
    signed_exponent(i16::from_le_bytes(*word))
}

impl Predictor {
    fn restore(&mut self, sample: &mut [i32; 2], channels: usize, frame: u32) {
        match self.term {
            -3..=-1 => self.cross_channel(sample),
            17 | 18 => {
                for (channel, value) in sample[..channels].iter_mut().enumerate() {
                    let [last, previous, ..] = self.history[channel];
                    let slope = last.wrapping_sub(previous);
                    let prediction = if self.term == 17 {
                        last.wrapping_add(slope)
                    } else {
                        last.wrapping_add(slope >> 1)
                    };
                    let output = self.combine(channel, prediction, *value);
                    self.history[channel][1] = last;
                    self.history[channel][0] = output;
                    *value = output;
                }
            }
            _ => {
                let current = frame as usize & 7;
                let next = (current + self.term as usize) & 7;
                for (channel, value) in sample[..channels].iter_mut().enumerate() {
                    let output = self.combine(channel, self.history[channel][current], *value);
                    self.history[channel][next] = output;
                    *value = output;
                }
            }
        }
    }

    fn cross_channel(&mut self, values: &mut [i32; 2]) {
        match self.term {
            -1 => {
                values[0] = self.combine(0, self.history[0][0], values[0]);
                values[1] = self.combine(1, values[0], values[1]);
                self.history[0][0] = values[1];
            }
            -2 => {
                values[1] = self.combine(1, self.history[1][0], values[1]);
                values[0] = self.combine(0, values[1], values[0]);
                self.history[1][0] = values[0];
            }
            _ => {
                values[0] = self.combine(0, self.history[0][0], values[0]);
                values[1] = self.combine(1, self.history[1][0], values[1]);
                self.history[0][0] = values[1];
                self.history[1][0] = values[0];
            }
        }
    }

    fn combine(&mut self, channel: usize, predictor: i32, residual: i32) -> i32 {
        let weight = &mut self.weight[channel];
        let estimate = ((i64::from(*weight) * i64::from(predictor) + 512) >> 10) as i32;
        if predictor != 0 && residual != 0 {
            let change = if (predictor ^ residual) < 0 {
                -self.delta
            } else {
                self.delta
            };
            *weight += change;
            if self.term < 0 {
                *weight = (*weight).clamp(-1024, 1024);
            }
        }
        residual.wrapping_add(estimate)
    }
}
