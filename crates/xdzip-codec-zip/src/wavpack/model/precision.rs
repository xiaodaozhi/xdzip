//! Restores the bits left out of the adaptive integer predictors.
use super::{Bits, invalid, le32};
use std::io;

pub(super) struct Precision<'a> {
    mode: Mode,
    bits: Bits<'a>,
    expected: Option<u32>,
    crc: u32,
}

enum Mode {
    Integer(Integer),
    Float(Float),
}

impl<'a> Precision<'a> {
    pub(super) fn new(
        float: bool,
        shift: u32,
        profile: Option<&[u8]>,
        extra: Option<(&'a [u8], bool)>,
    ) -> io::Result<Self> {
        let (stream, expected, compact) = match extra {
            Some((data, compact)) if data.len() >= 6 && data.len().is_multiple_of(2) => {
                (&data[4..], Some(le32(data)), compact)
            }
            None => (&[][..], None, false),
            _ => return Err(invalid()),
        };
        let mut bits = Bits::new(stream);
        let mode = if float {
            let [flags, shift, exponent, _] = fields(profile)?;
            if flags & !0x3f != 0 || shift > 31 || (flags & 7).count_ones() > 1 {
                return Err(invalid());
            }
            let (zero_tail, kept_tail) = if compact {
                (bits.get(5)?, bits.get(5)?)
            } else {
                (0, 0)
            };
            Mode::Float(Float {
                exponent: u32::from(exponent),
                shift: u32::from(shift),
                flags,
                zero_tail,
                kept_tail,
            })
        } else {
            let [sent, zeros, ones, repeated] = if profile.is_some() {
                fields(profile)?.map(u32::from)
            } else {
                if expected.is_some() {
                    return Err(invalid());
                }
                [0; 4]
            };
            if [zeros, ones, repeated]
                .into_iter()
                .filter(|&n| n != 0)
                .count()
                > 1
                || shift + sent + zeros + ones + repeated > 31
                || (sent != 0 && expected.is_none())
            {
                return Err(invalid());
            }
            Mode::Integer(Integer {
                shift,
                sent,
                tail: zeros + ones + repeated,
                repeated: repeated != 0,
                ones: ones != 0,
                max_bits: if compact { bits.get(5)? } else { 0 },
            })
        };
        Ok(Self {
            mode,
            bits,
            expected,
            crc: u32::MAX,
        })
    }

    pub(super) fn restore(&mut self, value: i32) -> io::Result<i32> {
        let output = match &self.mode {
            Mode::Integer(mode) => {
                let sample = mode.restore(value, &mut self.bits)?;
                self.crc = self
                    .crc
                    .wrapping_mul(9)
                    .wrapping_add((sample & 0xffff) * 3 + (sample >> 16));
                sample << mode.shift
            }
            Mode::Float(mode) => {
                let sample = mode.restore(value, &mut self.bits)?;
                let mantissa = sample & 0x7f_ffff;
                let exponent = (sample >> 23) & 255;
                self.crc = self
                    .crc
                    .wrapping_mul(27)
                    .wrapping_add(mantissa * 9 + exponent * 3 + (sample >> 31));
                sample
            }
        };
        Ok(output as i32)
    }

    pub(super) fn check(&self) -> bool {
        self.expected.is_none_or(|expected| self.crc == expected)
    }
}

fn fields(profile: Option<&[u8]>) -> io::Result<[u8; 4]> {
    profile
        .ok_or_else(invalid)?
        .try_into()
        .map_err(|_| invalid())
}

struct Integer {
    shift: u32,
    sent: u32,
    tail: u32,
    repeated: bool,
    ones: bool,
    max_bits: u32,
}

impl Integer {
    fn restore(&self, value: i32, bits: &mut Bits<'_>) -> io::Result<u32> {
        let high = value as u32;
        let magnitude = if value < 0 { !high } else { high };
        let meaningful = if self.max_bits == 0 {
            self.sent
        } else {
            self.sent.min(
                self.max_bits
                    .saturating_sub(u32::BITS - magnitude.leading_zeros()),
            )
        };
        let value = (high << self.sent) | (bits.get(meaningful)? << (self.sent - meaningful));
        let fill = self.ones || (self.repeated && value & 1 != 0);
        let tail = if fill { (1 << self.tail) - 1 } else { 0 };
        Ok((value << self.tail) | tail)
    }
}

struct Float {
    exponent: u32,
    shift: u32,
    flags: u8,
    zero_tail: u32,
    kept_tail: u32,
}

impl Float {
    fn restore(&self, value: i32, bits: &mut Bits<'_>) -> io::Result<u32> {
        const MANTISSA: u32 = (1 << 23) - 1;
        const SIGN: u32 = 1 << 31;
        if value == 0 {
            if self.flags & 8 == 0 {
                return Ok(0);
            }
            let mut raw = 0;
            let stored = bits.get(1)? != 0;
            if stored {
                raw = bits.get(23)?;
                if self.exponent >= 25 {
                    raw |= bits.get(8)? << 23;
                }
            }
            if (stored || self.flags & 16 != 0) && bits.get(1)? != 0 {
                raw |= SIGN;
            }
            return Ok(raw);
        }

        let sign = if value < 0 { SIGN } else { 0 };
        let magnitude = u64::from(value.unsigned_abs()) << self.shift;
        if magnitude == 1 << 24 && self.flags & 32 != 0 {
            let mantissa = if bits.get(1)? == 0 { 0 } else { bits.get(23)? };
            return Ok(sign | (255 << 23) | mantissa);
        }
        if magnitude >= 1 << 24 {
            return Err(invalid());
        }
        let magnitude = magnitude as u32;
        // Position the implicit leading bit, stopping one step early for a subnormal.
        let normalized = magnitude.leading_zeros().saturating_sub(8);
        let exponent = self.exponent.saturating_sub(normalized);
        let missing = normalized.min(self.exponent.saturating_sub(1));
        let tail = match (missing, self.flags & 7) {
            (0, _) => 0,
            (_, 1) => (1 << missing) - 1,
            (_, 2) if bits.get(1)? != 0 => (1 << missing) - 1,
            (_, 4) => {
                let omitted = if self.kept_tail == 0 {
                    0
                } else {
                    missing.saturating_sub(self.kept_tail)
                };
                let omitted = omitted.max(self.zero_tail.min(missing));
                bits.get(missing - omitted)? << omitted
            }
            _ => 0,
        };
        Ok(sign | (exponent << 23) | (((magnitude << missing) | tail) & MANTISSA))
    }
}
