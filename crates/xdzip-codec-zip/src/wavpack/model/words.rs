//! Adaptive Golomb zones and zero runs for WavPack's least-significant-bit-first stream.
use super::invalid;
use std::io;

pub(super) struct Bits<'a> {
    bytes: &'a [u8],
    position: usize,
}

impl<'a> Bits<'a> {
    pub(super) fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, position: 0 }
    }

    pub(super) fn get(&mut self, count: u32) -> io::Result<u32> {
        if count > 32 || self.position + count as usize > self.bytes.len() * 8 {
            return Err(invalid());
        }
        let mut result = 0;
        let mut filled = 0;
        while filled < count {
            let bit = self.position & 7;
            let n = (8 - bit as u32).min(count - filled);
            let byte = u32::from(self.bytes[self.position / 8]) >> bit;
            result |= (byte & ((1 << n) - 1)) << filled;
            self.position += n as usize;
            filled += n;
        }
        Ok(result)
    }

    fn unary(&mut self) -> io::Result<u32> {
        for bits in 0..=32 {
            if self.get(1)? == 0 {
                return Ok(bits);
            }
        }
        Err(invalid())
    }

    fn extended(&mut self) -> io::Result<u32> {
        let length = self.unary()?;
        if length < 2 {
            return Ok(length);
        }
        let exponent = length - 1;
        Ok((1 << exponent) | self.get(exponent)?)
    }

    fn interval(&mut self, choices: u64) -> io::Result<u64> {
        if choices == 1 {
            return Ok(0);
        }
        let bits = (choices - 1).ilog2();
        let short = (1u64 << (bits + 1)) - choices;
        let prefix = u64::from(self.get(bits)?);
        if prefix < short {
            Ok(prefix)
        } else {
            Ok((prefix << 1) + u64::from(self.get(1)?) - short)
        }
    }
}

pub(super) struct Residuals {
    medians: [[u32; 3]; 2],
    held_one: bool,
    held_zero: bool,
    zero_run: Option<u32>,
}

impl Residuals {
    pub(super) fn has_unconsumed_zero_run(&self) -> bool {
        self.zero_run.is_some_and(|left| left != 0)
    }

    pub(super) fn new(data: &[u8], channels: usize) -> io::Result<Self> {
        if data.len() != channels * 6 {
            return Err(invalid());
        }
        let mut medians = [[0; 3]; 2];
        for (index, encoded) in data.as_chunks::<2>().0.iter().enumerate() {
            medians[index / 3][index % 3] = decode_exponent(u16::from_le_bytes(*encoded))?;
        }
        Ok(Self {
            medians,
            held_one: false,
            held_zero: false,
            zero_run: None,
        })
    }

    pub(super) fn next(&mut self, channel: usize, bits: &mut Bits<'_>) -> io::Result<i32> {
        if let Some(left) = self.zero_run.take() {
            if left > 0 {
                self.zero_run = Some(left - 1);
                return Ok(0);
            }
        } else if !self.held_one && !self.held_zero && self.medians.iter().all(|m| m[0] < 2) {
            let run = bits.extended()?;
            if run != 0 {
                self.medians = [[0; 3]; 2];
                self.zero_run = Some(run - 1);
                return Ok(0);
            }
        }

        let zone = if self.held_zero {
            self.held_zero = false;
            0
        } else {
            let code = match bits.unary()? {
                run @ 0..=15 => u64::from(run),
                16 => 16 + u64::from(bits.extended()?),
                _ => return Err(invalid()),
            };
            let zone = (code >> 1) + u64::from(self.held_one);
            self.held_one = code & 1 != 0;
            self.held_zero = !self.held_one;
            zone
        };

        let medians = &mut self.medians[channel];
        let widths = medians.map(|median| u64::from(median >> 4) + 1);
        let base = match zone {
            0 => 0,
            1 => widths[0],
            _ => widths[0] + widths[1] + widths[2] * (zone - 2),
        };
        let index = zone.min(2) as usize;
        for (position, median) in medians[..=index].iter_mut().enumerate() {
            let step = 128u64 >> position;
            let previous = u64::from(*median);
            let updated = if zone > position as u64 {
                previous + ((previous + step) / step) * 5
            } else {
                previous - ((previous + step - 2) / step) * 2
            };
            *median = u32::try_from(updated).map_err(|_| invalid())?;
        }
        let magnitude =
            i32::try_from(base + bits.interval(widths[index])?).map_err(|_| invalid())?;
        Ok(if bits.get(1)? == 0 {
            magnitude
        } else {
            !magnitude
        })
    }
}

pub(super) fn signed_exponent(encoded: i16) -> io::Result<i32> {
    let magnitude = i64::from(decode_exponent(encoded.unsigned_abs())?);
    i32::try_from(if encoded < 0 { -magnitude } else { magnitude }).map_err(|_| invalid())
}

fn decode_exponent(encoded: u16) -> io::Result<u32> {
    let exponent = u32::from(encoded >> 8);
    if exponent > 32 {
        return Err(invalid());
    }
    let fraction = u32::from(encoded & 255);
    // An eight-bit logarithm fraction reconstructs a mantissa in [256, 512).
    let mantissa = (256.0 * (f64::from(fraction) / 256.0).exp2()).round() as u64;
    let value = if exponent <= 9 {
        mantissa >> (9 - exponent)
    } else {
        mantissa << (exponent - 9)
    };
    u32::try_from(value).map_err(|_| invalid())
}
