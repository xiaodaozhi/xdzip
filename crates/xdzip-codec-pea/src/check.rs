//! Plain PEA integrity tags use little-endian checksums or standard digest bytes.

use adler2::Adler32;
use sha1::{Digest, digest::DynDigest};
use xdzip_codec_api::{Cancellation, ScanError};
use xdzip_compression::Crc32;

#[derive(Clone, Copy)]
pub(crate) enum Profile {
    Adler32,
    Crc32,
    Crc64,
    Md5,
    Ripemd160,
    Sha1,
    Sha256,
    Sha512,
    Whirlpool,
    Sha3_256,
    Sha3_512,
    Blake2s,
    Blake2b,
}

impl Profile {
    pub(crate) fn from_byte(value: u8) -> Result<Option<Self>, ScanError> {
        Ok(Some(match value {
            0 => return Ok(None),
            0x01 => Self::Adler32,
            0x02 => Self::Crc32,
            0x03 => Self::Crc64,
            0x10 => Self::Md5,
            0x11 => Self::Ripemd160,
            0x12 => Self::Sha1,
            0x13 => Self::Sha256,
            0x14 => Self::Sha512,
            0x15 => Self::Whirlpool,
            0x16 => Self::Sha3_256,
            0x17 => Self::Sha3_512,
            0x18 => Self::Blake2s,
            0x19 => Self::Blake2b,
            _ => return Err(ScanError::Unsupported),
        }))
    }

    pub(crate) fn len(self) -> usize {
        match self {
            Self::Adler32 | Self::Crc32 => 4,
            Self::Crc64 => 8,
            Self::Md5 => 16,
            Self::Ripemd160 | Self::Sha1 => 20,
            Self::Sha256 | Self::Sha3_256 | Self::Blake2s => 32,
            Self::Sha512 | Self::Whirlpool | Self::Sha3_512 | Self::Blake2b => 64,
        }
    }

    pub(crate) fn start(self) -> State {
        match self {
            Self::Adler32 => State::Adler32(Adler32::new()),
            Self::Crc32 => State::Crc32(Crc32::new()),
            Self::Crc64 => State::Crc64(u64::MAX),
            Self::Md5 => State::Hash(Box::new(md5::Md5::new())),
            Self::Ripemd160 => State::Hash(Box::new(ripemd::Ripemd160::new())),
            Self::Sha1 => State::Hash(Box::new(sha1::Sha1::new())),
            Self::Sha256 => State::Hash(Box::new(sha2::Sha256::new())),
            Self::Sha512 => State::Hash(Box::new(sha2::Sha512::new())),
            Self::Whirlpool => State::Hash(Box::new(whirlpool::Whirlpool::new())),
            Self::Sha3_256 => State::Hash(Box::new(sha3::Sha3_256::new())),
            Self::Sha3_512 => State::Hash(Box::new(sha3::Sha3_512::new())),
            Self::Blake2s => State::Hash(Box::new(blake2::Blake2s256::new())),
            Self::Blake2b => State::Hash(Box::new(blake2::Blake2b512::new())),
        }
    }

    pub(crate) fn verify_footer<'a>(
        self,
        bytes: &'a [u8],
        control: &Cancellation,
    ) -> Result<&'a [u8], ScanError> {
        let end = bytes
            .len()
            .checked_sub(self.len())
            .ok_or(ScanError::Invalid)?;
        let (body, tag) = bytes.split_at(end);
        let mut check = self.start();
        for chunk in body.chunks(64 * 1024) {
            control.check()?;
            check.update(chunk);
        }
        if !check.matches(tag) {
            return Err(ScanError::Invalid);
        }
        Ok(body)
    }
}

pub(crate) enum State {
    Adler32(Adler32),
    Crc32(Crc32),
    Crc64(u64),
    Hash(Box<dyn DynDigest>),
}

impl State {
    pub(crate) fn update(&mut self, bytes: &[u8]) {
        match self {
            Self::Adler32(check) => check.write_slice(bytes),
            Self::Crc32(check) => check.update(bytes),
            Self::Crc64(check) => {
                for &byte in bytes {
                    let index = (*check >> 56) as u8 ^ byte;
                    *check = (*check << 8) ^ CRC64_TABLE[usize::from(index)];
                }
            }
            Self::Hash(check) => check.update(bytes),
        }
    }

    pub(crate) fn matches(self, expected: &[u8]) -> bool {
        match self {
            Self::Adler32(check) => check.checksum().to_le_bytes() == expected,
            Self::Crc32(check) => check.checksum().to_le_bytes() == expected,
            Self::Crc64(check) => (!check).to_le_bytes() == expected,
            Self::Hash(check) => check.finalize().as_ref() == expected,
        }
    }
}

// CRC-64/WE uses the MSB-first ECMA polynomial and all-ones initialization and XOR.
const CRC64_TABLE: [u64; 256] = crc64_table();

const fn crc64_table() -> [u64; 256] {
    let mut table = [0; 256];
    let mut index = 0;
    while index < table.len() {
        let mut value = (index as u64) << 56;
        let mut bit = 0;
        while bit < 8 {
            value = (value << 1)
                ^ if value >> 63 == 0 {
                    0
                } else {
                    0x42f0_e1eb_a9ea_3693
                };
            bit += 1;
        }
        table[index] = value;
        index += 1;
    }
    table
}
