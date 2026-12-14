//! Adaptive probability coding for packMP3 version 1.0.

use super::{invalid, limit};
use std::collections::HashMap;
use std::io::{self, Read};

const HALF: u32 = 1 << 30;
const QUARTER: u32 = HALF / 2;
const ALPHABET_LIMIT: usize = 1024;
const SHIFT: usize = 10;
const CONTEXT_DEPTH: usize = 4;

pub(super) struct Range<R> {
    input: R,
    octet: u8,
    buffered_bits: u8,
    added_bits: u16,
    low: u32,
    high: u32,
    code: u32,
}

impl<R: Read> Range<R> {
    pub fn new(input: R) -> io::Result<Self> {
        let mut decoder = Self {
            input,
            octet: 0,
            buffered_bits: 0,
            added_bits: 0,
            low: 0,
            high: 2 * HALF - 1,
            code: 0,
        };
        for _ in 0..31 {
            decoder.code = 2 * decoder.code + decoder.next_bit()?;
        }
        Ok(decoder)
    }

    fn next_bit(&mut self) -> io::Result<u32> {
        if self.buffered_bits == 0 {
            let mut next = [0];
            loop {
                match self.input.read(&mut next) {
                    // The encoder can omit its pending underflow bits in
                    // addition to the final 31-bit arithmetic lookahead.
                    Ok(0) if self.added_bits < 512 => {
                        self.added_bits += 1;
                        return Ok(0);
                    }
                    Ok(0) => return Err(invalid()),
                    Ok(_) => break,
                    Err(error)
                        if error.kind() == io::ErrorKind::Interrupted
                            && error.get_ref().is_none() =>
                    {
                        continue;
                    }
                    Err(error) => return Err(error),
                }
            }
            self.octet = next[0];
            self.buffered_bits = 8;
        }
        self.buffered_bits -= 1;
        Ok(u32::from((self.octet >> self.buffered_bits) & 1))
    }

    fn quantum(&self, total: u32) -> io::Result<u32> {
        if total == 0 || total >= QUARTER {
            return Err(invalid());
        }
        let step = (self.high - self.low + 1) / total;
        (step != 0).then_some(step).ok_or_else(invalid)
    }

    fn target(&self, total: u32) -> io::Result<u32> {
        let rank = (self.code - self.low) / self.quantum(total)?;
        (rank < total).then_some(rank).ok_or_else(invalid)
    }

    fn select(&mut self, start: u32, end: u32, total: u32) -> io::Result<()> {
        let step = self.quantum(total)?;
        self.high = self.low + step * end - 1;
        self.low += step * start;
        if !(self.low..=self.high).contains(&self.code) {
            return Err(invalid());
        }
        loop {
            let offset = if self.high < HALF {
                0
            } else if self.low >= HALF {
                HALF
            } else if self.low >= QUARTER && self.high < 3 * QUARTER {
                QUARTER
            } else {
                return Ok(());
            };
            self.low = (self.low - offset) * 2;
            self.high = (self.high - offset) * 2 + 1;
            self.code = (self.code - offset) * 2 + self.next_bit()?;
        }
    }

    pub fn bit(&mut self, counts: &mut [u16; 2], stop: u16, preserve: bool) -> io::Result<usize> {
        let split = u32::from(counts[0]);
        let scale = split + u32::from(counts[1]);
        let symbol = usize::from(self.target(scale)? >= split);
        let range = if symbol == 0 { 0..split } else { split..scale };
        self.select(range.start, range.end, scale)?;
        counts[symbol] += 1;
        if counts[symbol] >= stop {
            for count in counts {
                *count = (*count / 2).max(u16::from(preserve));
            }
        }
        Ok(symbol)
    }

    pub fn into_inner(self) -> R {
        self.input
    }
}

struct Counts {
    frequencies: Vec<u16>,
    largest: u16,
}

impl Counts {
    fn downscale(&mut self, by: u8) {
        for count in &mut self.frequencies {
            *count >>= by;
        }
        self.largest = self.frequencies.iter().copied().max().unwrap_or_default();
    }
}

pub(super) struct Ppm {
    contexts: HashMap<u64, Counts>,
    history: u64,
    alphabet: usize,
    context_range: usize,
    depth: usize,
    threshold: u16,
    capacity: usize,
}

impl Ppm {
    pub fn new(alphabet: usize, context_range: usize, depth: usize, capacity: usize) -> Self {
        debug_assert!(alphabet <= ALPHABET_LIMIT && depth <= CONTEXT_DEPTH);
        Self {
            contexts: HashMap::new(),
            history: 0,
            alphabet,
            context_range,
            depth,
            threshold: 511,
            capacity,
        }
    }

    fn context(&self, depth: usize) -> u64 {
        let length_marker = 1 << (SHIFT * depth);
        length_marker | (self.history & (length_marker - 1))
    }

    pub fn shift(&mut self, values: &[usize]) -> io::Result<()> {
        if self.depth != 0 {
            for &symbol in values {
                if symbol >= self.context_range {
                    return Err(invalid());
                }
                self.history = (self.history << SHIFT) | symbol as u64;
            }
        }
        Ok(())
    }

    pub fn halve(&mut self) {
        for counts in self.contexts.values_mut() {
            counts.downscale(1);
        }
    }

    pub fn read<R: Read>(&mut self, range: &mut Range<R>) -> io::Result<usize> {
        let mut excluded = [false; ALPHABET_LIMIT];
        let excluded = &mut excluded[..self.alphabet];
        let mut left = self.alphabet as u32;
        let mut selected = None;
        for depth in (0..=self.depth).rev() {
            let Some(counts) = self.contexts.get(&self.context(depth)) else {
                continue;
            };
            let known = counts
                .frequencies
                .iter()
                .zip(&*excluded)
                .filter(|(freq, skip)| **freq != 0 && !**skip);
            let (sum, discovered) = known.clone().fold((0, 0), |(sum, total), (n, _)| {
                (sum + u32::from(*n), total + 1)
            });
            let unseen = left - discovered;
            let escape = if discovered == 0 {
                1
            } else if unseen == 0 {
                0
            } else {
                unseen * discovered / (left * u32::from(counts.largest)) + 1
            };
            let scale = sum + escape;
            let target = range.target(scale)?;
            if target < sum {
                let mut base = 0;
                for (i, (&n, &skip)) in counts.frequencies.iter().zip(&*excluded).enumerate().rev()
                {
                    if !skip && n != 0 {
                        let end = base + u32::from(n);
                        if target < end {
                            range.select(base, end, scale)?;
                            selected = Some((depth, i));
                            break;
                        }
                        base = end;
                    }
                }
                break;
            }
            range.select(sum, scale, scale)?;
            for (mark, &count) in excluded.iter_mut().zip(&counts.frequencies) {
                *mark |= count != 0;
            }
            left = unseen;
        }

        let (start_depth, symbol) = match selected {
            Some(result) => result,
            None => {
                let rank = range.target(left)?;
                let chosen = excluded
                    .iter()
                    .enumerate()
                    .rev()
                    .filter(|(_, skip)| !**skip)
                    .nth(rank as usize)
                    .ok_or_else(invalid)?
                    .0;
                range.select(rank, rank + 1, left)?;
                (0, chosen)
            }
        };
        for depth in start_depth..=self.depth {
            let key = self.context(depth);
            if !self.contexts.contains_key(&key) {
                if self.contexts.len() == self.capacity {
                    return Err(limit());
                }
                self.contexts.try_reserve(1).map_err(|_| limit())?;
                self.contexts.insert(
                    key,
                    Counts {
                        frequencies: vec![0; self.alphabet],
                        largest: 0,
                    },
                );
            }
            let counts = self.contexts.get_mut(&key).unwrap();
            counts.frequencies[symbol] += 1;
            let count = counts.frequencies[symbol];
            if count >= self.threshold {
                counts.downscale(1);
            } else {
                counts.largest = count.max(counts.largest);
            }
        }
        Ok(symbol)
    }

    pub fn contextual<R: Read>(
        &mut self,
        range: &mut Range<R>,
        context: &[usize],
    ) -> io::Result<usize> {
        self.shift(context)?;
        self.read(range)
    }
}
