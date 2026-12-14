//! MPEG-1 Layer III bit fields and frame slot assembly (ISO/IEC 11172-3).
use super::{
    Granule, Header,
    codebooks::BOOKS,
    granule::{LINBITS, MAXIMA, SCALE_WIDTH, Spectrum, codebook},
    invalid,
};
use std::collections::VecDeque;
use std::io;

#[derive(Default)]
pub(super) struct Bits {
    pub bytes: Vec<u8>,
    pub count: usize,
}

impl Bits {
    pub fn put(&mut self, bits: usize, width: usize) -> io::Result<()> {
        if bits >= 1 << width {
            return Err(invalid());
        }
        for i in (0..width).rev() {
            let offset = self.count % 8;
            if offset == 0 {
                self.bytes.push(0);
            }
            *self.bytes.last_mut().unwrap() |= ((bits >> i & 1) as u8) << (7 - offset);
            self.count += 1;
        }
        Ok(())
    }

    fn huffman(&mut self, table: usize, index: usize) -> io::Result<()> {
        let code = BOOKS[table].get(index).ok_or_else(invalid)?;
        self.put((code >> 5) as usize, (code & 31) as usize)
    }

    pub fn spectrum(
        &mut self,
        item: &Granule,
        spectrum: &Spectrum,
        small_end: usize,
    ) -> io::Result<()> {
        let [first, second, end] = item.boundaries.map(usize::from);
        if end > small_end || !first.is_multiple_of(2) || !second.is_multiple_of(2) {
            return Err(invalid());
        }
        for i in (0..end).step_by(2) {
            let table =
                usize::from(item.tables[usize::from(i >= first) + usize::from(i >= second)]);
            let max = MAXIMA[table];
            let width = LINBITS[table];
            let a = spectrum.values[i];
            let b = spectrum.values[i + 1];
            let [x, y] = [a, b].map(|v| usize::from(v.unsigned_abs()));
            if table == 0 {
                continue;
            }
            let book = codebook(table);
            if book == 0 || (width == 0 && x.max(y) > max) {
                return Err(invalid());
            }
            self.huffman(book, x.min(max) * (max + 1) + y.min(max))?;
            for (value, magnitude) in [(a, x), (b, y)] {
                if width != 0 && magnitude >= 15 {
                    self.put(magnitude - 15, width)?;
                }
                if magnitude != 0 {
                    self.put(usize::from(value < 0), 1)?;
                }
            }
        }
        for quad in spectrum.values[end..small_end].as_chunks::<4>().0 {
            let mut code = 0;
            for value in quad {
                code = (code << 1) | usize::from(*value != 0);
            }
            self.huffman(32 + usize::from(item.quad_table), code)?;
            for &value in quad {
                if value != 0 {
                    self.put(usize::from(value < 0), 1)?;
                }
            }
        }
        for &bit in &spectrum.stuffing {
            self.put(usize::from(bit), 1)?;
        }
        Ok(())
    }

    pub fn scalefactors(
        &mut self,
        item: &Granule,
        values: [u8; 36],
        second: bool,
        share: u8,
    ) -> io::Result<()> {
        let widths = SCALE_WIDTH[usize::from(item.scale)];
        if item.window == 2 {
            for window in values.as_chunks::<12>().0 {
                for (i, &value) in window.iter().enumerate() {
                    self.put(usize::from(value), widths[i / 6])?;
                }
            }
        } else {
            let ends = [0, 6, 11, 16, 21];
            for group in 0..4 {
                if second && share & (8 >> group) != 0 {
                    continue;
                }
                for &value in &values[ends[group]..ends[group + 1]] {
                    self.put(usize::from(value), widths[group / 2])?;
                }
            }
        }
        Ok(())
    }
}

pub(super) fn header_bytes(
    header: Header,
    granules: [[Granule; 2]; 2],
    bitrate: usize,
    padding: usize,
    middle: usize,
    reservoir: usize,
    repairs: Option<&[u8]>,
) -> io::Result<(Vec<u8>, usize)> {
    let mut private = usize::from(header.media_flags >> 4 & 1);
    let mut copyright = usize::from(header.media_flags >> 5 & 1);
    let mut original = usize::from(header.media_flags >> 6 & 1);
    let mut start = reservoir;
    if let Some(record) = repairs {
        private = usize::from(record[0] >> 7);
        original = usize::from(record[0] >> 6 & 1);
        copyright = usize::from(record[0] >> 5 & 1);
        start = usize::from(record[0] & 1) * 256 + usize::from(record[1]);
    }
    if middle != 0 && header.mode != 1 {
        return Err(invalid());
    }
    let extension = if header.mode == 1 {
        (middle << 1) | usize::from(header.source_flags & 0x20 != 0)
    } else {
        0
    };
    let mut bits = Bits {
        count: 32,
        bytes: vec![
            0xff,
            if header.crc_bytes() == 0 { 0xfb } else { 0xfa },
            ((bitrate << 4) | (header.rate << 2) | (padding << 1) | private) as u8,
            ((header.mode << 6)
                | (extension << 4)
                | (copyright << 3)
                | (original << 2)
                | usize::from(header.media_flags >> 2 & 3)) as u8,
        ],
    };
    bits.put(start, 9)?;
    bits.put(0, if header.channels() == 1 { 5 } else { 3 })?;
    for channel in &granules[..header.channels()] {
        bits.put(usize::from(channel[0].share), 4)?;
    }
    for step in 0..2 {
        for (ch, channel) in granules[..header.channels()].iter().enumerate() {
            let mut g = channel[step];
            if let Some(record) = repairs {
                let i = 2 + (ch * 2 + step) * 4;
                g.bits = u16::from(record[i]) * 16 + u16::from(record[i + 1] >> 4);
                g.scale = record[i + 1] & 15;
                g.big_pairs = u16::from(record[i + 2]) * 2 + u16::from(record[i + 3] >> 7);
            }
            side(&mut bits, g)?;
        }
    }
    if bits.bytes.len() != 4 + header.side_bytes() {
        return Err(invalid());
    }
    if header.crc_bytes() != 0 {
        let mut crc = 0xffffu16;
        for &byte in &bits.bytes[2..] {
            crc ^= u16::from(byte) << 8;
            for _ in 0..8 {
                crc = if crc & 0x8000 != 0 {
                    (crc << 1) ^ 0x8005
                } else {
                    crc << 1
                };
            }
        }
        bits.bytes.splice(4..4, crc.to_be_bytes());
    }
    Ok((bits.bytes, start))
}

fn side(bits: &mut Bits, g: Granule) -> io::Result<()> {
    if g.big_pairs > 288 {
        return Err(invalid());
    }
    for (value, width) in [
        (g.bits, 12),
        (g.big_pairs, 9),
        (u16::from(g.gain), 8),
        (u16::from(g.scale), 4),
        (u16::from(g.switched), 1),
    ] {
        bits.put(usize::from(value), width)?;
    }
    if g.switched {
        bits.put(usize::from(g.window), 2)?;
        bits.put(0, 1)?;
    }
    let count = if g.switched { 2 } else { 3 };
    for &table in &g.tables[..count] {
        bits.put(usize::from(table), 5)?;
    }
    if g.switched {
        for gain in g.subgain {
            bits.put(usize::from(gain), 3)?;
        }
    } else {
        bits.put(usize::from(g.region[0]), 4)?;
        bits.put(usize::from(g.region[1]), 3)?;
    }
    for flag in [g.pre, g.coarse, g.quad_table] {
        bits.put(usize::from(flag), 1)?;
    }
    Ok(())
}

struct Frame {
    header: Vec<u8>,
    data: usize,
}

#[derive(Default)]
pub(super) struct Reservoir {
    pending: VecDeque<Frame>,
    bytes: VecDeque<u8>,
    slot_offset: usize,
    data_offset: usize,
}

impl Reservoir {
    pub fn add(
        &mut self,
        header: Vec<u8>,
        size: usize,
        start: usize,
        bits: Bits,
    ) -> io::Result<()> {
        let body = size.checked_sub(header.len()).ok_or_else(invalid)?;
        if self.slot_offset.checked_sub(start) != Some(self.data_offset)
            || !bits.count.is_multiple_of(8)
        {
            return Err(invalid());
        }
        self.slot_offset += body;
        self.data_offset += bits.bytes.len();
        if self.data_offset > self.slot_offset || self.slot_offset - self.data_offset > 511 {
            return Err(invalid());
        }
        self.bytes.extend(bits.bytes);
        self.pending.push_back(Frame { header, data: body });
        Ok(())
    }

    pub fn emit(&mut self, output: &mut Vec<u8>) {
        while self
            .pending
            .front()
            .is_some_and(|frame| frame.data <= self.bytes.len())
        {
            let frame = self.pending.pop_front().unwrap();
            output.extend(frame.header);
            output.extend(self.bytes.drain(..frame.data));
        }
    }

    pub fn is_empty(&self) -> bool {
        self.pending.is_empty() && self.bytes.is_empty() && self.slot_offset == self.data_offset
    }
}
