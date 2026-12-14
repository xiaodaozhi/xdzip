//! ZIP APPNOTE 5.1–5.3. Method 10 is a distinct PKWARE DCL bitstream.
//! Readers deliver only verified-size chunks from the supplied packed span.

use crate::{
    bitstream::Bits,
    entropy::Canonical,
    invalid,
    stream_io::{READ_QUANTUM, filled},
};
use std::io::{self, Read};

const TABLE: usize = 8192;
const FIRST_DYNAMIC: usize = 257;
const CONTROL: usize = 256;
const FREE: u16 = u16::MAX;
const WINDOW: usize = 8192;
const REDUCE_ESCAPE: u8 = 144;

struct Shrink {
    prefixes: Vec<u16>,
    suffixes: Vec<u8>,
    parents: Vec<bool>,
    reverse: Vec<u8>,
    pending: usize,
    previous: Option<(usize, u8)>,
    width: u8,
    first_free: usize,
}

impl Shrink {
    fn new() -> io::Result<Self> {
        Ok(Self {
            prefixes: filled(TABLE, FREE)?,
            suffixes: filled(TABLE, 0)?,
            parents: filled(TABLE, false)?,
            reverse: filled(TABLE, 0)?,
            pending: 0,
            previous: None,
            width: 9,
            first_free: FIRST_DYNAMIC,
        })
    }

    fn control<R: Read, P: FnMut() -> io::Result<()>>(
        &mut self,
        bits: &mut Bits<R, P>,
    ) -> io::Result<()> {
        if self.previous.is_none() {
            return Err(invalid());
        }
        match bits.get(self.width)? {
            1 if self.width < 13 => self.width += 1,
            2 => {
                bits.charge(2 * TABLE as u64)?;
                self.parents.fill(false);
                for &prefix in &self.prefixes[FIRST_DYNAMIC..] {
                    if prefix != FREE {
                        self.parents[usize::from(prefix)] = true;
                    }
                }
                for (slot, &retained) in self.prefixes[FIRST_DYNAMIC..]
                    .iter_mut()
                    .zip(&self.parents[FIRST_DYNAMIC..])
                {
                    if !retained {
                        *slot = FREE;
                    }
                }
                self.first_free = FIRST_DYNAMIC;
            }
            _ => return Err(invalid()),
        }
        Ok(())
    }

    fn word<R: Read, P: FnMut() -> io::Result<()>>(
        &mut self,
        bits: &mut Bits<R, P>,
    ) -> io::Result<()> {
        let code = loop {
            let code = bits.get(self.width)? as usize;
            if code != CONTROL {
                break code;
            }
            self.control(bits)?;
        };
        // Reserve the next lowest code before expanding. If the stream uses
        // this new code immediately, its final character is the previous head.
        let mut inserted = None;
        if let Some((previous, head)) = self.previous {
            while self.first_free < TABLE && self.prefixes[self.first_free] != FREE {
                bits.charge(1)?;
                self.first_free += 1;
            }
            if self.first_free == TABLE {
                return Err(invalid());
            }
            inserted = Some(self.first_free);
            self.prefixes[self.first_free] = previous as u16;
            self.suffixes[self.first_free] = head;
            self.first_free += 1;
        }
        let mut cursor = code;
        while cursor >= FIRST_DYNAMIC {
            bits.charge(1)?;
            let parent = self.prefixes[cursor];
            if parent == FREE {
                return Err(invalid());
            }
            *self.reverse.get_mut(self.pending).ok_or_else(invalid)? = self.suffixes[cursor];
            self.pending += 1;
            cursor = usize::from(parent);
        }
        let head = u8::try_from(cursor).map_err(|_| invalid())?;
        *self.reverse.get_mut(self.pending).ok_or_else(invalid)? = head;
        self.pending += 1;
        if let Some(slot) = inserted {
            self.suffixes[slot] = head;
        }
        self.previous = Some((code, head));
        Ok(())
    }

    fn finish<R: Read, P: FnMut() -> io::Result<()>>(
        &mut self,
        bits: &mut Bits<R, P>,
    ) -> io::Result<()> {
        if self.pending != 0 {
            return Err(invalid());
        }
        while bits.available_bits() >= u64::from(self.width) {
            if bits.get(self.width)? as usize != CONTROL {
                return Err(invalid());
            }
            self.control(bits)?;
        }
        bits.finish()
    }
}

struct Reduce {
    sets: Vec<[u8; 32]>,
    lengths: [u8; 256],
    last: u8,
    length_bits: u8,
}

impl Reduce {
    fn new<R: Read, P: FnMut() -> io::Result<()>>(
        bits: &mut Bits<R, P>,
        factor: u8,
    ) -> io::Result<Self> {
        let mut model = Self {
            sets: filled(256, [0; 32])?,
            lengths: [0; 256],
            last: 0,
            length_bits: 8 - factor,
        };
        for index in (0..256).rev() {
            let count = bits.get(6)? as usize;
            let target = model.sets[index].get_mut(..count).ok_or_else(invalid)?;
            for byte in target {
                *byte = bits.get(8)? as u8;
            }
            model.lengths[index] = count as u8;
        }
        Ok(model)
    }

    fn byte<R: Read, P: FnMut() -> io::Result<()>>(
        &mut self,
        bits: &mut Bits<R, P>,
    ) -> io::Result<u8> {
        let index = usize::from(self.last);
        let count = self.lengths[index];
        self.last = if count == 0 || bits.get(1)? != 0 {
            bits.get(8)? as u8
        } else {
            // Historical readers spend at least one bit on a singleton set.
            let width = (8 - (count - 1).leading_zeros() as u8).max(1);
            let selected = bits.get(width)? as usize;
            *self.sets[index][..usize::from(count)]
                .get(selected)
                .ok_or_else(invalid)?
        };
        Ok(self.last)
    }

    fn token<R: Read, P: FnMut() -> io::Result<()>>(
        &mut self,
        bits: &mut Bits<R, P>,
    ) -> io::Result<Token> {
        let byte = self.byte(bits)?;
        if byte != REDUCE_ESCAPE {
            return Ok(Token::Byte(byte));
        }
        let instruction = self.byte(bits)?;
        if instruction == 0 {
            return Ok(Token::Byte(REDUCE_ESCAPE));
        }
        let mask = (1u16 << self.length_bits) as u8 - 1;
        let short_length = instruction & mask;
        let mut length = usize::from(short_length) + 3;
        if short_length == mask {
            length += usize::from(self.byte(bits)?);
        }
        let distance =
            (usize::from(instruction >> self.length_bits) << 8) + usize::from(self.byte(bits)?) + 1;
        Ok(Token::Copy { distance, length })
    }
}

fn wire_symbol<R: Read, P: FnMut() -> io::Result<()>>(
    tree: &Canonical,
    bits: &mut Bits<R, P>,
) -> io::Result<usize> {
    tree.symbol(|| bits.get(1).map(|bit| 1 - bit as u8))
        .map(usize::from)
}

fn read_tree<R: Read, P: FnMut() -> io::Result<()>>(
    bits: &mut Bits<R, P>,
    size: usize,
) -> io::Result<Canonical> {
    let descriptions = bits.get(8)? + 1;
    let mut lengths = [0; 256];
    let mut end = 0;
    for _ in 0..descriptions {
        let run = bits.get(8)? as usize;
        let next = end + (run >> 4) + 1;
        lengths
            .get_mut(end..next)
            .ok_or_else(invalid)?
            .fill((run & 15) as u8 + 1);
        end = next;
    }
    if end != size {
        return Err(invalid());
    }
    Canonical::from_lengths(&lengths[..end], 16, false)
}

struct Implode {
    literals: Option<Canonical>,
    lengths: Canonical,
    distances: Canonical,
    low_distance_bits: u8,
}

impl Implode {
    fn new<R: Read, P: FnMut() -> io::Result<()>>(
        bits: &mut Bits<R, P>,
        flags: u16,
    ) -> io::Result<Self> {
        Ok(Self {
            literals: if flags & 4 != 0 {
                Some(read_tree(bits, 256)?)
            } else {
                None
            },
            lengths: read_tree(bits, 64)?,
            distances: read_tree(bits, 64)?,
            low_distance_bits: if flags & 2 != 0 { 7 } else { 6 },
        })
    }

    fn token<R: Read, P: FnMut() -> io::Result<()>>(
        &mut self,
        bits: &mut Bits<R, P>,
    ) -> io::Result<Token> {
        if bits.get(1)? != 0 {
            let value = match &self.literals {
                Some(tree) => wire_symbol(tree, bits)? as u8,
                None => bits.get(8)? as u8,
            };
            return Ok(Token::Byte(value));
        }
        let low = bits.get(self.low_distance_bits)? as usize;
        let high = wire_symbol(&self.distances, bits)?;
        let code = wire_symbol(&self.lengths, bits)?;
        let extra = if code == 63 { bits.get(8)? as usize } else { 0 };
        Ok(Token::Copy {
            distance: (high << self.low_distance_bits) + low + 1,
            length: 2 + usize::from(self.literals.is_some()) + code + extra,
        })
    }
}

#[path = "zip_dcl.rs"]
mod dcl;

enum Coding {
    Shrink(Shrink),
    Reduce(Box<Reduce>),
    Implode(Implode),
    Dcl(dcl::Dcl),
}

enum Token {
    Byte(u8),
    Copy { distance: usize, length: usize },
    End,
}

/// Streaming legacy ZIP compression, with explicit DCL end-code validation
/// and exact output-size/packed-span checks for all admitted methods.
pub struct LegacyZipReader<R, P> {
    bits: Bits<R, P>,
    coding: Coding,
    history: [u8; WINDOW],
    position: usize,
    remaining: u64,
    pending: (usize, usize),
    done: bool,
    failed: bool,
}

impl<R: Read, P: FnMut() -> io::Result<()>> LegacyZipReader<R, P> {
    /// Select the format from the member header and cap bit and dictionary work.
    pub fn new(
        source: R,
        method: u16,
        flags: u16,
        packed: u64,
        size: u64,
        poll: P,
    ) -> io::Result<Self> {
        if packed > u64::MAX / 8 {
            return Err(invalid());
        }
        let work = size
            .saturating_mul(16)
            .saturating_add(packed.saturating_mul(32))
            .saturating_add(16 << 20)
            .min(128 << 30);
        let mut bits = Bits::with_poll(source, packed, work, poll);
        let coding = match method {
            1 => Coding::Shrink(Shrink::new()?),
            2..=5 => Coding::Reduce(Box::new(Reduce::new(&mut bits, method as u8 - 1)?)),
            6 => Coding::Implode(Implode::new(&mut bits, flags)?),
            10 => Coding::Dcl(dcl::Dcl::new(&mut bits)?),
            _ => return Err(io::ErrorKind::Unsupported.into()),
        };
        Ok(Self {
            bits,
            coding,
            history: [0; WINDOW],
            position: 0,
            remaining: size,
            pending: (0, 0),
            done: false,
            failed: false,
        })
    }

    fn finish(&mut self) -> io::Result<()> {
        match &mut self.coding {
            Coding::Shrink(shrink) => shrink.finish(&mut self.bits)?,
            Coding::Dcl(dcl) => {
                if !matches!(dcl.token(&mut self.bits)?, Token::End) {
                    return Err(invalid());
                }
                self.bits.finish_ignored_padding()?;
            }
            Coding::Reduce(_) | Coding::Implode(_) => self.bits.finish_ignored_padding()?,
        }
        self.done = true;
        Ok(())
    }

    fn read_chunk(&mut self, output: &mut [u8]) -> io::Result<usize> {
        let mut written = 0;
        let capacity = output.len().min(READ_QUANTUM);
        while written < capacity && self.remaining != 0 {
            let byte = if let Coding::Shrink(shrink) = &mut self.coding {
                if shrink.pending == 0 {
                    shrink.word(&mut self.bits)?;
                    if shrink.pending as u64 > self.remaining {
                        return Err(invalid());
                    }
                }
                shrink.pending -= 1;
                shrink.reverse[shrink.pending]
            } else if self.pending.1 != 0 {
                self.pending.1 -= 1;
                self.history[(self.position + WINDOW - self.pending.0) % WINDOW]
            } else {
                let token = match &mut self.coding {
                    Coding::Reduce(decoder) => decoder.token(&mut self.bits)?,
                    Coding::Implode(decoder) => decoder.token(&mut self.bits)?,
                    Coding::Dcl(decoder) => decoder.token(&mut self.bits)?,
                    Coding::Shrink(_) => return Err(invalid()),
                };
                match token {
                    Token::Byte(value) => value,
                    Token::Copy { distance, length } => {
                        if length as u64 > self.remaining {
                            return Err(invalid());
                        }
                        self.pending = (distance, length);
                        continue;
                    }
                    Token::End => return Err(invalid()),
                }
            };
            self.bits.charge(1)?;
            self.history[self.position] = byte;
            self.position = (self.position + 1) % WINDOW;
            output[written] = byte;
            written += 1;
            self.remaining -= 1;
        }
        if self.remaining == 0 {
            self.finish()?;
        }
        Ok(written)
    }
}

impl<R: Read, P: FnMut() -> io::Result<()>> Read for LegacyZipReader<R, P> {
    fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
        if self.failed {
            return Err(invalid());
        }
        if output.is_empty() || self.done {
            return Ok(0);
        }
        self.read_chunk(output).inspect_err(|_| self.failed = true)
    }
}
