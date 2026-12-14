//! MPEG scalefactors and spectral Huffman symbols.
use super::{
    Granule, Header, invalid,
    model::{Ppm, Range},
};
use std::io::{self, Read};

pub(super) const SCALE_WIDTH: [[usize; 2]; 16] = [
    [0, 0],
    [0, 1],
    [0, 2],
    [0, 3],
    [3, 0],
    [1, 1],
    [1, 2],
    [1, 3],
    [2, 1],
    [2, 2],
    [2, 3],
    [3, 1],
    [3, 2],
    [3, 3],
    [4, 2],
    [4, 3],
];
pub(super) const MAXIMA: [usize; 32] = [
    0, 1, 2, 2, 0, 3, 3, 5, 5, 5, 7, 7, 7, 15, 0, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15,
    15, 15, 15, 15, 15,
];
pub(super) const LINBITS: [usize; 32] = [
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 2, 3, 4, 6, 8, 10, 13, 4, 5, 6, 7, 8, 9, 11,
    13,
];
pub(super) fn codebook(i: usize) -> usize {
    match i {
        16..=23 => 16,
        24..=31 => 24,
        _ => i,
    }
}

pub(super) struct Scales {
    models: Vec<Ppm>,
    long: [[u8; 21]; 2],
    short: [[u8; 12]; 2],
    bound: Ppm,
    damaged: Ppm,
    last: [usize; 2],
}

impl Scales {
    pub fn new(channels: usize) -> Self {
        let models = (0..channels * 40)
            .map(|i| Ppm::new(2 << ((i / 10) % 4), 16, 2, 300))
            .collect();
        Self {
            models,
            long: [[0; 21]; 2],
            short: [[0; 12]; 2],
            bound: Ppm::new(146, 146, 1, 147),
            damaged: Ppm::new(289, 0, 0, 1),
            last: [0; 2],
        }
    }

    pub fn read<R: Read>(
        &mut self,
        input: &mut Range<R>,
        item: &Granule,
        channel: usize,
        second: bool,
        share: u8,
    ) -> io::Result<[u8; 36]> {
        let mut values = [0; 36];
        let widths = SCALE_WIDTH[usize::from(item.scale)];
        let base = 40 * channel;
        if item.window == 2 {
            let history = &mut self.short[channel];
            for window in values.as_chunks_mut::<12>().0 {
                let mut previous = 0;
                for (group, width) in widths.into_iter().enumerate() {
                    if width != 0 {
                        let model = &mut self.models[base + (width - 1) * 10 + 8 + group];
                        for i in group * 6..group * 6 + 6 {
                            previous =
                                model.contextual(input, &[previous, usize::from(history[i])])?;
                            if previous >= 1 << width {
                                return Err(invalid());
                            }
                            window[i] = previous as u8;
                        }
                    }
                }
                *history = *window;
            }
        } else {
            let history = &mut self.long[channel];
            let mut previous = 0;
            let bounds = [0, 6, 11, 16, 21];
            for group in 0..4 {
                let group_slice = bounds[group]..bounds[group + 1];
                let shared = share & (8 >> group) != 0;
                let width = widths[group / 2];
                if second && shared {
                    values[group_slice.clone()].copy_from_slice(&history[group_slice.clone()]);
                    previous = usize::from(values[group_slice.end - 1]);
                } else if width == 0 {
                    previous = 0;
                } else {
                    let model =
                        &mut self.models[base + (width - 1) * 10 + group + 4 * usize::from(shared)];
                    for i in group_slice {
                        previous = model.contextual(input, &[previous, usize::from(history[i])])?;
                        if previous >= 1 << width {
                            return Err(invalid());
                        }
                        values[i] = previous as u8;
                    }
                }
            }
            history.copy_from_slice(&values[..21]);
        }
        Ok(values)
    }

    pub fn bound<R: Read>(
        &mut self,
        input: &mut Range<R>,
        item: &mut Granule,
        channel: usize,
    ) -> io::Result<usize> {
        let short = item.window == 2;
        let context = if short { 145 } else { self.last[channel] };
        let symbol = self.bound.contextual(input, &[context])?;
        let big = usize::from(item.boundaries[2]);
        if symbol == 145 {
            let pairs = self.damaged.read(input)?;
            let end = big.checked_sub(2 * pairs).ok_or_else(invalid)?;
            for edge in &mut item.boundaries {
                *edge = (*edge).min(end as u16);
            }
            Ok(end)
        } else {
            let end = 4 * symbol + (big % 4);
            if end < big || end > 576 {
                return Err(invalid());
            }
            if !short {
                self.last[channel] = symbol;
            }
            Ok(end)
        }
    }
}

#[derive(Clone, Copy)]
struct Temporal {
    magnitude: [u8; 576],
    sign: [u8; 576],
    width: [u8; 576],
}
const EMPTY: Temporal = Temporal {
    magnitude: [0; 576],
    sign: [0; 576],
    width: [0; 576],
};

pub(super) struct Spectrum {
    pub values: [i16; 576],
    pub stuffing: Vec<u8>,
}

struct Models {
    pairs: Vec<Ppm>,
    signs: [[[u16; 2]; 16]; 16],
    quads: [[[[u16; 2]; 16]; 16]; 2],
}

impl Models {
    fn new() -> Self {
        Self {
            pairs: MAXIMA
                .iter()
                .map(|&max| Ppm::new(max + 1, 16, 2, 290))
                .collect(),
            signs: [[[1; 2]; 16]; 16],
            quads: [[[[1; 2]; 16]; 16]; 2],
        }
    }
}

pub(super) struct Spectral {
    joint: bool,
    model: [Vec<Models>; 2],
    past: [[Temporal; 2]; 2],
    preceding: [Temporal; 2],
    retained: [[u8; 576]; 2],
    widths: [Vec<Ppm>; 2],
    remainder: [[[u16; 2]; 16]; 16],
    stuffing: Ppm,
    stuffing_bits: [[u16; 2]; 16],
    last_stuffing: usize,
    last_bit: usize,
}

impl Spectral {
    pub fn new(header: Header) -> Self {
        let joint = header.channels() == 2 && header.mode < 2;
        Self {
            joint,
            model: std::array::from_fn(|ch| {
                let groups = if ch == 1 && joint { 8 } else { 2 };
                (0..groups).map(|_| Models::new()).collect()
            }),
            past: [[EMPTY; 2]; 2],
            preceding: [EMPTY; 2],
            retained: [[0; 576]; 2],
            widths: std::array::from_fn(|_| (0..14).map(|i| Ppm::new(i + 1, 14, 1, 15)).collect()),
            remainder: [[[1; 2]; 16]; 16],
            stuffing: Ppm::new(16, 16, 1, 17),
            stuffing_bits: [[1; 2]; 16],
            last_stuffing: 0,
            last_bit: 0,
        }
    }

    pub fn read<R: Read>(
        &mut self,
        input: &mut Range<R>,
        item: &Granule,
        end: usize,
        channel: usize,
        first_short: bool,
        middle: usize,
    ) -> io::Result<Spectrum> {
        let short = usize::from(item.window == 2);
        let cross = self.joint && channel == 1;
        let context = if cross {
            short | (middle << 1) | ((short ^ usize::from(first_short)) << 2)
        } else {
            short
        };
        let model = &mut self.model[channel][context];
        let previous = if cross {
            &self.preceding[short]
        } else {
            &self.past[channel][short]
        };
        let mut temporal = EMPTY;
        let mut spectrum = Spectrum {
            values: [0; 576],
            stuffing: Vec::new(),
        };
        let mut running = 0;
        let mut pattern = 0;
        let big = usize::from(item.boundaries[2]);
        if end < big || !(end - big).is_multiple_of(4) {
            return Err(invalid());
        }
        for i in (big..end).rev() {
            let mag = usize::from(previous.magnitude[i]);
            let val = input.bit(
                &mut model.quads[usize::from(item.quad_table)][pattern][mag],
                511,
                true,
            )?;
            pattern = ((pattern << 1) | val) & 15;
            running = (2 * val + running).div_ceil(3);
            let negative = if val != 0 {
                input.bit(
                    &mut model.signs[mag][usize::from(previous.sign[i])],
                    511,
                    true,
                )?
            } else {
                0
            };
            temporal.magnitude[i] = val as u8;
            temporal.sign[i] = negative as u8;
            spectrum.values[i] = signed(val, negative);
        }
        let mut high = big;
        for region in (0..3).rev() {
            let low = if region == 0 {
                0
            } else {
                usize::from(item.boundaries[region - 1])
            };
            if high <= low {
                continue;
            }
            let book = usize::from(item.tables[region]);
            if matches!(book, 4 | 14) {
                return Err(invalid());
            }
            if book == 0 {
                running = 0;
                // Version 1.0 leaves the boundary coefficient in the model
                // of the preceding region after a table-zero run.
                high = low + 1;
                continue;
            }
            for i in (low..high).rev() {
                let prior = usize::from(previous.magnitude[i]);
                let value = model.pairs[codebook(book)].contextual(input, &[running, prior])?;
                running = (2 * value + running).div_ceil(3);
                let mut magnitude = value;
                temporal.magnitude[i] = value as u8;
                if value != 0 {
                    let sign = input.bit(
                        &mut model.signs[prior][usize::from(previous.sign[i])],
                        511,
                        true,
                    )?;
                    temporal.sign[i] = sign as u8;
                    let lin = LINBITS[book];
                    if lin != 0 && value == 15 {
                        let width = self.widths[channel][lin]
                            .contextual(input, &[usize::from(previous.width[i])])?;
                        self.retained[channel][i] = width as u8;
                        let mut extra = usize::from(width != 0);
                        for bit in (0..width.saturating_sub(1)).rev() {
                            extra = (extra << 1)
                                | input.bit(&mut self.remainder[width][bit], 511, true)?;
                        }
                        magnitude += extra;
                    }
                    spectrum.values[i] = signed(magnitude, sign);
                }
            }
            high = low;
        }
        let retained = &self.retained[channel];
        if self.joint && channel == 0 {
            let preceding = &mut self.preceding[short];
            *preceding = temporal;
            for (i, &mag) in temporal.magnitude.iter().enumerate() {
                if mag == 0 {
                    preceding.sign[i] = 2;
                }
                if mag == 15 {
                    preceding.width[i] = retained[i];
                }
            }
        }
        let past = &mut self.past[channel][short];
        for (i, &mag) in temporal.magnitude.iter().enumerate() {
            let center = u16::from(mag);
            let before = if i == 0 {
                0
            } else {
                u16::from(temporal.magnitude[i - 1])
            };
            let after = u16::from(*temporal.magnitude.get(i + 1).unwrap_or(&0));
            past.magnitude[i] =
                ((3 * center + before + after + 2 * u16::from(past.magnitude[i]) + 4) / 7) as u8;
            past.sign[i] = ((past.sign[i] << 1) | temporal.sign[i]) & 15;
            past.width[i] = if mag == 15 {
                (2 * retained[i] + past.width[i]).div_ceil(3)
            } else {
                past.width[i] / 2
            };
        }
        let mut count = 0;
        loop {
            self.last_stuffing = self.stuffing.contextual(input, &[self.last_stuffing])?;
            count += self.last_stuffing;
            if count > 4095 {
                return Err(invalid());
            }
            if self.last_stuffing != 15 {
                break;
            }
        }
        spectrum.stuffing.reserve_exact(count);
        for _ in 0..count {
            let bit = input.bit(&mut self.stuffing_bits[self.last_bit], 511, true)?;
            spectrum.stuffing.push(bit as u8);
            self.last_bit = ((self.last_bit << 1) | bit) & 15;
        }
        Ok(spectrum)
    }
}

fn signed(value: usize, sign: usize) -> i16 {
    let value = value as i16;
    if sign == 0 { value } else { -value }
}
