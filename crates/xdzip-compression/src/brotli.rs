//! Independent RFC 7932 stream reader. Product capability admission is separate.
mod bits {
    pub(super) use crate::bitstream::Bits;
}
mod data;
mod dictionary;
mod meta;
mod prefix;
mod reader;
mod writer;
pub use writer::BrotliWriter;
const COPY_BITS: [u8; 24] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 7, 8, 9, 10, 24,
];
pub use reader::{BrotliReader, brotli_memory_required};
#[cfg(test)]
mod fixture_cases;
#[cfg(test)]
mod tests;
