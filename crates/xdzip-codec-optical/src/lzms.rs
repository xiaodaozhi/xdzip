//! LZMS uses a forward binary range stream and reverse 16-bit Huffman words.
//! Each chunk has independent models. Only fully decoded, SHA-1 checked WIM
//! resources are eligible for publication by the host.
use crate::wire::*;
use std::cmp::Reverse;
use std::collections::BinaryHeap;
use xdzip_codec_api::ScanError::{Invalid, Limit};

struct Input<'a> {
    data: &'a [u8],
    front: usize,
    back: usize,
    bits: u64,
    left: u32,
    range: u32,
    code: u32,
    history: [[u64; 64]; 8],
    state: [usize; 8],
}
impl Input<'_> {
    fn decision(&mut self, model: usize) -> Result<usize> {
        if self.range < 65536 {
            self.range <<= 16;
            self.code = (self.code << 16) | u16le(self.data, self.front)? as u32;
            self.front += 2;
        }
        let state = &mut self.state[model];
        let history = &mut self.history[model][*state];
        let split = (self.range >> 6) * history.count_zeros().clamp(1, 63);
        let bit = usize::from(self.code >= split);
        if bit != 0 {
            self.range -= split;
            self.code -= split;
        } else {
            self.range = split;
        }
        *state = (*state * 2 + bit) & [15, 31, 63, 63, 63, 63, 63, 63][model];
        *history = (*history << 1) | bit as u64;
        Ok(bit)
    }
    fn take(&mut self, n: u32) -> Result<usize> {
        while self.left < n {
            self.back = self.back.checked_sub(2).ok_or(Invalid)?;
            self.bits = (self.bits << 16) | u64::from(u16le(self.data, self.back)?);
            self.left += 16;
        }
        self.left -= n;
        Ok(((self.bits >> self.left) & ((1u64 << n) - 1)) as usize)
    }
}
struct Book {
    frequencies: Vec<u32>,
    interval: usize,
    next: usize,
    symbols: Vec<usize>,
    ranges: Vec<(usize, usize, usize)>,
}
impl Book {
    fn new(n: usize, interval: usize) -> Self {
        Self {
            frequencies: vec![1; n.max(2)],
            interval,
            next: 0,
            symbols: vec![],
            ranges: vec![],
        }
    }
    fn rebuild(&mut self) -> Result<()> {
        let n = self.frequencies.len();
        // Equal weights favor leaves, then ascending symbol / creation order.
        let mut q: BinaryHeap<_> = self
            .frequencies
            .iter()
            .enumerate()
            .map(|(i, &w)| Reverse((w, i)))
            .collect();
        let mut parents = vec![0; 2 * n - 1];
        for node in n..2 * n - 1 {
            let Reverse((a, i)) = q.pop().ok_or(Invalid)?;
            let Reverse((b, j)) = q.pop().ok_or(Invalid)?;
            parents[i] = node;
            parents[j] = node;
            q.push(Reverse((a + b, node)));
        }
        let mut depth = vec![0usize; parents.len()];
        for i in (0..parents.len() - 1).rev() {
            depth[i] = depth[parents[i]] + 1;
        }
        let mut count = [0usize; 16];
        for &d in &depth[..n] {
            *count.get_mut(d).ok_or(Invalid)? += 1;
        }
        let mut order: Vec<_> = (0..n).collect();
        order.sort_unstable_by_key(|&i| (self.frequencies[i], i));
        self.ranges.clear();
        self.symbols.clear();
        let mut code = 0;
        for &len in &count[1..] {
            let pos = self.symbols.len();
            self.ranges.push((code, code + len, pos));
            let group = &mut order[n - pos - len..n - pos];
            group.sort_unstable();
            self.symbols.extend_from_slice(group);
            code = (code + len) * 2;
        }
        self.next = self.interval;
        Ok(())
    }
    fn read(&mut self, input: &mut Input<'_>) -> Result<usize> {
        if self.next == 0 {
            self.rebuild()?;
            for w in &mut self.frequencies {
                *w = 1 + (*w >> 1);
            }
        }
        let mut code = 0;
        for &(a, b, pos) in &self.ranges {
            code = code * 2 + input.take(1)?;
            if code >= a && code < b {
                let s = self.symbols[pos + code - a];
                self.frequencies[s] += 1;
                self.next -= 1;
                return Ok(s);
            }
        }
        Err(Invalid)
    }
    fn number(&mut self, input: &mut Input<'_>, slots: &[(usize, u32)]) -> Result<usize> {
        let &(base, bits) = slots.get(self.read(input)?).ok_or(Invalid)?;
        Ok(base + input.take(bits)?)
    }
}
fn slots(counts: &[usize], max: usize) -> Vec<(usize, u32)> {
    let mut out = vec![];
    let mut base = 1;
    for (bits, &n) in counts.iter().enumerate() {
        for _ in 0..n {
            if base > max {
                return out;
            }
            out.push((base, bits as u32));
            base += 1 << bits;
        }
    }
    out
}
fn undo_filter(b: &mut [u8]) {
    let mut targets = vec![-65536i32; 65536];
    let mut anchor = -1024i32;
    let mut i = 1;
    while i + 16 < b.len() {
        let op = match b[i] {
            0xe8 => 1,
            0xe9 => {
                i += 5;
                continue;
            }
            0xff if b[i + 1] == 0x15 => 2,
            0xf0 if b[i + 1..i + 3] == [0x83, 5] => 3,
            0x48 | 0x4c
                if b[i + 2] & 7 == 5
                    && (b[i + 1] == 0x8d || b[i] == 0x48 && b[i + 1] == 0x8b && b[i + 2] < 16) =>
            {
                3
            }
            _ => {
                i += 1;
                continue;
            }
        };
        let addr = &mut b[i + op..i + op + 4];
        let mut d = u32::from_le_bytes(addr[..].try_into().unwrap());
        if i as i32 - anchor <= if op == 1 { 511 } else { 1023 } {
            d = d.wrapping_sub(i as u32);
            addr.copy_from_slice(&d.to_le_bytes());
        }
        let target = d.wrapping_add(i as u32) as u16;
        i += op + 4;
        let end = i as i32 - 1;
        if end - targets[target as usize] <= 65535 {
            anchor = end;
        }
        targets[target as usize] = end;
    }
}
pub(super) fn decode(b: &[u8], size: usize, check: impl Fn() -> Result<()>) -> Result<Vec<u8>> {
    if size > 64 << 20 {
        return Err(Limit);
    }
    if size < 2 || b.len() < 4 || !b.len().is_multiple_of(2) {
        return Err(Invalid);
    }
    let mut input = Input {
        data: b,
        front: 4,
        back: b.len(),
        bits: 0,
        left: 0,
        code: (u32::from(u16le(b, 0)?) << 16) | u32::from(u16le(b, 2)?),
        range: u32::MAX,
        history: [[0x55555555; 64]; 8],
        state: [0; 8],
    };
    let offsets = slots(
        &[
            8, 0, 9, 7, 10, 15, 15, 20, 20, 30, 33, 40, 42, 45, 60, 73, 80, 85, 95, 105, 6,
        ],
        size - 1,
    );
    let lengths = slots(
        &[
            26, 4, 6, 4, 5, 2, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 1,
        ],
        usize::MAX,
    );
    let mut literal = Book::new(256, 1024);
    let mut power = Book::new(8, 512);
    let mut length = Book::new(54, 512);
    let mut distance = [
        Book::new(offsets.len(), 1024),
        Book::new(offsets.len(), 1024),
    ];
    let mut recent = [[(1usize, 0usize), (2, 0), (3, 0), (4, 0)]; 2];
    let mut prev = None;
    let mut out = Vec::<u8>::with_capacity(size);
    let mut checkpoint = 0;
    while out.len() < size {
        if out.len() >= checkpoint {
            check()?;
            checkpoint = out.len() + 65536;
        }
        if input.decision(0)? == 0 {
            out.push(literal.read(&mut input)? as u8);
            prev = None;
            continue;
        }
        let kind = input.decision(1)?;
        let queue = &mut recent[kind];
        let model = 2 + kind * 3;
        let (offset, shift) = if input.decision(model)? == 0 {
            let shift = if kind == 1 {
                power.read(&mut input)?
            } else {
                0
            };
            let raw = distance[kind].number(&mut input, &offsets)?;
            queue.rotate_right(1);
            (raw, shift)
        } else {
            let mut rank = 0;
            while rank < 2 && input.decision(model + 1 + rank)? != 0 {
                rank += 1;
            }
            let pos = rank + usize::from(prev == Some(kind));
            let pick = queue[pos];
            queue[..=pos].rotate_right(1);
            pick
        };
        queue[0] = (offset, shift);
        prev = Some(kind);
        let n = length.number(&mut input, &lengths)?;
        let step = kind << shift;
        let distance = offset.checked_mul(1 << shift).ok_or(Invalid)?;
        if n > size - out.len() || distance > out.len().saturating_sub(step) {
            return Err(Invalid);
        }
        for idx in 0..n {
            if idx != 0 && idx % 65536 == 0 {
                check()?;
            }
            let p = out.len() - distance;
            let mut val = out[p];
            if kind == 1 {
                val = val
                    .wrapping_add(out[out.len() - step])
                    .wrapping_sub(out[p - step]);
            }
            out.push(val);
        }
    }
    undo_filter(&mut out);
    Ok(out)
}
