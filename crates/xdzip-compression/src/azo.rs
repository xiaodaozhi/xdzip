//! AZO v1, following Appendix A of the CC0 EGG wire specification.

use crate::{
    bitstream::Bits,
    invalid,
    stream_io::{filled, resource},
};
use std::{
    cmp::Ordering,
    io::{self, Read, Take},
};

const BLOCK_BYTES: usize = 64 * 1024 * 1024;
const MODEL_WORK: u64 = 192 * 1024;
const BLOCKS: u32 = 65_536;
const HIGH: u64 = 1 << 31;
const NEXT_HIGH: u64 = 1 << 30;
const MASK: u64 = u32::MAX as u64;
const DISTANCE: Codes = Codes::new(1, 16, 4);
const LENGTH: Codes = Codes::new(2, 32, 8);

/// AZO v1 reader with per-block history and exact frame consumption.
pub struct AzoReader<R, P> {
    input: Take<R>,
    poll: P,
    filter: bool,
    output_left: u64,
    work: u64,
    blocks_left: u32,
    buffer: Vec<u8>,
    cursor: usize,
    ended: bool,
    failed: bool,
}

impl<R: Read, P: FnMut() -> io::Result<()>> AzoReader<R, P> {
    /// Bind one AZO stream to its exact packed and expected output spans.
    pub fn new(input: R, packed: u64, size: u64, poll: P) -> io::Result<Self> {
        let mut input = input.take(packed);
        let mut header = [0; 2];
        input.read_exact(&mut header)?;
        if header[0] != b'1' || header[1] & !1 != 0 {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "AZO version or filter",
            ));
        }
        let work = size
            .checked_mul(64)
            .and_then(|work| work.checked_add(MODEL_WORK))
            .ok_or_else(resource)?;
        Ok(Self {
            input,
            poll,
            filter: header[1] == 1,
            output_left: size,
            work,
            blocks_left: BLOCKS,
            buffer: Vec::new(),
            cursor: 0,
            ended: false,
            failed: false,
        })
    }

    fn next_block(&mut self) -> io::Result<()> {
        (self.poll)()?;
        let mut fields = [0; 12];
        self.input.read_exact(&mut fields)?;
        let [size, packed, check] = std::array::from_fn(|i| {
            u32::from_be_bytes(fields[i * 4..][..4].try_into().expect("four-byte field"))
        });
        if size ^ packed != check {
            return Err(invalid());
        }
        if size == 0 && packed == 0 {
            if self.output_left != 0 || self.input.limit() != 0 {
                return Err(invalid());
            }
            self.ended = true;
            return Ok(());
        }
        if size == 0
            || packed == 0
            || u64::from(size) > self.output_left
            || u64::from(packed) > self.input.limit()
        {
            return Err(invalid());
        }
        let size = size as usize;
        if size > BLOCK_BYTES {
            return Err(resource());
        }
        self.blocks_left = self.blocks_left.checked_sub(1).ok_or_else(resource)?;
        self.buffer.clear();
        self.buffer
            .try_reserve_exact(size)
            .map_err(|_| resource())?;
        if size as u64 == u64::from(packed) {
            self.buffer.resize(size, 0);
            self.input.read_exact(&mut self.buffer)?;
        } else {
            self.work = self.work.checked_sub(MODEL_WORK).ok_or_else(resource)?;
            let mut decoder = Range::new(
                &mut self.input,
                u64::from(packed),
                self.work,
                &mut self.poll,
            )?;
            decode_block(&mut decoder, &mut self.buffer, size)?;
            decoder.bits.finish_ignored_padding()?;
            self.work = decoder.bits.work;
        }
        if self.filter {
            reverse_x86(&mut self.buffer, &mut self.poll)?;
        }
        self.output_left -= size as u64;
        self.cursor = 0;
        Ok(())
    }
}

impl<R: Read, P: FnMut() -> io::Result<()>> Read for AzoReader<R, P> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if out.is_empty() || self.ended {
            return Ok(0);
        }
        if self.failed {
            return Err(invalid());
        }
        if self.cursor == self.buffer.len()
            && let Err(error) = self.next_block()
        {
            self.failed = true;
            return Err(error);
        }
        if self.ended {
            return Ok(0);
        }
        let count = out.len().min(self.buffer.len() - self.cursor);
        out[..count].copy_from_slice(&self.buffer[self.cursor..self.cursor + count]);
        self.cursor += count;
        Ok(count)
    }
}

struct Range<R, P> {
    bits: Bits<R, P, true>,
    low: u64,
    high: u64,
    tag: u64,
    padding_left: u8,
}

impl<R: Read, P: FnMut() -> io::Result<()>> Range<R, P> {
    fn new(input: R, packed: u64, work: u64, poll: P) -> io::Result<Self> {
        let mut bits = Bits::with_poll(input, packed, work, poll);
        let tag = (u64::from(bits.get(16)?) << 16) | u64::from(bits.get(16)?);
        Ok(Self {
            bits,
            low: 0,
            high: MASK,
            tag,
            padding_left: 31,
        })
    }

    fn unit(&self, bits: u8) -> io::Result<u64> {
        let unit = (self.high - self.low + 1) >> bits;
        if unit == 0 || self.tag < self.low || self.tag > self.high {
            return Err(invalid());
        }
        Ok(unit)
    }

    fn uniform(&mut self, count: u8) -> io::Result<usize> {
        if count == 0 {
            return Ok(0);
        }
        let unit = self.unit(count)?;
        let value = (self.tag - self.low) / unit;
        if value >= (1 << count) {
            return Err(invalid());
        }
        self.low += unit * value;
        self.high = self.low + unit - 1;
        self.renormalize()?;
        Ok(value as usize)
    }

    fn binary(&mut self, prob: &mut u16, width: u8) -> io::Result<bool> {
        self.bits.charge(1)?;
        let split = self.low + self.unit(width)? * u64::from(*prob);
        let bit = self.tag >= split;
        if bit {
            self.low = split;
        } else {
            self.high = split - 1;
        }
        self.renormalize()?;
        adjust(prob, width, bit);
        Ok(bit)
    }

    fn renormalize(&mut self) -> io::Result<()> {
        while (self.low ^ self.high) & HIGH == 0 {
            self.low = (self.low << 1) & MASK;
            self.high = ((self.high << 1) & MASK) | 1;
            self.tag = ((self.tag << 1) & MASK) | self.next_tag_bit()?;
        }
        while self.low & NEXT_HIGH != 0 && self.high & NEXT_HIGH == 0 {
            self.low = (self.low << 1) & (MASK >> 1);
            self.high = ((self.high << 1) & MASK) | HIGH | 1;
            self.tag = (((self.tag << 1) & MASK) ^ HIGH) | self.next_tag_bit()?;
        }
        Ok(())
    }

    fn next_tag_bit(&mut self) -> io::Result<u64> {
        if self.bits.available_bits() != 0 {
            return Ok(u64::from(self.bits.get(1)?));
        }
        // AZO encoders omit the trailing zero lookahead in the arithmetic tag.
        // Only that one tag's lookahead may be synthesized inside the span.
        self.padding_left = self.padding_left.checked_sub(1).ok_or_else(invalid)?;
        self.bits.charge(1)?;
        Ok(0)
    }
}

fn adjust(prob: &mut u16, width: u8, bit: bool) {
    let shift = width - 6;
    if bit {
        *prob -= *prob >> shift;
    } else {
        *prob += ((1 << width) - *prob) >> shift;
    }
}

struct Flag {
    history: u8,
    probabilities: [u16; 256],
}

impl Flag {
    fn new() -> Self {
        Self {
            history: 0,
            probabilities: [2048; 256],
        }
    }

    fn decode(
        &mut self,
        range: &mut Range<impl Read, impl FnMut() -> io::Result<()>>,
    ) -> io::Result<bool> {
        let bit = range.binary(&mut self.probabilities[self.history as usize], 12)?;
        self.history = (self.history << 1) | u8::from(bit);
        Ok(bit)
    }
}

#[derive(Clone)]
struct Tree<const N: usize>([u16; N]);

impl<const N: usize> Tree<N> {
    fn decode(
        &mut self,
        range: &mut Range<impl Read, impl FnMut() -> io::Result<()>>,
    ) -> io::Result<usize> {
        let mut node = 1;
        while node < N {
            let bit = range.binary(&mut self.0[node], 10)?;
            node = (node << 1) | usize::from(bit);
        }
        Ok(node - N)
    }

    fn update(&mut self, symbol: usize) {
        let mut node = 1;
        for shift in (0..N.ilog2()).rev() {
            let bit = symbol >> shift & 1 != 0;
            adjust(&mut self.0[node], 10, bit);
            node = (node << 1) | usize::from(bit);
        }
    }

    fn compare(&self, other: &Self, symbol: usize) -> Ordering {
        let mut a = 1u32;
        let mut b = 1u32;
        let mut node = 1;
        for shift in (0..N.ilog2()).rev() {
            let bit = symbol >> shift & 1 != 0;
            if (a | b) >> 22 != 0 {
                a >>= 10;
                b >>= 10;
            }
            let pa = u32::from(self.0[node]);
            let pb = u32::from(other.0[node]);
            a *= if bit { 1024 - pa } else { pa };
            b *= if bit { 1024 - pb } else { pb };
            node = (node << 1) | usize::from(bit);
        }
        a.cmp(&b)
    }
}

struct Predictor<const N: usize, const COARSE_SHIFT: u8> {
    fine: Vec<Tree<N>>,
    coarse: Vec<Tree<N>>,
    score: Vec<i32>,
}

impl<const N: usize, const COARSE_SHIFT: u8> Predictor<N, COARSE_SHIFT> {
    fn new() -> io::Result<Self> {
        Ok(Self {
            fine: filled(N, Tree([512; N]))?,
            coarse: filled(N >> COARSE_SHIFT, Tree([512; N]))?,
            score: filled(N, 0)?,
        })
    }

    fn decode(
        &mut self,
        context: usize,
        range: &mut Range<impl Read, impl FnMut() -> io::Result<()>>,
    ) -> io::Result<usize> {
        let fine = &mut self.fine[context];
        let coarse = &mut self.coarse[context >> COARSE_SHIFT];
        let score = &mut self.score[context];
        let value = if *score >= 0 {
            let value = fine.decode(range)?;
            coarse.update(value);
            value
        } else {
            let value = coarse.decode(range)?;
            fine.update(value);
            value
        };
        *score += match fine.compare(coarse, value) {
            Ordering::Greater => 1,
            Ordering::Less => -1,
            Ordering::Equal => 0,
        };
        Ok(value)
    }
}

struct History<T, const N: usize>([T; N]);

impl<T: Copy, const N: usize> History<T, N> {
    fn select(&mut self, index: usize) -> T {
        let item = self.0[index];
        self.0[..=index].rotate_right(1);
        item
    }

    fn insert(&mut self, item: T) {
        self.0.copy_within(..N - 1, 1);
        self.0[0] = item;
    }
}

struct Codes {
    base: [usize; 128],
    extra: [u8; 128],
}

impl Codes {
    const fn new(mut base: usize, plain: usize, step: usize) -> Self {
        let mut result = Self {
            base: [0; 128],
            extra: [0; 128],
        };
        let mut code = 0usize;
        while code < 128 {
            let extra = (code.saturating_sub(plain) / step) as u8;
            result.base[code] = base;
            result.extra[code] = extra;
            base += 1 << extra;
            code += 1;
        }
        result
    }

    fn decode(
        &self,
        symbol: usize,
        range: &mut Range<impl Read, impl FnMut() -> io::Result<()>>,
    ) -> io::Result<usize> {
        Ok(self.base[symbol] + range.uniform(self.extra[symbol])?)
    }
}

fn decode_block(
    range: &mut Range<impl Read, impl FnMut() -> io::Result<()>>,
    out: &mut Vec<u8>,
    size: usize,
) -> io::Result<()> {
    let mut literal = Predictor::<256, 5>::new()?;
    let mut length = Predictor::<128, 4>::new()?;
    let mut is_match = Flag::new();
    let mut remembered = Flag::new();
    let mut recent_index = Flag::new();
    let mut recent_distance = Flag::new();
    let mut index_bit = Tree([512; 2]);
    let mut distance_bit = Tree([512; 2]);
    let mut distance_code = Tree([512; 128]);
    let mut index_code = Tree([512; 128]);
    let mut indices = History([0, 1]);
    let mut distances = History([1, 2]);
    let mut matches = History(std::array::from_fn::<_, 128, _>(|i| (0, i + 2)));

    out.push(literal.decode(0, range)? as u8);
    while out.len() < size {
        let position = out.len();
        if !is_match.decode(range)? {
            out.push(literal.decode(usize::from(out[position - 1]), range)? as u8);
            continue;
        }
        let (distance, length) = if remembered.decode(range)? {
            let index = if recent_index.decode(range)? {
                indices.select(index_bit.decode(range)?)
            } else {
                let index = index_code.decode(range)?;
                indices.insert(index);
                index
            };
            let (prior, length) = matches.select(index);
            (position.checked_sub(prior).ok_or_else(invalid)?, length)
        } else {
            let distance = if recent_distance.decode(range)? {
                distances.select(distance_bit.decode(range)?)
            } else {
                let distance = DISTANCE.decode(distance_code.decode(range)?, range)?;
                distances.insert(distance);
                distance
            };
            let context = DISTANCE.base.partition_point(|base| *base <= distance) - 1;
            let length = LENGTH.decode(length.decode(context, range)?, range)?;
            matches.insert((position, length));
            (distance, length)
        };
        let start = position.checked_sub(distance).ok_or_else(invalid)?;
        if distance == 0 || length > size - position {
            return Err(invalid());
        }
        range.bits.charge(length as u64)?;
        let end = position + length;
        while out.len() < end {
            let chunk = (out.len() - start).min(end - out.len());
            out.extend_from_within(start..start + chunk);
        }
    }
    Ok(())
}

fn reverse_x86(bytes: &mut [u8], poll: &mut impl FnMut() -> io::Result<()>) -> io::Result<()> {
    let mut pos = 0;
    let mut poll_at = 0;
    while pos + 4 < bytes.len() {
        if pos >= poll_at {
            poll()?;
            poll_at = pos + 8192;
        }
        if matches!(bytes[pos], 0xe8 | 0xe9) {
            if matches!(bytes[pos + 4], 0 | 0xff) {
                let arg = &mut bytes[pos + 1..pos + 5];
                let value = u32::from_le_bytes(arg.try_into().expect("four-byte operand"));
                let relative = value.wrapping_sub(pos as u32);
                let extended = ((relative << 7) as i32 >> 7) as u32;
                arg.copy_from_slice(&extended.to_le_bytes());
            }
            pos += 5;
        } else {
            pos += 1;
        }
    }
    Ok(())
}
