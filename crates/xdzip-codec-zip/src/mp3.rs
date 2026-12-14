//! Lossless ZIP method 94 reconstruction of MPEG-1 Layer III streams.

mod codebooks;
mod control;
mod granule;
mod model;
mod mpeg;

use self::{
    control::Control,
    granule::{Scales, Spectral},
    model::{Ppm, Range},
    mpeg::{Bits, Reservoir},
};
use std::io::{self, BufRead, BufReader, Read, Take};
use xdzip_codec_api::{Cancellation, ScanError};

const SAMPLE_RATES: [usize; 3] = [44100, 48000, 32000];
const BITRATES: [usize; 15] = [
    0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320,
];

#[derive(Clone, Copy)]
struct Header {
    rate: usize,
    mode: usize,
    bitrate: usize,
    frames: usize,
    source_flags: u8,
    media_flags: u8,
    reservoir_flags: u8,
}

impl Header {
    fn read(input: &mut impl Read, size: u64) -> io::Result<Self> {
        let mut data = [0; 11];
        input.read_exact(&mut data)?;
        if data[..3] != [b'M', b'S', 10] {
            return Err(unsupported());
        }
        let header = Self {
            rate: usize::from(data[3] >> 6),
            mode: usize::from((data[3] >> 4) & 3),
            bitrate: usize::from(data[3] & 15),
            frames: u32::from_be_bytes(data[7..11].try_into().unwrap()) as usize,
            source_flags: data[4],
            media_flags: data[5],
            reservoir_flags: data[6],
        };
        if data[6] & 31 != 0
            || header.rate >= 3
            || header.bitrate >= 15
            || header.frames == 0
            || header.frames as u64 > size / 96
        {
            return Err(invalid());
        }
        if header.frames > 500_000 {
            return Err(limit());
        }
        Ok(header)
    }

    fn channels(self) -> usize {
        if self.mode == 3 { 1 } else { 2 }
    }
    fn side_bytes(self) -> usize {
        if self.mode == 3 { 17 } else { 32 }
    }
    fn crc_bytes(self) -> usize {
        2 * usize::from(self.media_flags & 0x80 != 0)
    }
    fn frame_bytes(self, bitrate: usize) -> usize {
        144_000 * BITRATES[bitrate] / SAMPLE_RATES[self.rate]
    }
}

#[derive(Clone, Copy, Default)]
struct Granule {
    gain: u8,
    scale: u8,
    switched: bool,
    window: u8,
    subgain: [u8; 3],
    share: u8,
    region: [u8; 2],
    boundaries: [u16; 3],
    tables: [u8; 3],
    quad_table: u8,
    pre: u8,
    coarse: u8,
    big_pairs: u16,
    bits: u16,
}

pub(crate) struct Reader<'a, R, F> {
    header: Header,
    input: Option<Range<BufReader<Take<R>>>>,
    control: &'a Cancellation,
    work: F,
    side: Control,
    next_frame: usize,
    repairs: Vec<u8>,
    suffix: Vec<u8>,
    ready: Vec<u8>,
    emitted: usize,
    scales: Scales,
    spectral: Spectral,
    ancillary: Ancillary,
    reservoir: Reservoir,
}

impl<'a, R: Read, F: FnMut(u64) -> io::Result<()>> Reader<'a, R, F> {
    pub(crate) fn new(
        source: R,
        packed: u64,
        size: u64,
        control: &'a Cancellation,
        mut work: F,
    ) -> io::Result<Self> {
        let mut source = BufReader::new(source.take(packed));
        let header = Header::read(&mut source, size)?;
        let mut repairs = Vec::new();
        if header.reservoir_flags & 0x20 != 0 {
            let mut count = [0];
            source.read_exact(&mut count)?;
            let count = usize::from(count[0]);
            if count > header.frames {
                return Err(invalid());
            }
            repairs.resize(count * (2 + 8 * header.channels()), 0);
            source.read_exact(&mut repairs)?;
        }
        let mut input = Range::new(source)?;
        let mut metadata = Ppm::new(257, 0, 0, 1);
        let ready = if header.media_flags & 2 != 0 {
            tag(&mut input, &mut metadata, control, &mut work, size)?
        } else {
            Vec::new()
        };
        let suffix = if header.media_flags & 1 != 0 {
            tag(
                &mut input,
                &mut metadata,
                control,
                &mut work,
                size - ready.len() as u64,
            )?
        } else {
            Vec::new()
        };
        let side = Control::read(&mut input, header, control, &mut work)?;
        Ok(Self {
            header,
            input: Some(input),
            control,
            work,
            side,
            next_frame: 0,
            repairs,
            suffix,
            ready,
            emitted: 0,
            scales: Scales::new(header.channels()),
            spectral: Spectral::new(header),
            ancillary: Ancillary::new(),
            reservoir: Reservoir::default(),
        })
    }

    fn refill(&mut self) -> io::Result<()> {
        self.ready.clear();
        self.emitted = 0;
        if self.next_frame == self.header.frames {
            if let Some(input) = self.input.take() {
                if !self.reservoir.is_empty() || !input.into_inner().fill_buf()?.is_empty() {
                    return Err(invalid());
                }
                std::mem::swap(&mut self.suffix, &mut self.ready);
            }
            return Ok(());
        }
        let frame = self.next_frame;
        let header = self.header;
        let input = self.input.as_mut().ok_or_else(invalid)?;
        self.control.check().map_err(io::Error::other)?;
        (self.work)(16384 * header.channels() as u64)?;
        let mut whole = Bits::default();
        let mut granules = [[Granule::default(); 2]; 2];
        for step in 0..2 {
            let first_short = self.side.channel[0][frame * 2 + step].window == 2;
            for (channel, grain) in granules[..header.channels()].iter_mut().enumerate() {
                let offset = frame * 2;
                let share = self.side.channel[channel][offset].share;
                let mut item = self.side.channel[channel][offset + step];
                let values = self.scales.read(input, &item, channel, step == 1, share)?;
                let end = self.scales.bound(input, &mut item, channel)?;
                let flags = self.side.flags[frame];
                let spectrum =
                    self.spectral
                        .read(input, &item, end, channel, first_short, flags.middle)?;
                let start = whole.count;
                whole.scalefactors(&item, values, step == 1, share)?;
                whole.spectrum(&item, &spectrum, end)?;
                item.bits = (whole.count - start).try_into().map_err(|_| invalid())?;
                if item.bits > 4095 {
                    return Err(invalid());
                }
                grain[step] = item;
            }
        }
        let flags = self.side.flags[frame];
        let start = self.ancillary.reservoir;
        let (bitrate, bytes) = self.ancillary.append(
            input,
            &mut whole,
            header,
            flags.padding,
            frame + 1 == header.frames,
        )?;
        let repair_width = 2 + 8 * header.channels();
        let repair = self
            .repairs
            .get(frame * repair_width..(frame + 1) * repair_width);
        let (side, offset) = mpeg::header_bytes(
            header,
            granules,
            bitrate,
            flags.padding,
            flags.middle,
            start,
            repair,
        )?;
        self.reservoir.add(side, bytes, offset, whole)?;
        self.reservoir.emit(&mut self.ready);
        self.next_frame += 1;
        Ok(())
    }
}

impl<R: Read, F: FnMut(u64) -> io::Result<()>> Read for Reader<'_, R, F> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let mut written = 0;
        while written < out.len() {
            if self.emitted == self.ready.len() {
                if self.input.is_none() {
                    break;
                }
                self.refill()?;
            }
            let rest = &self.ready[self.emitted..];
            let count = rest.len().min(out.len() - written);
            out[written..written + count].copy_from_slice(&rest[..count]);
            self.emitted += count;
            written += count;
        }
        Ok(written)
    }
}

fn tag<R: Read>(
    input: &mut Range<R>,
    model: &mut Ppm,
    control: &Cancellation,
    work: &mut impl FnMut(u64) -> io::Result<()>,
    available: u64,
) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let maximum = available.min(16 << 20) as usize;
    loop {
        if bytes.len().is_multiple_of(4096) {
            control.check().map_err(io::Error::other)?;
            work(4096)?;
        }
        let byte = model.read(input)?;
        if byte == 256 {
            return Ok(bytes);
        }
        if bytes.len() >= maximum {
            return Err(limit());
        }
        bytes.try_reserve(1).map_err(|_| limit())?;
        bytes.push(byte as u8);
    }
}

struct Ancillary {
    reservoir: usize,
    bitrate: Ppm,
    amount: Ppm,
    last_amount: usize,
    control: [u16; 2],
    raw: [[u16; 2]; 256],
    alternating: bool,
    constant: Option<u8>,
    text: Vec<u8>,
}

impl Ancillary {
    fn new() -> Self {
        Self {
            reservoir: 0,
            bitrate: Ppm::new(16, 16, 1, 20),
            amount: Ppm::new(256, 256, 1, 257),
            last_amount: 0,
            control: [1; 2],
            raw: [[1; 2]; 256],
            alternating: false,
            constant: None,
            text: b"LAME".to_vec(),
        }
    }

    fn append<R: Read>(
        &mut self,
        input: &mut Range<R>,
        output: &mut Bits,
        header: Header,
        padding: usize,
        last: bool,
    ) -> io::Result<(usize, usize)> {
        let main = output.count.div_ceil(8);
        let bitrate = if header.bitrate != 0 {
            header.bitrate
        } else {
            let rank = if main == 0 {
                0
            } else {
                (1..15)
                    .find(|&bitrate| main < header.frame_bytes(bitrate))
                    .unwrap_or(15)
            };
            self.bitrate.contextual(input, &[rank])?
        };
        if !(1..=14).contains(&bitrate) {
            return Err(invalid());
        }
        let size = header.frame_bytes(bitrate) + padding;
        let capacity = size - 4 - header.crc_bytes() - header.side_bytes();
        let left = (capacity + self.reservoir)
            .checked_sub(main)
            .ok_or_else(invalid)?;
        let count = if header.reservoir_flags & 0x80 == 0 || last {
            left
        } else {
            let mut sum = left.saturating_sub(511);
            loop {
                self.last_amount = self.amount.contextual(input, &[self.last_amount])?;
                sum += self.last_amount;
                if sum > left {
                    return Err(invalid());
                }
                if self.last_amount != 255 {
                    break sum;
                }
            }
        };
        self.reservoir = left - count;
        if self.reservoir > 511 {
            return Err(invalid());
        }
        let bits = (main + count) * 8 - output.count;
        self.padding(input, output, bits)?;
        Ok((bitrate, size))
    }

    fn padding<R: Read>(
        &mut self,
        input: &mut Range<R>,
        output: &mut Bits,
        count: usize,
    ) -> io::Result<()> {
        let predict = input.bit(&mut self.control, 511, true)? != 0;
        let full = count / 8;
        let mut actual = Bits::default();
        let mut history = 255;
        let fill = if self.alternating { 0xaa } else { 0x55 };
        if self.constant.is_none() {
            self.alternating ^= !count.is_multiple_of(2);
        }
        for i in 0..count {
            let value = if predict {
                let index = i / 8;
                let byte = match self.constant {
                    Some(byte) => byte,
                    None if index < full.min(4) => b"LAME"[index],
                    None if full >= 8 && index < full => {
                        self.text.get(index).copied().unwrap_or(fill)
                    }
                    None => fill,
                };
                usize::from(byte >> (7 - i % 8) & 1)
            } else {
                input.bit(&mut self.raw[history], 511, true)?
            };
            history = ((history << 1) | value) & 255;
            if !predict {
                actual.put(value, 1)?;
            }
            output.put(value, 1)?;
        }
        if !predict {
            if full >= 8 && actual.bytes.starts_with(b"LAME") {
                self.text.truncate(4);
                for &byte in &actual.bytes[4..full.min(20)] {
                    if matches!(byte, 0xaa | 0x55) {
                        self.alternating = byte == 0xaa;
                        break;
                    }
                    self.text.push(byte);
                }
            } else if full > 0 {
                self.constant = actual
                    .bytes
                    .first()
                    .copied()
                    .filter(|byte| matches!(byte, 0 | 255));
            } else if count > 1 {
                let mask = 255u8 << (8 - count);
                self.constant = match actual.bytes[0] & mask {
                    0 => Some(0),
                    value if value == mask => Some(255),
                    _ => None,
                };
            } else {
                self.constant = None;
            }
        }
        Ok(())
    }
}

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid ZIPX MP3 payload")
}
fn unsupported() -> io::Error {
    io::Error::new(io::ErrorKind::Unsupported, "unsupported ZIPX MP3 profile")
}
fn limit() -> io::Error {
    io::Error::other(ScanError::Limit)
}
