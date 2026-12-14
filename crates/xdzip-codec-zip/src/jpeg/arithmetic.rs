//! WinZip's logarithmic arithmetic coding, specified in method 96 section 6.
use super::probabilities::{ANTILOG, DOUBLE, HALVE, LIKELY_COST, MAX_GAP, UNLIKELY_EXTRA};
use std::io::{self, Read};

#[derive(Clone, Copy)]
pub(super) struct Bin {
    gap: i32,
    index: usize,
    misses: u8,
    likely: bool,
}

impl Bin {
    pub const ADAPTIVE: Self = Self {
        gap: 16384,
        index: 0,
        misses: 0,
        likely: false,
    };
    pub const FIXED: Self = Self {
        index: 48,
        ..Self::ADAPTIVE
    };

    fn reinforce(&mut self) {
        if self.index < 47 && self.misses <= 5 {
            self.index += 1;
            for threshold in [1, 0] {
                if self.misses <= threshold {
                    self.index += HALVE[self.index] as usize;
                }
            }
        }
        self.misses = 0;
    }

    fn weaken(&mut self, gap: i32) {
        if self.index >= 48 {
            return;
        }
        let normal = MAX_GAP[self.index];
        let double = gap >= normal / 2;
        let high = if double {
            normal - gap <= normal / 4
        } else {
            gap >= normal / 4
        };
        let mut reflected = 0;
        for _ in 0..(1 + usize::from(high)) {
            if double {
                self.index -= DOUBLE[self.index] as usize;
            } else if self.index == 0 {
                reflected += 1;
            } else {
                self.index -= 1;
            }
        }
        if self.index == 0 {
            self.likely = !self.likely;
            self.index = reflected;
        }
    }
}

pub(super) struct Decoder<'a, R> {
    input: &'a mut R,
    recent: u16,
    value: u32,
    interval: i32,
    threshold: i32,
}

impl<'a, R: Read> Decoder<'a, R> {
    pub fn new(input: &'a mut R) -> io::Result<Self> {
        let mut decoder = Self {
            input,
            recent: 0,
            value: 0,
            interval: 4097,
            threshold: 4097,
        };
        decoder.value = (u32::from(decoder.byte()?) << 8) | u32::from(decoder.byte()?);
        decoder.skip_carry()?;
        Ok(decoder)
    }

    pub fn finish(mut self) -> io::Result<()> {
        self.normalize()?;
        self.skip_carry()
    }

    fn byte(&mut self) -> io::Result<u8> {
        let mut byte = [0];
        self.input.read_exact(&mut byte)?;
        self.recent = (self.recent << 8) | u16::from(byte[0]);
        Ok(byte[0])
    }

    fn skip_carry(&mut self) -> io::Result<()> {
        if self.recent == u16::MAX {
            self.byte()?;
        }
        Ok(())
    }

    fn normalize(&mut self) -> io::Result<()> {
        while self.interval >= 8192 {
            if self.recent == u16::MAX {
                self.value = self.value.wrapping_add(u32::from(self.byte()?));
            }
            self.value = (self.value << 8) | u32::from(self.byte()?);
            self.interval -= 8192;
            self.threshold -= 8192;
        }
        Ok(())
    }

    pub fn bit(&mut self, bin: &mut Bin) -> io::Result<bool> {
        self.threshold = self.interval + bin.gap;
        self.normalize()?;
        self.interval += LIKELY_COST[bin.index];

        // Compare in the logarithmic domain. If renormalization is needed,
        // it can read another octet before this symbol is decided.
        let mut unlikely = self.interval >= log(self.value);
        if unlikely {
            self.normalize()?;
            unlikely = self.interval >= log(self.value);
        }
        let bit = bin.likely ^ unlikely;
        if unlikely {
            let boundary = self.interval;
            let shift = 7 - (boundary >> 10);
            let coefficient = ANTILOG[(boundary & 1023) as usize] as u32;
            let split = if shift >= 0 {
                coefficient << shift
            } else {
                coefficient >> -shift
            };
            self.value = self.value.wrapping_sub(split);
            let extra = UNLIKELY_EXTRA[bin.index];
            self.interval += extra;
            self.threshold += extra;
            bin.misses += 1;
            if bin.misses == 11 {
                bin.weaken(self.threshold - self.interval);
                bin.misses = 0;
                self.threshold = self.interval + MAX_GAP[bin.index];
            }
            self.threshold = self.threshold.max(self.interval);
        } else if self.interval >= self.threshold {
            bin.reinforce();
            self.threshold = self.interval + MAX_GAP[bin.index];
            self.normalize()?;
        }

        bin.gap = self.threshold - self.interval;
        Ok(bit)
    }
}

const LOG: [i32; 4096] = {
    let mut table = [0; 4096];
    let mut fraction = 1024;
    let mut i = 0;
    while i < 4096 {
        while fraction > 0 && ANTILOG[fraction - 1] <= 4096 + i as i32 {
            fraction -= 1;
        }
        table[i] = 1024 - fraction as i32;
        i += 1;
    }
    table
};

fn log(value: u32) -> i32 {
    let high = value >> 12;
    if high == 0 {
        return 8192;
    }
    let whole = high.leading_zeros().saturating_sub(23).min(8);
    (whole as i32 * 1024) - LOG[((value >> (8 - whole)) & 4095) as usize]
}
