//! Authenticated CTR with the WinZip AE derivation. EGG LEA uses its own
//! counter convention and shares the verifier and ciphertext authentication.

use crate::lea::Lea;
use aes::cipher::{BlockCipherEncrypt, KeyInit};
use aes::{Aes128, Aes192, Aes256};
use hmac::{Hmac, Mac};
use sha1::Sha1;
use std::io;
use zeroize::{Zeroize, Zeroizing};

/// The AES key strength determines the wire salt size and derived key length.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Strength {
    /// 128-bit AES key and eight-byte salt.
    Bits128,
    /// 192-bit AES key and twelve-byte salt.
    Bits192,
    /// 256-bit AES key and sixteen-byte salt.
    Bits256,
}
impl Strength {
    /// Required length of the salt in bytes.
    pub fn salt_len(self) -> usize {
        match self {
            Self::Bits128 => 8,
            Self::Bits192 => 12,
            Self::Bits256 => 16,
        }
    }
}

enum Cipher {
    Bits128(Aes128),
    Bits192(Aes192),
    Bits256(Aes256),
    Lea(Box<Lea>),
}

/// Stream state for a single file. The caller must verify the final tag.
pub struct AuthenticatedCtr {
    cipher: Cipher,
    mac: Hmac<Sha1>,
    next: u128,
    stream: Zeroizing<[u8; 16]>,
    used: usize,
}
/// WinZip and EGG AES retain the WinZip key derivation and counter convention.
pub type WinZipAes = AuthenticatedCtr;

impl AuthenticatedCtr {
    /// Derive two keys and the password verifier for the given salt.
    pub fn new(strength: Strength, password: &str, salt: &[u8]) -> io::Result<(Self, [u8; 2])> {
        Self::derive(strength, password, salt, false)
    }

    fn derive(
        strength: Strength,
        password: &str,
        salt: &[u8],
        lea: bool,
    ) -> io::Result<(Self, [u8; 2])> {
        if salt.len() != strength.salt_len() {
            return Err(invalid("aes_salt_length"));
        }
        let key_len = salt.len() * 2;
        let mac_end = key_len * 2;
        let mut keys = Zeroizing::new([0; 66]);
        pbkdf2::pbkdf2_hmac::<Sha1>(password.as_bytes(), salt, 1000, &mut keys[..mac_end + 2]);
        let key = &keys[..key_len];
        let cipher = if lea {
            Cipher::Lea(Box::new(Lea::new(key)?))
        } else {
            match strength {
                Strength::Bits128 => Aes128::new_from_slice(key).map(Cipher::Bits128),
                Strength::Bits192 => Aes192::new_from_slice(key).map(Cipher::Bits192),
                Strength::Bits256 => Aes256::new_from_slice(key).map(Cipher::Bits256),
            }
            .map_err(|_| invalid("aes_key_length"))?
        };
        let mac = <Hmac<Sha1> as hmac::KeyInit>::new_from_slice(&keys[key_len..mac_end])
            .map_err(|_| invalid("aes_authentication_key"))?;
        let verifier = [keys[mac_end], keys[mac_end + 1]];
        Ok((
            Self {
                cipher,
                mac,
                next: u128::from(!lea),
                stream: Zeroizing::new([0; 16]),
                used: 16,
            },
            verifier,
        ))
    }

    /// Return the stream state when the encrypted entry's verifier matches.
    pub fn open(
        strength: Strength,
        password: &str,
        salt: &[u8],
        verifier: [u8; 2],
    ) -> io::Result<Option<Self>> {
        let (state, derived) = Self::new(strength, password, salt)?;
        Ok(constant_time_eq::constant_time_eq(&derived, &verifier).then_some(state))
    }

    /// Open an EGG LEA-128/256 stream, starting at a zero big-endian counter.
    pub fn open_egg_lea(
        strength: Strength,
        password: &str,
        salt: &[u8],
        verifier: [u8; 2],
    ) -> io::Result<Option<Self>> {
        let (state, derived) = Self::derive(strength, password, salt, true)?;
        Ok(constant_time_eq::constant_time_eq(&derived, &verifier).then_some(state))
    }

    fn xor(&mut self, bytes: &mut [u8]) -> io::Result<()> {
        for byte in bytes {
            if self.used == 16 {
                let mut block = aes::Block::from(self.next.to_le_bytes());
                match &self.cipher {
                    Cipher::Bits128(cipher) => cipher.encrypt_block(&mut block),
                    Cipher::Bits192(cipher) => cipher.encrypt_block(&mut block),
                    Cipher::Bits256(cipher) => cipher.encrypt_block(&mut block),
                    Cipher::Lea(cipher) => {
                        let mut counter = Zeroizing::new(self.next.to_be_bytes());
                        cipher.encrypt_block(&mut counter);
                        block.copy_from_slice(counter.as_ref());
                    }
                }
                self.stream.copy_from_slice(&block);
                block.as_mut_slice().zeroize();
                self.next = self
                    .next
                    .checked_add(1)
                    .ok_or_else(|| invalid("aes_counter_limit"))?;
                self.used = 0;
            }
            *byte ^= self.stream[self.used];
            self.used += 1;
        }
        Ok(())
    }

    /// Authenticate the next ciphertext chunk and decrypt it in place.
    pub fn decrypt(&mut self, bytes: &mut [u8]) -> io::Result<()> {
        self.mac.update(bytes);
        self.xor(bytes)
    }

    /// Encrypt the next chunk and include its ciphertext in the HMAC.
    pub fn encrypt(&mut self, bytes: &mut [u8]) -> io::Result<()> {
        self.xor(bytes)?;
        self.mac.update(bytes);
        Ok(())
    }

    /// Verify the complete ciphertext against the ten-byte wire tag.
    pub fn verify(self, tag: &[u8; 10]) -> io::Result<()> {
        self.mac
            .verify_truncated_left(tag)
            .map_err(|_| invalid("aes_authentication"))
    }

    /// Finish a written stream and return its ten-byte wire tag.
    pub fn tag(self) -> [u8; 10] {
        let digest = Zeroizing::new(<[u8; 20]>::from(self.mac.finalize().into_bytes()));
        let mut tag = [0; 10];
        tag.copy_from_slice(&digest[..10]);
        tag
    }
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}
