//! Independently implemented compression primitives. No production dependencies.
//! Wire definitions: RFC 1951 sections 3.1–3.2 and RFC 1952 section 2.3.
//! Constants below describe wire code ranges, not a reference implementation.
mod adaptive_huffman;
mod arc;
mod arj;
mod azo;
mod bitstream;
mod brotli;
mod byte_filter;
mod bzip2;
mod bzip2_encode;
mod compress;
mod crc16;
mod deflate;
mod entropy;
mod gzip;
mod larc;
mod lh_dynamic;
mod lz4;
mod lz4_encode;
mod lzh;
mod lzh_encode;
mod lzma;
mod lzma2;
mod lzma_encode;
#[cfg(test)]
mod lzma_tests;
mod lzx;
mod match_finder;
mod mszip;
mod pm1;
mod pm2;
mod pmarc;
mod ppmd;
mod ppmd7;
mod ppmd_i;
mod quantum;
mod raw;
mod stream_io;
mod xxhash;
mod xxhash64;
mod zip_legacy;
pub mod zstd;
pub use arc::{ArcReader, arc_memory_required};
pub use arj::{ArjReader, arj_memory_required};
pub use azo::AzoReader;
pub use brotli::{BrotliReader, BrotliWriter, brotli_memory_required};
pub use byte_filter::{ByteFilter, ByteFilterKind};
pub use bzip2::{Bzip2Reader, bzip2_memory_required};
pub use bzip2_encode::Bzip2Writer;
pub use compress::{CompressReader, compress_memory_required};
pub use crc16::{Crc16, crc16};
pub use gzip::{EMPTY_TAR_GZIP_HEADER, GzipReader, GzipWriter};
pub use larc::{LarcMethod, LarcReader, larc_memory_required};
pub use lh_dynamic::{Lh2Variant, LhDynamicReader, lh_dynamic_memory_required};
pub use lz4::Lz4BlockReader;
pub use lz4_encode::encode_lz4_block;
pub use lzh::{LzhReader, lzh_memory_required};
pub use lzh_encode::{LzhWriter, lzh_writer_memory_required};
pub use lzma::{LzmaReader, lzma_memory_required};
pub use lzma_encode::{Lzma1Writer, Lzma2Writer, lzma2_writer_memory_required};
pub use lzma2::{Lzma2Reader, lzma2_memory_required};
pub use lzx::{LzxDecoder, wim_lzx, wim_xpress};
pub use mszip::MszipDecoder;
pub use pm1::{Pm1Reader, pm1_memory_required};
pub use pm2::{Pm2Reader, pm2_memory_required};
pub use ppmd::{PpmdCapacity, PpmdModel, PpmdRange, PpmdWork, ppmd_memory_required};
pub use ppmd_i::PpmdIReader;
pub use ppmd7::{Ppmd7Reader, ppmd7_memory_required};
pub use quantum::QuantumDecoder;
pub use raw::{DeflateReader, DeflateWriter};
pub use xxhash::{Xxh32, xxhash32};
pub use xxhash64::{Xxh64, xxhash64};
pub use zip_legacy::LegacyZipReader;

/// Incremental IEEE CRC-32 used by ZIP and GZIP containers.
#[derive(Clone, Copy, Debug)]
pub struct Crc32(u32);
impl Crc32 {
    /// Initialize the reflected CRC with all bits set.
    pub fn new() -> Self {
        Self(!0)
    }
    /// Include the next chunk in physical order.
    pub fn update(&mut self, bytes: &[u8]) {
        self.0 = crc(self.0, bytes);
    }
    /// Return the finalized value without changing the incremental state.
    pub fn checksum(&self) -> u32 {
        !self.0
    }
}
impl Default for Crc32 {
    fn default() -> Self {
        Self::new()
    }
}
/// Compute IEEE CRC-32 without a third-party format or checksum implementation.
pub fn crc32(bytes: &[u8]) -> u32 {
    !crc(!0, bytes)
}

const LENGTHS: [usize; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
const LENGTH_BITS: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DISTANCES: [usize; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DISTANCE_BITS: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];

fn invalid() -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidData, "invalid_compressed_stream")
}

// Reflected IEEE CRC-32 polynomial; table is derived mathematically at compile time.
const fn crc_table() -> [u32; 256] {
    let mut table = [0; 256];
    let mut i = 0;
    while i < 256 {
        let mut value = i as u32;
        let mut bit = 0;
        while bit < 8 {
            value = (value >> 1) ^ if value & 1 != 0 { 0xedb88320 } else { 0 };
            bit += 1;
        }
        table[i] = value;
        i += 1;
    }
    table
}
const CRC_TABLE: [u32; 256] = crc_table();
fn crc(mut state: u32, bytes: &[u8]) -> u32 {
    for byte in bytes {
        state = (state >> 8) ^ CRC_TABLE[((state ^ u32::from(*byte)) & 255) as usize];
    }
    state
}
