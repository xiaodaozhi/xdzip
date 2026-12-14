//! Sequential JPEG marker grammar and entropy reconstruction, ITU-T T.81 B/F.

use super::{invalid, unsupported};
use std::io;

pub(super) type Block = [i16; 64];

#[derive(Clone, Copy)]
struct FrameComponent {
    id: u8,
    across: usize,
    down: usize,
    quant: usize,
}

pub(super) struct ScanComponent {
    pub across: usize,
    pub down: usize,
    pub quant: [u16; 64],
    pub dc: Huffman,
    pub ac: Huffman,
}

pub(super) struct ScanHeader {
    pub columns: usize,
    pub rows: usize,
    pub restart: usize,
    pub components: Vec<ScanComponent>,
}

#[derive(Clone, Copy)]
pub(super) struct Huffman([(u16, u8); 256]);

#[derive(Default)]
pub(super) struct Headers {
    frame_seen: bool,
    scan_seen: bool,
    width: usize,
    height: usize,
    components: Vec<FrameComponent>,
    quant: [Option<[u16; 64]>; 4],
    huffman: [[Option<Huffman>; 4]; 2],
    restart: usize,
    seen_components: u8,
}

impl Headers {
    pub(super) fn complete(&self) -> bool {
        self.scan_seen && self.seen_components == (1 << self.components.len()) - 1
    }

    pub(super) fn read_bundle(&mut self, mut bytes: &[u8]) -> io::Result<Option<ScanHeader>> {
        if !self.frame_seen && !self.scan_seen {
            let soi = bytes
                .windows(2)
                .take(128)
                .position(|word| word == [0xff, 0xd8])
                .ok_or_else(invalid)?;
            bytes = &bytes[soi + 2..];
        }
        while !bytes.is_empty() {
            if bytes[0] != 0xff {
                return Err(invalid());
            }
            let first = bytes
                .iter()
                .position(|&byte| byte != 0xff)
                .ok_or_else(invalid)?;
            let marker = bytes[first];
            bytes = &bytes[first + 1..];
            if marker == 0xd9 {
                return self.complete().then_some(None).ok_or_else(invalid);
            }
            if marker == 0x01 {
                continue;
            }
            if matches!(marker, 0x00 | 0xd0..=0xd8 | 0xff) {
                return Err(invalid());
            }
            let length = usize::from(word(bytes)?);
            let (segment, tail) = bytes.split_at_checked(length).ok_or_else(invalid)?;
            let segment = segment.get(2..).ok_or_else(invalid)?;
            bytes = tail;
            match marker {
                0xc0 | 0xc1 => self.frame(segment, marker == 0xc0)?,
                0xc4 => self.huffman_tables(segment)?,
                0xdb => self.quant_tables(segment)?,
                0xdd if segment.len() == 2 => self.restart = usize::from(word(segment)?),
                0xdd => return Err(invalid()),
                0xda if bytes.is_empty() => return self.start_scan(segment).map(Some),
                0xda => return Err(invalid()),
                0xc2..=0xcf | 0xdc | 0xde | 0xdf => return Err(unsupported()),
                _ => {}
            }
        }
        // The documented final bundle can omit EOI if the original JPEG does.
        self.complete().then_some(None).ok_or_else(invalid)
    }

    fn frame(&mut self, bytes: &[u8], baseline: bool) -> io::Result<()> {
        let (&precision, bytes) = bytes.split_first().ok_or_else(invalid)?;
        if precision != 8 && (baseline || precision != 12) {
            return Err(unsupported());
        }
        let dimensions = bytes.get(..5).ok_or_else(invalid)?;
        self.height = usize::from(word(dimensions)?);
        self.width = usize::from(word(&dimensions[2..])?);
        let count = usize::from(dimensions[4]);
        if self.frame_seen
            || self.width == 0
            || self.height == 0
            || !(1..=4).contains(&count)
            || bytes.len() != 5 + 3 * count
        {
            return Err(invalid());
        }
        for triplet in bytes[5..].as_chunks::<3>().0 {
            let across = usize::from(triplet[1] >> 4);
            let down = usize::from(triplet[1] & 15);
            let id = triplet[0];
            let quant = usize::from(triplet[2]);
            if !(1..=4).contains(&across)
                || !(1..=4).contains(&down)
                || quant > 3
                || self.components.iter().any(|component| component.id == id)
            {
                return Err(invalid());
            }
            self.components.push(FrameComponent {
                id,
                across,
                down,
                quant,
            });
        }
        self.frame_seen = true;
        Ok(())
    }

    fn quant_tables(&mut self, mut bytes: &[u8]) -> io::Result<()> {
        while let Some((&selector, rest)) = bytes.split_first() {
            let index = usize::from(selector & 15);
            let slot = self.quant.get_mut(index).ok_or_else(invalid)?;
            let mut values = [0; 64];
            match selector >> 4 {
                0 => {
                    let (data, left) = rest.split_at_checked(64).ok_or_else(invalid)?;
                    for (value, &byte) in values.iter_mut().zip(data) {
                        *value = u16::from(byte);
                    }
                    bytes = left;
                }
                1 => {
                    let (data, left) = rest.split_at_checked(128).ok_or_else(invalid)?;
                    for (value, pair) in values.iter_mut().zip(data.as_chunks::<2>().0) {
                        *value = u16::from_be_bytes(*pair);
                    }
                    bytes = left;
                }
                _ => return Err(invalid()),
            }
            if values.contains(&0) {
                return Err(invalid());
            }
            *slot = Some(values);
        }
        Ok(())
    }

    fn huffman_tables(&mut self, mut bytes: &[u8]) -> io::Result<()> {
        while let Some((&selector, rest)) = bytes.split_first() {
            let slot = self
                .huffman
                .get_mut(usize::from(selector >> 4))
                .and_then(|group| group.get_mut(usize::from(selector & 15)))
                .ok_or_else(invalid)?;
            let (counts, rest) = rest.split_at_checked(16).ok_or_else(invalid)?;
            let total: usize = counts.iter().map(|&count| usize::from(count)).sum();
            let (symbols, left) = rest.split_at_checked(total).ok_or_else(invalid)?;
            let mut table = [(0, 0); 256];
            let mut offset = 0;
            let mut code = 0u32;
            for (bit, &count) in counts.iter().enumerate() {
                let width = bit + 1;
                if code + u32::from(count) >= 1 << width {
                    return Err(invalid());
                }
                for &symbol in &symbols[offset..offset + usize::from(count)] {
                    let cell = &mut table[usize::from(symbol)];
                    if cell.1 != 0 {
                        return Err(invalid());
                    }
                    *cell = (code as u16, width as u8);
                    code += 1;
                }
                offset += usize::from(count);
                code <<= 1;
            }
            *slot = Some(Huffman(table));
            bytes = left;
        }
        Ok(())
    }

    fn start_scan(&mut self, bytes: &[u8]) -> io::Result<ScanHeader> {
        let (&count, bytes) = bytes.split_first().ok_or_else(invalid)?;
        let count = usize::from(count);
        if count == 0 || count > self.components.len() || bytes.len() != 2 * count + 3 {
            return Err(invalid());
        }
        if bytes[2 * count..] != [0, 63, 0] {
            return Err(unsupported());
        }
        let max_x = self
            .components
            .iter()
            .map(|item| item.across)
            .max()
            .unwrap();
        let max_y = self.components.iter().map(|item| item.down).max().unwrap();
        let mut columns = self.width.div_ceil(8 * max_x);
        let mut rows = self.height.div_ceil(8 * max_y);
        let mut components = Vec::with_capacity(count);
        for pair in bytes[..2 * count].as_chunks::<2>().0 {
            let index = self
                .components
                .iter()
                .position(|item| item.id == pair[0])
                .ok_or_else(invalid)?;
            if self.seen_components & (1 << index) != 0 {
                return Err(invalid());
            }
            self.seen_components |= 1 << index;
            let component = self.components[index];
            let (across, down) = if count == 1 {
                columns = (self.width * component.across).div_ceil(8 * max_x);
                rows = (self.height * component.down).div_ceil(8 * max_y);
                (1, 1)
            } else {
                (component.across, component.down)
            };
            let dc = self.huffman[0]
                .get(usize::from(pair[1] >> 4))
                .copied()
                .flatten()
                .ok_or_else(invalid)?;
            let ac = self.huffman[1]
                .get(usize::from(pair[1] & 15))
                .copied()
                .flatten()
                .ok_or_else(invalid)?;
            let quant = self.quant[component.quant].ok_or_else(invalid)?;
            components.push(ScanComponent {
                across,
                down,
                quant,
                dc,
                ac,
            });
        }
        if components
            .iter()
            .map(|item| item.across * item.down)
            .sum::<usize>()
            > 10
        {
            return Err(unsupported());
        }
        self.scan_seen = true;
        Ok(ScanHeader {
            columns,
            rows,
            restart: self.restart,
            components,
        })
    }
}

fn word(bytes: &[u8]) -> io::Result<u16> {
    let pair = bytes.first_chunk::<2>().ok_or_else(invalid)?;
    Ok(u16::from_be_bytes(*pair))
}

#[derive(Default)]
pub(super) struct Bits {
    pending: u32,
    width: u8,
}

impl Bits {
    fn put(&mut self, value: u16, width: u8, into: &mut Vec<u8>) {
        self.pending = (self.pending << width) | u32::from(value);
        self.width += width;
        while self.width >= 8 {
            self.width -= 8;
            let byte = (self.pending >> self.width) as u8;
            into.push(byte);
            if byte == 0xff {
                into.push(0);
            }
        }
        self.pending &= (1 << self.width) - 1;
    }

    fn symbol(&mut self, table: &Huffman, symbol: usize, into: &mut Vec<u8>) -> io::Result<()> {
        let (code, width) = table.0[symbol];
        if width == 0 {
            return Err(invalid());
        }
        self.put(code, width, into);
        Ok(())
    }

    fn value(&mut self, value: i32, width: u8, into: &mut Vec<u8>) {
        let encoded = if value < 0 {
            (1 << width) - 1 + value
        } else {
            value
        };
        self.put(encoded as u16, width, into);
    }

    pub(super) fn block(
        &mut self,
        block: &Block,
        last_dc: &mut i16,
        component: &ScanComponent,
        into: &mut Vec<u8>,
    ) -> io::Result<()> {
        let dc = i32::from(block[0]) - i32::from(*last_dc);
        *last_dc = block[0];
        let width = category(dc.unsigned_abs());
        self.symbol(&component.dc, usize::from(width), into)?;
        self.value(dc, width, into);

        let mut zeros = 0;
        for &ac in &block[1..] {
            if ac == 0 {
                zeros += 1;
                continue;
            }
            while zeros >= 16 {
                self.symbol(&component.ac, 0xf0, into)?;
                zeros -= 16;
            }
            let width = category(u32::from(ac.unsigned_abs()));
            self.symbol(&component.ac, (zeros << 4) | usize::from(width), into)?;
            self.value(i32::from(ac), width, into);
            zeros = 0;
        }
        if zeros != 0 {
            self.symbol(&component.ac, 0, into)?;
        }
        Ok(())
    }

    pub(super) fn flush(&mut self, pad: bool, into: &mut Vec<u8>) {
        let width = (8 - self.width) % 8;
        self.put(if pad { (1 << width) - 1 } else { 0 }, width, into);
    }
}

pub(super) fn category(value: u32) -> u8 {
    (u32::BITS - value.leading_zeros()) as u8
}
