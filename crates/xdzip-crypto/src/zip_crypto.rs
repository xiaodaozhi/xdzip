//! Traditional PKWARE encryption (APPNOTE 6.1). The one-byte verifier is only
//! a password hint. The container must still check the full decoded data.

use std::io::{self, Read};
use zeroize::{Zeroize, Zeroizing};

/// Size of the traditional encryption header, in bytes.
pub const HEADER_LEN: usize = 12;

const CRC: [u32; 256] = {
    let mut table = [0; 256];
    let mut index = 0;
    while index < table.len() {
        let mut state = index as u32;
        let mut bit = 0;
        while bit < 8 {
            state = (state >> 1) ^ (0xedb88320 & 0u32.wrapping_sub(state & 1));
            bit += 1;
        }
        table[index] = state;
        index += 1;
    }
    table
};

fn crc_byte(state: u32, byte: u8) -> u32 {
    (state >> 8) ^ CRC[((state as u8) ^ byte) as usize]
}

/// Decryption state for one traditionally encrypted member.
pub struct ZipCrypto(Zeroizing<[u32; 3]>);

impl ZipCrypto {
    /// Initialize the stream, processing the encrypted verifier header once.
    pub fn new(password: &[u8], mut header: [u8; HEADER_LEN], verifier: u8) -> Option<Self> {
        let mut cipher = Self(Zeroizing::new([0x12345678, 0x23456789, 0x34567890]));
        for &byte in password {
            cipher.update(byte);
        }
        cipher.decrypt(&mut header);
        let matches = header[HEADER_LEN - 1] == verifier;
        header.zeroize();
        matches.then_some(cipher)
    }

    fn update(&mut self, byte: u8) {
        self.0[0] = crc_byte(self.0[0], byte);
        self.0[1] = self.0[1]
            .wrapping_add(u32::from(self.0[0] as u8))
            .wrapping_mul(134775813)
            .wrapping_add(1);
        self.0[2] = crc_byte(self.0[2], (self.0[1] >> 24) as u8);
    }

    /// Decrypt the next chunk in physical ciphertext order.
    pub fn decrypt(&mut self, bytes: &mut [u8]) {
        for byte in bytes {
            let mask = self.0[2] as u16 | 2;
            *byte ^= (mask.wrapping_mul(mask ^ 1) >> 8) as u8;
            self.update(*byte);
        }
    }

    /// Borrow the state so containers with multiple bounded blocks can keep
    /// decrypting the same stream across block boundaries.
    pub fn reader<R: Read>(&mut self, input: R) -> impl Read + use<'_, R> {
        struct Reader<'a, R> {
            cipher: &'a mut ZipCrypto,
            input: R,
        }
        impl<R: Read> Read for Reader<'_, R> {
            fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
                let count = self.input.read(bytes)?;
                self.cipher.decrypt(&mut bytes[..count]);
                Ok(count)
            }
        }
        Reader {
            cipher: self,
            input,
        }
    }
}
