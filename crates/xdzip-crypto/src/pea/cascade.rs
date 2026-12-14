//! PEA 1.x three-cipher EAX cascade and key derivation profiles.

use super::{
    BINDING_BYTES, OpenError, TAG_SIZE, apply_ctr, bind_password, check_cancel, cipher, eax_tag,
};
use aes::Aes256;
use aes::cipher::{BlockCipherEncrypt, KeyInit, consts::U16};
use constant_time_eq::constant_time_eq;
use serpent::Serpent;
use sha2_kdf::Sha512;
use sha3::{Digest, Sha3_384, Sha3_512};
use std::ops::Range;
use std::sync::{Mutex, TryLockError};
use std::time::Duration;
use twofish::Twofish;
use whirlpool::Whirlpool;
use zeroize::Zeroizing;

const HEADER_SIZE: usize = 20 + 3 * 16;
const CASCADE_TAG_SIZE: usize = 3 * TAG_SIZE;
const KEY_SIZE: usize = 32;
type KeyMaterial = [u8; 2 * KEY_SIZE + 2];

// Derivations within a cascade run sequentially. One in-flight cascade per
// process also bounds combined KDF memory when several archives are opening.
static KDF: Mutex<()> = Mutex::new(());

/// An admitted wire order and derivation family for the three-cipher EAX cascade.
#[derive(Clone, Copy)]
pub struct Cascade {
    order: [Cipher; 3],
    derivation: Derivation,
}

#[derive(Clone, Copy)]
enum Cipher {
    Aes,
    Twofish,
    Serpent,
}

impl Cipher {
    fn letter(self) -> u8 {
        match self {
            Self::Aes => b'A',
            Self::Twofish => b'T',
            Self::Serpent => b'S',
        }
    }
}

#[derive(Clone, Copy)]
enum Derivation {
    Pbkdf2,
    Scrypt,
    Hybrid,
}

impl Cascade {
    /// Decode the cascade control byte.
    pub fn from_byte(value: u8) -> Option<Self> {
        use Cipher::{Aes, Serpent, Twofish};

        let index = value.checked_sub(0x44)?;
        let derivation = match index / 3 {
            0 => Derivation::Pbkdf2,
            1 => Derivation::Scrypt,
            2 => Derivation::Hybrid,
            _ => return None,
        };
        let order = [
            [Aes, Twofish, Serpent],
            [Twofish, Serpent, Aes],
            [Serpent, Aes, Twofish],
        ][usize::from(index % 3)];
        Some(Self { order, derivation })
    }

    /// Stable format designation for archive details.
    pub fn name(self) -> &'static str {
        match self.derivation {
            Derivation::Pbkdf2 => "AES/Twofish/Serpent-256 EAX (PBKDF2)",
            Derivation::Scrypt => "AES/Twofish/Serpent-256 EAX (scrypt)",
            Derivation::Hybrid => "AES/Twofish/Serpent-256 EAX (hybrid)",
        }
    }

    /// Derive the three keys and authenticate the cascade in the private input
    /// buffer. The returned range excludes the length-masking prefix and tag.
    /// On any failure the caller must discard the entire private buffer.
    pub fn open(
        self,
        password: &str,
        keyfile: &[u8],
        bytes: &mut [u8],
        cancelled: impl Fn() -> bool,
    ) -> Result<Range<usize>, OpenError> {
        check_cancel(&cancelled)?;
        let (header, sealed) = bytes
            .split_first_chunk_mut::<HEADER_SIZE>()
            .ok_or(OpenError::Invalid)?;
        let (data, expected_tag) = sealed
            .split_last_chunk_mut::<CASCADE_TAG_SIZE>()
            .ok_or(OpenError::Invalid)?;
        let revision = header[2];
        let level = header[9];
        self.derivation.validate_cost(revision, level)?;
        let (subheaders, _) = header[20..].as_chunks::<16>();
        if data.len() < 7
            || subheaders.iter().any(|subheader| subheader[..2] != [0, 0])
            || subheaders[0][14..] != [0, 0]
            || subheaders[1][14..] != [0, 0]
        {
            return Err(OpenError::Invalid);
        }

        let bound = bind_password(password, &header[..BINDING_BYTES], keyfile)?;
        let size = password.len() + BINDING_BYTES + keyfile.len();
        let mut keys = Zeroizing::new([[0; 2 * KEY_SIZE + 2]; 3]);
        let mut verifier = [0; 2];
        {
            let _guard = loop {
                check_cancel(&cancelled)?;
                match KDF.try_lock() {
                    Ok(guard) => break guard,
                    Err(TryLockError::Poisoned(error)) => break error.into_inner(),
                    Err(TryLockError::WouldBlock) => std::thread::sleep(Duration::from_millis(25)),
                }
            };
            for (position, (cipher, subheader)) in
                self.order.into_iter().zip(subheaders).enumerate()
            {
                check_cancel(&cancelled)?;
                let mut input = Zeroizing::new([0; super::MAX_BOUND]);
                let input = &mut input[..size];
                input.copy_from_slice(&bound[..size]);
                // PEA's wire-defined XOR bindings distinguish the two later keys.
                for (index, byte) in input.iter_mut().enumerate() {
                    let mask = match position {
                        1 => (size + index) as u8 ^ cipher.letter(),
                        2 => (size ^ index) as u8 ^ cipher.letter(),
                        _ => 0,
                    };
                    *byte ^= mask;
                }
                let salt = &subheader[2..14];
                let key = &mut keys[position];
                self.derivation.derive(level, cipher, input, salt, key)?;
                verifier[0] ^= key[64];
                verifier[1] ^= key[65];
            }
        }
        check_cancel(&cancelled)?;
        if !constant_time_eq(&verifier, &subheaders[2][14..]) {
            return Err(OpenError::WrongPassword);
        }
        let mut tags = [0; CASCADE_TAG_SIZE];
        // Each tag authenticates the ciphertext of its own layer. Undo the
        // outer layers in private memory before checking the aggregate tag.
        for (position, stage) in self.order.into_iter().enumerate().rev() {
            let key = &keys[position];
            let tag = match stage {
                Cipher::Aes => peel::<Aes256>(key, data, &cancelled)?,
                Cipher::Twofish => peel::<Twofish>(key, data, &cancelled)?,
                Cipher::Serpent => peel::<Serpent>(key, data, &cancelled)?,
            };
            tags[position * TAG_SIZE..][..TAG_SIZE].copy_from_slice(&tag);
        }
        if !constant_time_eq(&Sha3_384::digest(tags), expected_tag) {
            return Err(OpenError::Integrity);
        }
        let padding = usize::from(data[0]);
        if padding > 127 || data.len() < 1 + padding + 6 {
            return Err(OpenError::Invalid);
        }
        Ok(HEADER_SIZE + 1 + padding..HEADER_SIZE + data.len())
    }
}

impl Derivation {
    fn validate_cost(self, revision: u8, level: u8) -> Result<(), OpenError> {
        match self {
            Self::Pbkdf2 if revision < 3 || (revision == 3 && level != 0) => {
                Err(OpenError::Invalid)
            }
            Self::Pbkdf2 if level > 10 => Err(OpenError::Limit),
            Self::Scrypt if revision < 5 => Err(OpenError::Invalid),
            Self::Hybrid if revision < 6 => Err(OpenError::Invalid),
            Self::Scrypt | Self::Hybrid if level > 7 => Err(OpenError::Invalid),
            Self::Scrypt | Self::Hybrid if level > 2 => Err(OpenError::Limit),
            _ => Ok(()),
        }
    }

    fn derive(
        self,
        level: u8,
        cipher: Cipher,
        input: &[u8],
        salt: &[u8],
        key: &mut KeyMaterial,
    ) -> Result<(), OpenError> {
        match (self, cipher) {
            (Self::Pbkdf2, Cipher::Aes) => {
                pbkdf2::pbkdf2_hmac::<Whirlpool>(
                    input,
                    salt,
                    25_000 + 100_000 * u32::from(level),
                    key,
                );
            }
            (Self::Pbkdf2, Cipher::Twofish) => {
                pbkdf2::pbkdf2_hmac::<Sha512>(
                    input,
                    salt,
                    50_000 + 100_000 * u32::from(level),
                    key,
                );
            }
            (Self::Pbkdf2, Cipher::Serpent) => {
                pbkdf2::pbkdf2_hmac::<Sha3_512>(
                    input,
                    salt,
                    75_000 + 100_000 * u32::from(level),
                    key,
                );
            }
            (Self::Hybrid, Cipher::Serpent) => {
                let rounds = 75_000 + [0, 200_000, 500_000][usize::from(level)];
                pbkdf2::pbkdf2_hmac::<Sha3_512>(input, salt, rounds, key);
            }
            (Self::Hybrid, Cipher::Twofish) => derive_scrypt(15 + level, 16, input, salt, key)?,
            _ => derive_scrypt(16 + level, 8, input, salt, key)?,
        }
        Ok(())
    }
}

fn derive_scrypt(
    log_n: u8,
    r: u32,
    input: &[u8],
    salt: &[u8],
    key: &mut KeyMaterial,
) -> Result<(), OpenError> {
    let params = scrypt::Params::new(log_n, r, 1).map_err(|_| OpenError::Limit)?;
    scrypt::scrypt(input, salt, &params, key).map_err(|_| OpenError::Invalid)
}

fn peel<C>(
    material: &KeyMaterial,
    data: &mut [u8],
    cancelled: &impl Fn() -> bool,
) -> Result<[u8; TAG_SIZE], OpenError>
where
    C: KeyInit + BlockCipherEncrypt<BlockSize = U16> + Clone,
{
    let cipher = cipher::<C>(&material[..KEY_SIZE])?;
    let (counter, tag) = eax_tag(&cipher, &material[KEY_SIZE..2 * KEY_SIZE], data, cancelled)?;
    apply_ctr(&cipher, counter, data, cancelled)?;
    Ok(tag)
}
