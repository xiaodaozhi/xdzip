//! DCT coefficient prediction and probability contexts for the ZIPX wire format.

use super::{
    arithmetic::{Bin, Decoder},
    invalid,
    markers::{Block, category},
};
use std::io::{self, Read};

const ZIGZAG: [[usize; 8]; 8] = [
    [0, 1, 5, 6, 14, 15, 27, 28],
    [2, 4, 7, 13, 16, 26, 29, 42],
    [3, 8, 12, 17, 25, 30, 41, 43],
    [9, 11, 18, 24, 31, 40, 44, 53],
    [10, 19, 23, 32, 39, 45, 52, 54],
    [20, 22, 33, 38, 46, 51, 55, 60],
    [21, 34, 37, 47, 50, 56, 59, 61],
    [35, 36, 48, 49, 57, 58, 62, 63],
];
const POSITION: [(usize, usize); 64] = {
    let mut cells = [(0, 0); 64];
    let mut i = 0;
    while i < 64 {
        cells[ZIGZAG[i / 8][i % 8]] = (i / 8, i % 8);
        i += 1;
    }
    cells
};
const REGION: [u64; 64] = {
    let mut regions = [0; 64];
    let mut i = 0;
    while i < 64 {
        let (row, column) = POSITION[i];
        let mut k = i + 1;
        while k < 64 {
            let (r, c) = POSITION[k];
            if r >= row && c >= column {
                regions[i] |= 1 << k;
            }
            k += 1;
        }
        i += 1;
    }
    regions
};
const SIGN_CONTEXT: [usize; 64] = {
    let mut context = [27; 64];
    let mut count = 0;
    let mut k = 1;
    while k < 64 {
        let (r, c) = POSITION[k];
        if r < 2 || c < 2 {
            context[k] = count;
            count += 1;
        }
        k += 1;
    }
    context
};
const EMPTY: Block = [0; 64];

pub(super) struct Model {
    end: Vec<Bin>,
    nonzero: Vec<Bin>,
    pivot: Vec<Bin>,
    ac_unary: Vec<Bin>,
    ac_remainder: Vec<Bin>,
    ac_sign: Vec<Bin>,
    dc_unary: Vec<Bin>,
    dc_remainder: Vec<Bin>,
    dc_sign: [Bin; 8],
    fixed: Bin,
}

impl Model {
    pub fn new() -> Self {
        Self {
            end: vec![Bin::ADAPTIVE; 13 * 63],
            nonzero: vec![Bin::ADAPTIVE; 63 * 3 * 6],
            pivot: vec![Bin::ADAPTIVE; 63 * 5 * 7],
            ac_unary: vec![Bin::ADAPTIVE; 3 * 9 * 9 * 9],
            ac_remainder: vec![Bin::ADAPTIVE; 3 * 7 * 13],
            ac_sign: vec![Bin::ADAPTIVE; 27 * 3 * 2],
            dc_unary: vec![Bin::ADAPTIVE; 13 * 10],
            dc_remainder: vec![Bin::ADAPTIVE; 13 * 14],
            dc_sign: [Bin::ADAPTIVE; 8],
            fixed: Bin::FIXED,
        }
    }

    pub fn block<R: Read>(
        &mut self,
        decoder: &mut Decoder<'_, R>,
        north: Option<&Block>,
        west: Option<&Block>,
        quant: &[u16; 64],
    ) -> io::Result<Block> {
        let mut current = EMPTY;
        let similar = History { north, west, quant };
        let n = north.unwrap_or(&EMPTY);
        let w = west.unwrap_or(&EMPTY);
        let neighbour_count = u32::from(north.is_some()) + u32::from(west.is_some());
        let average = (sum(n, 0) + sum(w, 0) + neighbour_count / 2) / neighbour_count.max(1);
        let base = cap(average, 12) * 63;
        let mut node = 0;
        for _ in 0..6 {
            let bit = decoder.bit(&mut self.end[base + node])?;
            node = 2 * node + 1 + usize::from(bit);
        }
        let last = node - 63;
        for k in (1..=last).rev() {
            current[k] = self.ac(decoder, &similar, &current, k, k == last)?;
        }

        let predicted = similar.predict_dc(&current);
        let ctx = cap(sum(&current, 0), 12);
        let residual = universal(
            decoder,
            &mut self.dc_unary[ctx * 10..][..10],
            &mut self.dc_remainder[ctx * 14..][..14],
        )? as i64;
        let sign = usize::from(i64::from(n[0]) < predicted) * 4
            + usize::from(i64::from(w[0]) < predicted) * 2
            + usize::from(predicted < 0);
        let value = if residual != 0 && decoder.bit(&mut self.dc_sign[sign])? {
            predicted - residual
        } else {
            predicted + residual
        };
        if !(-16384..=16383).contains(&value) {
            return Err(invalid());
        }
        current[0] = value as i16;
        Ok(current)
    }

    fn ac<R: Read>(
        &mut self,
        decoder: &mut Decoder<'_, R>,
        history: &History<'_>,
        current: &Block,
        k: usize,
        last: bool,
    ) -> io::Result<i16> {
        let (row, column) = POSITION[k];
        let border = history.border(current, k);
        let a = border.map_or_else(|| history.average(k), i64::abs) as u32;
        let b = sum(current, k);
        let nonzero = ((k - 1) * 3 + cap(a, 2)) * 6 + cap(b, 5);
        if !last && !decoder.bit(&mut self.nonzero[nonzero])? {
            return Ok(0);
        }

        let pivot = ((k - 1) * 5 + cap(a, 4)) * 7 + cap(b, 6);
        let magnitude = if decoder.bit(&mut self.pivot[pivot])? {
            let (group, order) = match (row, column) {
                (0, x) => (0, x - 1),
                (y, 0) => (1, y - 1),
                _ => (2, usize::from(category((k - 4) as u32))),
            };
            let unary = ((group * 9 + cap(a, 8)) * 9 + cap(b, 8)) * 9;
            let trailing = (group * 7 + order) * 13;
            2 + universal(
                decoder,
                &mut self.ac_unary[unary..][..9],
                &mut self.ac_remainder[trailing..][..13],
            )?
        } else {
            1
        };
        if magnitude > 16383 {
            return Err(invalid());
        }

        let sign = match (border, row, column) {
            (Some(value), _, _) => value,
            (_, 1, 1) => i64::from(history.north(k).signum() + history.west(k).signum()),
            (_, 1, _) => i64::from(history.north(k)),
            (_, _, 1) => i64::from(history.west(k)),
            _ => 0,
        };
        let bin = if sign != 0 {
            let category = usize::from(category(magnitude) / 2).min(2);
            &mut self.ac_sign[(SIGN_CONTEXT[k] * 3 + category) * 2 + usize::from(sign < 0)]
        } else {
            &mut self.fixed
        };
        if decoder.bit(bin)? {
            Ok(-(magnitude as i16))
        } else {
            Ok(magnitude as i16)
        }
    }
}

fn cap(value: u32, limit: usize) -> usize {
    usize::from(category(value)).min(limit)
}

fn sum(block: &Block, k: usize) -> u32 {
    let mut region = REGION[k];
    let mut total = 0;
    while region != 0 {
        total += u32::from(block[region.trailing_zeros() as usize].unsigned_abs());
        region &= region - 1;
    }
    total
}

fn universal<R: Read>(
    decoder: &mut Decoder<'_, R>,
    unary: &mut [Bin],
    remainder: &mut [Bin],
) -> io::Result<u32> {
    let mut width = 0;
    while width <= remainder.len() && decoder.bit(&mut unary[width.min(unary.len() - 1)])? {
        width += 1;
    }
    if width == 0 {
        return Ok(0);
    }
    let mut value = 1;
    for bin in remainder[..width - 1].iter_mut().rev() {
        value = (value << 1) | u32::from(decoder.bit(bin)?);
    }
    Ok(value)
}

struct History<'a> {
    north: Option<&'a Block>,
    west: Option<&'a Block>,
    quant: &'a [u16; 64],
}

impl History<'_> {
    fn north(&self, k: usize) -> i16 {
        self.north.unwrap_or(&EMPTY)[k]
    }
    fn west(&self, k: usize) -> i16 {
        self.west.unwrap_or(&EMPTY)[k]
    }

    fn average(&self, k: usize) -> i64 {
        let (r, c) = POSITION[k];
        let combined = |at: usize| {
            i64::from(self.north(at).unsigned_abs()) + i64::from(self.west(at).unsigned_abs())
        };
        let mut total = combined(k);
        let mut count = 1;
        for at in [ZIGZAG[r - 1][c], ZIGZAG[r][c - 1], ZIGZAG[r - 1][c - 1]] {
            if at != 0 {
                total += combined(at) * i64::from(self.quant[at]) / i64::from(self.quant[k]);
                count += 1;
            }
        }
        (total + count) / (2 * count)
    }

    fn border(&self, current: &Block, k: usize) -> Option<i64> {
        let (row, column) = POSITION[k];
        let (adjacent, own, other) = match (row, column) {
            (0, c) => (ZIGZAG[1][c], self.north(k), self.north(ZIGZAG[1][c])),
            (r, 0) => (ZIGZAG[r][1], self.west(k), self.west(ZIGZAG[r][1])),
            _ => return None,
        };
        Some(
            i64::from(own)
                - (i64::from(other) + i64::from(current[adjacent]))
                    * i64::from(self.quant[adjacent])
                    / i64::from(self.quant[k]),
        )
    }

    fn predict_dc(&self, current: &Block) -> i64 {
        let edge = |other: &Block, k: usize| {
            let divisor = i64::from(self.quant[0]);
            let correction =
                11038 * i64::from(self.quant[k]) * (i64::from(other[k]) + i64::from(current[k]));
            let raw = 10000 * divisor * i64::from(other[0]) - correction;
            (raw + raw.signum() * 5000 * divisor) / (10000 * divisor)
        };
        match (self.north, self.west) {
            (None, None) => 0,
            (Some(n), None) => edge(n, 2),
            (None, Some(w)) => edge(w, 1),
            (Some(n), Some(w)) => {
                let distance = |neighbour: &Block, vertical: bool| {
                    (1..8)
                        .map(|i| {
                            let at = if vertical { ZIGZAG[i][0] } else { ZIGZAG[0][i] };
                            (i32::from(neighbour[at]) - i32::from(current[at])).abs()
                        })
                        .sum::<i32>()
                };
                let delta = distance(n, true) - distance(w, false);
                let weight = 1i64 << delta.unsigned_abs().min(31);
                let (n, w) = (edge(n, 2), edge(w, 1));
                if delta > 0 {
                    (n + w * weight) / (1 + weight)
                } else {
                    (n * weight + w) / (1 + weight)
                }
            }
        }
    }
}
