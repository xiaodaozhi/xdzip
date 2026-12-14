//! ZIP method 96 version 1.0. Rebuilds JPEG bytes, without decoding pixels.

mod arithmetic;
mod coefficients;
mod markers;
mod probabilities;
#[cfg(test)]
mod tests;

use self::{
    arithmetic::Decoder,
    coefficients::Model,
    markers::{Bits, Block, Headers, ScanHeader},
};
use std::io::{self, BufRead, BufReader, Read, Take};
use xdzip_codec_api::{Cancellation, ScanError};
use xdzip_compression::LzmaReader;

const MAX_BUNDLE: usize = 16 << 20;
const MAX_PLANES: usize = 128 << 20;

pub(crate) struct Reader<'a, R, F> {
    source: BufReader<Take<R>>,
    control: &'a Cancellation,
    charge: F,
    headers: Headers,
    scan: Option<Scan>,
    slice: u8,
    started: bool,
    finished: bool,
    queued: Vec<u8>,
    at: usize,
}

impl<'a, R: Read, F: FnMut(u64) -> io::Result<()>> Reader<'a, R, F> {
    pub(crate) fn new(source: R, packed: u64, control: &'a Cancellation, charge: F) -> Self {
        Self {
            source: BufReader::new(source.take(packed)),
            control,
            charge,
            headers: Headers::default(),
            scan: None,
            slice: 0,
            started: false,
            finished: false,
            queued: Vec::new(),
            at: 0,
        }
    }

    fn advance(&mut self) -> io::Result<()> {
        self.queued.clear();
        self.at = 0;
        self.control.check().map_err(io::Error::other)?;
        if !self.started {
            let mut properties = [0; 4];
            self.source.read_exact(&mut properties)?;
            let [size, version, lzma, options] = properties;
            if size < 4 || version != 0x10 || lzma != 1 || options & 0xe0 != 0 {
                return Err(unsupported());
            }
            let mut extension = [0; 251];
            self.source
                .read_exact(&mut extension[..usize::from(size - 4)])?;
            self.slice = options;
            self.started = true;
        }
        if let Some(scan) = &mut self.scan {
            if scan.next(
                &mut self.source,
                self.control,
                &mut self.charge,
                &mut self.queued,
            )? {
                self.scan = None;
            }
            return Ok(());
        }
        if self.source.fill_buf()?.is_empty() {
            if self.source.get_ref().limit() != 0 || !self.headers.complete() {
                return Err(invalid());
            }
            self.finished = true;
            return Ok(());
        }
        self.queued = self.bundle()?;
        match self.headers.read_bundle(&self.queued)? {
            Some(header) => self.scan = Some(Scan::new(header, self.slice)?),
            None => {
                if self.source.get_ref().limit() != 0 || !self.source.buffer().is_empty() {
                    return Err(invalid());
                }
                self.finished = true;
            }
        }
        Ok(())
    }

    fn bundle(&mut self) -> io::Result<Vec<u8>> {
        let mut small = [0; 4];
        self.source.read_exact(&mut small)?;
        let size = u16::from_le_bytes([small[0], small[1]]);
        let packed = u16::from_le_bytes([small[2], small[3]]);
        let (size, packed) = match (size, packed) {
            (u16::MAX, u16::MAX) => {
                let mut large = [0; 8];
                self.source.read_exact(&mut large)?;
                (
                    u32::from_le_bytes(large[..4].try_into().unwrap()) as usize,
                    u32::from_le_bytes(large[4..].try_into().unwrap()) as usize,
                )
            }
            (u16::MAX, _) | (_, u16::MAX) => return Err(invalid()),
            _ => (usize::from(size), usize::from(packed)),
        };
        if size > MAX_BUNDLE || packed > MAX_BUNDLE {
            return Err(limit());
        }
        let encoded = if packed == 0 { size } else { packed };
        if size == 0
            || encoded as u64 > self.source.get_ref().limit() + self.source.buffer().len() as u64
        {
            return Err(invalid());
        }
        let mut decoded = Vec::new();
        decoded.try_reserve_exact(size).map_err(|_| limit())?;
        decoded.resize(size, 0);
        if packed == 0 {
            self.source.read_exact(&mut decoded)?;
            return Ok(decoded);
        }
        (self.charge)(size as u64)?;
        let mut props = [0x5d; 5];
        let dictionary = (size.div_ceil(512) * 512).clamp(1024, 512 << 10) as u32;
        props[1..].copy_from_slice(&dictionary.to_le_bytes());
        let mut lzma = LzmaReader::new(
            &mut self.source,
            packed as u64,
            Some(size as u64),
            &props,
            2 << 20,
        )?;
        for chunk in decoded.chunks_mut(8192) {
            self.control.check().map_err(io::Error::other)?;
            lzma.read_exact(chunk)?;
        }
        lzma.finish()?;
        Ok(decoded)
    }
}

impl<R: Read, F: FnMut(u64) -> io::Result<()>> Read for Reader<'_, R, F> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let mut written = 0;
        while written < out.len() {
            if self.at == self.queued.len() {
                if self.finished {
                    break;
                }
                self.advance()?;
            }
            let available = &self.queued[self.at..];
            let count = available.len().min(out.len() - written);
            out[written..written + count].copy_from_slice(&available[..count]);
            self.at += count;
            written += count;
        }
        Ok(written)
    }
}

struct Plane {
    model: Model,
    blocks: Vec<Block>,
}

struct Scan {
    header: ScanHeader,
    planes: Vec<Plane>,
    slice_rows: usize,
    loaded_rows: usize,
    emitted: usize,
    row: usize,
    previous_dc: [i16; 4],
    bits: Bits,
}

impl Scan {
    fn new(header: ScanHeader, slice: u8) -> io::Result<Self> {
        let slice_rows = if slice == 0 {
            header.rows
        } else {
            let nominal = (1u64 << (slice + 6)) / header.columns as u64;
            let slices = (header.rows as u64).div_ceil(nominal.max(1));
            (header.rows as u64).div_ceil(slices) as usize
        };
        let mut memory = 0;
        let mut planes = Vec::new();
        for component in &header.components {
            let count = (slice_rows * component.down + 1) * header.columns * component.across;
            let bytes = count
                .checked_mul(std::mem::size_of::<Block>())
                .ok_or_else(limit)?;
            memory = usize::checked_add(memory, bytes)
                .filter(|&used| used <= MAX_PLANES)
                .ok_or_else(limit)?;
            let mut blocks = Vec::new();
            blocks.try_reserve_exact(count).map_err(|_| limit())?;
            blocks.resize(count, [0; 64]);
            planes.push(Plane {
                model: Model::new(),
                blocks,
            });
        }
        Ok(Self {
            header,
            planes,
            slice_rows,
            loaded_rows: 0,
            emitted: 0,
            row: 0,
            previous_dc: [0; 4],
            bits: Bits::default(),
        })
    }

    fn next<R: Read>(
        &mut self,
        input: &mut R,
        control: &Cancellation,
        charge: &mut impl FnMut(u64) -> io::Result<()>,
        out: &mut Vec<u8>,
    ) -> io::Result<bool> {
        let ScanHeader {
            columns,
            rows,
            restart,
            components,
        } = &self.header;
        let columns = *columns;
        if self.emitted == self.loaded_rows * columns {
            self.row += self.loaded_rows;
            if self.row == *rows {
                self.bits.flush(true, out);
                return Ok(true);
            }
            let before = self.loaded_rows;
            self.loaded_rows = self.slice_rows.min(rows - self.row);
            self.emitted = 0;
            for (component, plane) in components.iter().zip(&mut self.planes) {
                let width = columns * component.across;
                let height = self.loaded_rows * component.down;
                if before != 0 {
                    let last = width * before * component.down;
                    plane.blocks.copy_within(last..last + width, 0);
                }
                let mut decoder = Decoder::new(input)?;
                for y in 0..height {
                    control.check().map_err(io::Error::other)?;
                    charge(width as u64 * 640)?;
                    for x in 0..width {
                        let i = (y + 1) * width + x;
                        let north = (self.row + y != 0).then(|| &plane.blocks[i - width]);
                        let west = (x != 0).then(|| &plane.blocks[i - 1]);
                        plane.blocks[i] =
                            plane
                                .model
                                .block(&mut decoder, north, west, &component.quant)?;
                    }
                }
                decoder.finish()?;
            }
        }
        let global_index = self.row * columns + self.emitted;
        if *restart != 0 && global_index != 0 && global_index.is_multiple_of(*restart) {
            self.bits.flush(true, out);
            out.extend_from_slice(&[0xff, 0xd0 + ((global_index / restart - 1) % 8) as u8]);
            self.previous_dc.fill(0);
        }
        let x = self.emitted % columns;
        let y = self.emitted / columns;
        for ((component, plane), dc) in components
            .iter()
            .zip(&self.planes)
            .zip(&mut self.previous_dc)
        {
            let width = columns * component.across;
            for dy in 0..component.down {
                let start = width * (y * component.down + dy + 1) + x * component.across;
                for block in &plane.blocks[start..start + component.across] {
                    self.bits.block(block, dc, component, out)?;
                }
            }
        }
        self.emitted += 1;
        Ok(false)
    }
}

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid ZIPX JPEG payload")
}
fn unsupported() -> io::Error {
    io::Error::new(io::ErrorKind::Unsupported, "unsupported ZIPX JPEG profile")
}
fn limit() -> io::Error {
    io::Error::other(ScanError::Limit)
}
