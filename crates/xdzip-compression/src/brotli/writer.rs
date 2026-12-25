//! RFC 7932 ordinary stream, WBITS=16. Emit literal spans as raw meta-blocks
//! and long matches as single-command meta-blocks with explicit distances.
use std::io::{self, Write};

const CHUNK: usize = 1 << 16;

/// Streaming Brotli with a bounded, chunk-local match table.
pub struct BrotliWriter<W> {
    output: W,
    table: Vec<u16>,
    pending: u64,
    bits: u8,
    min_match: usize,
}

impl<W: Write> BrotliWriter<W> {
    /// Fast, normal and best trade table size and minimum profitable match length.
    pub fn new(output: W, level: u8) -> io::Result<Self> {
        let (slots, min_match) = match level {
            1 => (4096, 96),
            6 => (16384, 48),
            9 => (65536, 24),
            _ => return Err(io::ErrorKind::InvalidInput.into()),
        };
        Ok(Self {
            output,
            table: vec![0; slots],
            pending: 0,
            bits: 1,
            min_match,
        })
    }

    fn put(&mut self, value: u32, width: u8) -> io::Result<()> {
        self.pending |= u64::from(value) << self.bits;
        self.bits += width;
        let bytes = self.bits / 8;
        if bytes > 0 {
            self.output
                .write_all(&self.pending.to_le_bytes()[..usize::from(bytes)])?;
            self.pending >>= bytes * 8;
            self.bits %= 8;
        }
        Ok(())
    }

    fn align(&mut self) -> io::Result<()> {
        self.put(0, (8 - self.bits) % 8)
    }

    fn raw(&mut self, bytes: &[u8]) -> io::Result<()> {
        if bytes.is_empty() {
            return Ok(());
        }
        self.put(((bytes.len() as u32 - 1) << 3) | (1 << 19), 20)?;
        self.align()?;
        self.output.write_all(bytes)
    }

    fn copy(&mut self, distance: usize, length: usize) -> io::Result<()> {
        self.put((length as u32 - 1) << 3, 20)?;
        // One block of each type, no direct/postfix codes, one tree per context map.
        self.put(0, 13)?;
        // The singleton trees need no per-symbol bits. Insert length is zero.
        self.put(1, 12)?;
        let mut extra = length - 2;
        let mut code = 0;
        while extra >= 1 << super::COPY_BITS[code] {
            extra -= 1 << super::COPY_BITS[code];
            code += 1;
        }
        let command = [2, 3, 6][code / 8] * 64 + (code % 8) as u32;
        self.put(1 | (command << 4), 14)?;
        // Explicit distance ranges start at (2 + parity) * 2^width - 3.
        let biased = distance as u32 + 3;
        let width = biased.ilog2() as u8 - 1;
        let symbol = 16 + 2 * u32::from(width - 1) + ((biased >> width) & 1);
        self.put(1 | (symbol << 4), 10)?;
        self.put(extra as u32, super::COPY_BITS[code])?;
        self.put(biased & ((1 << width) - 1), width)
    }

    /// Only explicit completion writes the final empty meta-block and padding.
    pub fn finish(mut self) -> io::Result<()> {
        self.put(3, 2)?;
        self.align()
    }
}

impl<W: Write> Write for BrotliWriter<W> {
    fn write(&mut self, input: &[u8]) -> io::Result<usize> {
        let data = &input[..input.len().min(CHUNK)];
        if data.len() <= self.min_match {
            self.raw(data)?;
            return Ok(data.len());
        }
        self.table.fill(u16::MAX);
        let mut start = 0;
        let mut at = 0;
        while at + self.min_match <= data.len() {
            let key = u32::from_le_bytes(data[at..at + 4].try_into().unwrap());
            let slot = key.wrapping_mul(0x9e37_79b1) >> (32 - self.table.len().ilog2());
            let prev = usize::from(std::mem::replace(&mut self.table[slot as usize], at as u16));
            if prev >= at
                || at - prev > CHUNK - 16
                || data[prev..prev + self.min_match] != data[at..at + self.min_match]
            {
                at += 1;
                continue;
            }
            let mut len = self.min_match;
            while at + len < data.len() && data[prev + len] == data[at + len] {
                len += 1;
            }
            self.raw(&data[start..at])?;
            self.copy(at - prev, len)?;
            at += len;
            start = at;
        }
        self.raw(&data[start..])?;
        Ok(data.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        self.output.flush()
    }
}
