//! ZIP method 98 uses PPMd I and Subbotin's carryless range coder.
//! APPNOTE 5.10 defines the member properties. All input is confined to the
//! caller's packed span. Symbol state uses the shared bounds-checked arena.

use crate::{
    invalid,
    ppmd::{PpmdWork, ppmd_memory_required},
    stream_io::{Input, READ_QUANTUM, resource},
};
use std::io::{self, Read};

#[path = "ppmd_i_model.rs"]
mod model;

const TOP: u32 = 1 << 24;
const BOTTOM: u32 = 1 << 15;
const BINARY_SCALE: u32 = 1 << 14;

struct Range {
    start: u32,
    width: u32,
    code: u32,
}

impl Range {
    fn new<R: Read>(input: &mut Input<R>) -> io::Result<Self> {
        let mut prefix = [0; 4];
        for byte in &mut prefix {
            *byte = input.byte(input.packed)?;
        }
        let code = u32::from_be_bytes(prefix);
        if code == u32::MAX {
            return Err(invalid());
        }
        Ok(Self {
            start: 0,
            width: u32::MAX,
            code,
        })
    }

    fn count(&self, total: u32) -> io::Result<(u32, u32, u32)> {
        let total = total.min(self.width);
        if total == 0 {
            return Err(invalid());
        }
        let unit = self.width / total;
        let point = self.code / unit;
        if point >= total {
            return Err(invalid());
        }
        Ok((point, unit, total))
    }

    fn narrow(&mut self, offset: u32, width: u32) -> io::Result<()> {
        self.code = self.code.checked_sub(offset).ok_or_else(invalid)?;
        if self.code >= width {
            return Err(invalid());
        }
        self.start = self.start.wrapping_add(offset);
        self.width = width;
        Ok(())
    }

    fn select(&mut self, unit: u32, start: u32, count: u32) -> io::Result<()> {
        self.narrow(
            start.checked_mul(unit).ok_or_else(invalid)?,
            count.checked_mul(unit).ok_or_else(invalid)?,
        )
    }

    fn binary(&mut self, probability: u16) -> io::Result<bool> {
        let whole = self.width & !(BINARY_SCALE - 1);
        let lower = (whole / BINARY_SCALE) * u32::from(probability);
        let hit = self.code < lower;
        if hit {
            self.narrow(0, lower)?;
        } else {
            self.narrow(lower, whole.checked_sub(lower).ok_or_else(invalid)?)?;
        }
        Ok(hit)
    }

    fn normalize<R: Read>(&mut self, input: &mut Input<R>) -> io::Result<()> {
        loop {
            if self.start ^ self.start.wrapping_add(self.width) >= TOP {
                if self.width >= BOTTOM {
                    return Ok(());
                }
                self.width = self.start.wrapping_neg() & (BOTTOM - 1);
            }
            if self.width == 0 {
                return Err(invalid());
            }
            self.code = (self.code << 8) | u32::from(input.byte(input.packed)?);
            self.start <<= 8;
            self.width <<= 8;
        }
    }
}

/// Bounded PPMd I revision 1 ZIP member decoder. Successful EOF requires the
/// explicit end symbol, exact decoded size, zero range residue and full input
/// consumption. A failed reader remains failed.
pub struct PpmdIReader<R, W> {
    input: Input<R>,
    range: Range,
    model: model::Model,
    work: W,
    remaining: u64,
    done: bool,
    failed: bool,
}

impl<R: Read, W: PpmdWork> PpmdIReader<R, W> {
    /// Admit the configured memory before initializing the context arena.
    pub fn new(
        source: R,
        packed: u64,
        size: u64,
        memory_limit: u64,
        mut work: W,
    ) -> io::Result<Self> {
        let mut input = Input::new(source, packed);
        let properties = u16::from_le_bytes([input.byte(packed)?, input.byte(packed)?]);
        let order = (properties & 15) as u8 + 1;
        let memory = (u32::from((properties >> 4) & 255) + 1) << 20;
        let restore = properties >> 12;
        if order < 2 || restore > 2 {
            return Err(invalid());
        }
        if restore == 2 {
            return Err(io::ErrorKind::Unsupported.into());
        }
        if ppmd_memory_required(memory)? > memory_limit {
            return Err(resource());
        }
        let range = Range::new(&mut input)?;
        let model = model::Model::new(order, memory, restore == 1, &mut work)?;
        Ok(Self {
            input,
            range,
            model,
            work,
            remaining: size,
            done: false,
            failed: false,
        })
    }

    fn deliver(&mut self, output: &mut [u8]) -> io::Result<usize> {
        let mut written = 0;
        let quantum = output.len().min(READ_QUANTUM);
        while written < quantum {
            self.work.checkpoint()?;
            let next = self
                .model
                .symbol(&mut self.range, &mut self.input, &mut self.work)?;
            match (next, self.remaining) {
                (Some(symbol), 1..) => {
                    output[written] = symbol;
                    written += 1;
                    self.remaining -= 1;
                }
                (None, 0) if self.range.code == 0 && self.input.consumed == self.input.packed => {
                    self.done = true;
                    break;
                }
                _ => return Err(invalid()),
            }
        }
        Ok(written)
    }
}
impl<R: Read, W: PpmdWork> Read for PpmdIReader<R, W> {
    fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
        if self.failed {
            return Err(invalid());
        }
        if self.done || output.is_empty() {
            return Ok(0);
        }
        self.deliver(output).inspect_err(|_| self.failed = true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(zip: &[u8]) -> (&[u8], u64) {
        let start = 30
            + usize::from(u16::from_le_bytes([zip[26], zip[27]]))
            + usize::from(u16::from_le_bytes([zip[28], zip[29]]));
        let packed = u32::from_le_bytes(zip[18..22].try_into().unwrap()) as usize;
        let size = u64::from(u32::from_le_bytes(zip[22..26].try_into().unwrap()));
        (&zip[start..start + packed], size)
    }

    #[test]
    fn reference_ppmd_applies_memory_restoration_and_retains_every_byte() {
        let mut state = 0x39aff027u32;
        let expected: Vec<u8> = (0..175_000)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                65 + (state & 15) as u8
            })
            .collect();
        for (cutoff, zip) in [
            (
                false,
                include_bytes!("../../../tests/fixtures/streams/zipx-ppmd-restart.zipx").as_slice(),
            ),
            (
                true,
                include_bytes!("../../../tests/fixtures/streams/zipx-ppmd-cutoff.zipx").as_slice(),
            ),
        ] {
            let (packed, size) = body(zip);
            let mut reader =
                PpmdIReader::new(packed, packed.len() as u64, size, 256 << 20, ()).unwrap();
            let mut actual = Vec::new();
            reader.read_to_end(&mut actual).unwrap();
            assert_eq!(actual, expected);
            assert!(reader.model.restorations > 0);
            assert_eq!(reader.model.cutoffs > 0, cutoff);
        }
    }

    #[test]
    fn exact_span_size_and_end_marker_are_required() {
        let (packed, size) = body(include_bytes!(
            "../../../tests/fixtures/streams/zipx-ppmd.zipx"
        ));
        let mut trailing = packed.to_vec();
        trailing.push(0);
        for (bytes, size) in [
            (&packed[..packed.len() - 1], size),
            (trailing.as_slice(), size),
            (packed, size - 1),
            (packed, size + 1),
        ] {
            let mut reader =
                PpmdIReader::new(bytes, bytes.len() as u64, size, 8 << 20, ()).unwrap();
            assert_eq!(
                reader.read_to_end(&mut Vec::new()).unwrap_err().kind(),
                io::ErrorKind::InvalidData
            );
            assert!(reader.read(&mut [0; 1]).is_err());
        }
        assert!(matches!(
            PpmdIReader::new(packed, packed.len() as u64, size, 1 << 20, ()),
            Err(error) if error.kind() == io::ErrorKind::OutOfMemory
        ));
    }
}
