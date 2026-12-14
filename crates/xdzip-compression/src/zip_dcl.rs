//! Fixed PKWARE DCL codes. The format description by Ben Rudiak-Gould
//! and zlib contrib/blast serve as wire and interoperability references.

use super::{Bits, Canonical, Token, invalid, wire_symbol};
use std::io::{self, Read};

const LITERAL_WIDTH_RUNS: &[u8] = &[
    11, 124, 8, 7, 28, 7, 188, 13, 76, 4, 10, 8, 12, 10, 12, 10, 8, 23, 8, 9, 7, 6, 7, 8, 7, 6, 55,
    8, 23, 24, 12, 11, 7, 9, 11, 12, 6, 7, 22, 5, 7, 24, 6, 11, 9, 6, 7, 22, 7, 11, 38, 7, 9, 8,
    25, 11, 8, 11, 9, 12, 8, 12, 5, 38, 5, 38, 5, 11, 7, 5, 6, 21, 6, 10, 53, 8, 7, 24, 10, 27, 44,
    253, 253, 253, 252, 252, 252, 13, 12, 45, 12, 45, 12, 61, 12, 45, 44, 173,
];
const LENGTH_WIDTH_RUNS: &[u8] = &[2, 35, 36, 53, 38, 23];
const DISTANCE_WIDTH_RUNS: &[u8] = &[2, 20, 53, 230, 247, 151, 248];

fn codebook(runs: &[u8], count: usize) -> io::Result<Canonical> {
    let mut widths = [0; 256];
    let mut start = 0;
    for &run in runs {
        let end = start + 1 + usize::from(run >> 4);
        widths
            .get_mut(start..end)
            .ok_or_else(invalid)?
            .fill(run & 15);
        start = end;
    }
    if start != count {
        return Err(invalid());
    }
    Canonical::from_lengths(&widths[..count], 13, false)
}

pub(super) struct Dcl {
    literals: Option<Canonical>,
    lengths: Canonical,
    distances: Canonical,
    dictionary: u8,
    produced: u64,
}

impl Dcl {
    pub(super) fn new<R: Read, P: FnMut() -> io::Result<()>>(
        bits: &mut Bits<R, P>,
    ) -> io::Result<Self> {
        let literals = match bits.get(8)? {
            0 => None,
            1 => Some(codebook(LITERAL_WIDTH_RUNS, 256)?),
            _ => return Err(invalid()),
        };
        let dictionary = bits.get(8)? as u8;
        if !(4..=6).contains(&dictionary) {
            return Err(invalid());
        }
        Ok(Self {
            literals,
            lengths: codebook(LENGTH_WIDTH_RUNS, 16)?,
            distances: codebook(DISTANCE_WIDTH_RUNS, 64)?,
            dictionary,
            produced: 0,
        })
    }

    pub(super) fn token<R: Read, P: FnMut() -> io::Result<()>>(
        &mut self,
        bits: &mut Bits<R, P>,
    ) -> io::Result<Token> {
        if bits.get(1)? == 0 {
            let literal = match &self.literals {
                Some(tree) => wire_symbol(tree, bits)? as u8,
                None => bits.get(8)? as u8,
            };
            self.produced = self.produced.checked_add(1).ok_or_else(invalid)?;
            return Ok(Token::Byte(literal));
        }
        let symbol = wire_symbol(&self.lengths, bits)?;
        let length = match symbol {
            0 => 3,
            1 => 2,
            2..=7 => symbol + 2,
            8..=15 => {
                let extra_width = (symbol - 7) as u8;
                (1 << extra_width) + 8 + bits.get(extra_width)? as usize
            }
            _ => return Err(invalid()),
        };
        if length == 519 {
            return Ok(Token::End);
        }
        let width = if length == 2 { 2 } else { self.dictionary };
        let high = wire_symbol(&self.distances, bits)?;
        let low = bits.get(width)? as usize;
        let distance = (high << width) + low + 1;
        if distance as u64 > self.produced {
            return Err(invalid());
        }
        self.produced = self
            .produced
            .checked_add(length as u64)
            .ok_or_else(invalid)?;
        Ok(Token::Copy { distance, length })
    }
}
