//! Authenticated streams in PEA 1.x.

mod cascade;

pub use cascade::Cascade;

use aes::cipher::{Block, BlockCipherEncrypt, KeyInit, consts::U16};
use aes::{Aes128, Aes256};
use cmac::digest::common::InnerInit;
use cmac::{Cmac, Mac};
use constant_time_eq::constant_time_eq;
use hmac::Hmac;
use serpent::Serpent;
use sha1::Sha1;
use twofish::Twofish;
use whirlpool::Whirlpool;
use zeroize::Zeroizing;

/// Size of the archive and stream headers, followed by the single-cipher subheader.
pub const HEADER_SIZE: usize = 36;
/// Size of the full EAX tag or the PEA HMAC-SHA1-128 tag.
pub const TAG_SIZE: usize = 16;
const WORK_CHUNK: usize = 64 * 1024;
const MAX_PASSWORD: usize = 1024;
const BINDING_BYTES: usize = 22;
/// PEA uses only the first 2048 bytes of the selected key file.
pub const MAX_KEYFILE: usize = 2048;
const MAX_BOUND: usize = MAX_PASSWORD + BINDING_BYTES + MAX_KEYFILE;

/// Admitted PEA stream controls.
#[derive(Clone, Copy)]
pub enum StreamControl {
    /// AES-128 CTR with HMAC-SHA1-128.
    AesHmac,
    /// AES-128 EAX.
    Aes128Eax,
    /// Twofish-128 EAX.
    Twofish128Eax,
    /// Serpent-128 EAX.
    Serpent128Eax,
    /// AES-256 EAX.
    Aes256Eax,
    /// Twofish-256 EAX.
    Twofish256Eax,
    /// Serpent-256 EAX.
    Serpent256Eax,
}

/// Authentication failures that callers can map at their archive boundary.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OpenError {
    /// The verifier is inconsistent with the supplied password.
    WrongPassword,
    /// The ciphertext authentication failed.
    Integrity,
    /// The subheader or credential is outside the admitted profile.
    Invalid,
    /// The requested password derivation cost exceeds the local budget.
    Limit,
    /// The caller requested cancellation.
    Cancelled,
}

impl StreamControl {
    /// Map the stream control byte to an implemented encryption profile.
    pub fn from_byte(value: u8) -> Option<Self> {
        Some(match value {
            0x30 => Self::AesHmac,
            0x31 => Self::Aes128Eax,
            0x32 => Self::Twofish128Eax,
            0x33 => Self::Serpent128Eax,
            0x41 => Self::Aes256Eax,
            0x42 => Self::Twofish256Eax,
            0x43 => Self::Serpent256Eax,
            _ => return None,
        })
    }

    /// Stable format designation for archive details.
    pub fn name(self) -> &'static str {
        match self {
            Self::AesHmac => "AES-128 HMAC-SHA1",
            Self::Aes128Eax => "AES-128 EAX",
            Self::Twofish128Eax => "Twofish-128 EAX",
            Self::Serpent128Eax => "Serpent-128 EAX",
            Self::Aes256Eax => "AES-256 EAX",
            Self::Twofish256Eax => "Twofish-256 EAX",
            Self::Serpent256Eax => "Serpent-256 EAX",
        }
    }

    /// Authenticate the complete stream before decrypting it in place.
    pub fn open(
        self,
        password: &str,
        keyfile: &[u8],
        header: &[u8; HEADER_SIZE],
        sealed: &mut [u8],
        cancelled: impl Fn() -> bool,
    ) -> Result<(), OpenError> {
        check_cancel(&cancelled)?;
        let (data, tag) = sealed
            .split_last_chunk_mut::<TAG_SIZE>()
            .ok_or(OpenError::Invalid)?;
        if header[20..22] != [0, 0] {
            return Err(OpenError::Invalid);
        }
        // PEA appends the plaintext headers and the subheader's two reserved
        // bytes to the password, then appends the key-file prefix before derivation.
        let bound = bind_password(password, &header[..BINDING_BYTES], keyfile)?;
        let input = &bound[..password.len() + BINDING_BYTES + keyfile.len()];
        let salt = &header[22..34];
        let mut material = Zeroizing::new([0u8; 66]);
        let key_len = match self {
            Self::Aes256Eax | Self::Twofish256Eax | Self::Serpent256Eax => {
                pbkdf2::pbkdf2_hmac::<Whirlpool>(input, salt, 1000, &mut material[..]);
                32
            }
            _ => {
                pbkdf2::pbkdf2_hmac::<Sha1>(input, salt, 1000, &mut material[..34]);
                16
            }
        };
        let (key, rest) = material.split_at(key_len);
        let (nonce, verifier) = rest.split_at(key_len);
        if !constant_time_eq(&verifier[..2], &header[34..]) {
            return Err(OpenError::WrongPassword);
        }
        match self {
            Self::AesHmac => {
                let mut mac = <Hmac<Sha1> as KeyInit>::new_from_slice(nonce)
                    .map_err(|_| OpenError::Invalid)?;
                for chunk in data.chunks(WORK_CHUNK) {
                    check_cancel(&cancelled)?;
                    mac.update(chunk);
                }
                if !constant_time_eq(&mac.finalize().into_bytes()[..TAG_SIZE], tag) {
                    return Err(OpenError::Integrity);
                }
                apply_ctr(&cipher::<Aes128>(key)?, 0, data, &cancelled)
            }
            Self::Aes128Eax => open_eax::<Aes128>(key, nonce, data, tag, &cancelled),
            Self::Aes256Eax => open_eax::<Aes256>(key, nonce, data, tag, &cancelled),
            Self::Twofish128Eax | Self::Twofish256Eax => {
                open_eax::<Twofish>(key, nonce, data, tag, &cancelled)
            }
            Self::Serpent128Eax | Self::Serpent256Eax => {
                open_eax::<Serpent>(key, nonce, data, tag, &cancelled)
            }
        }
    }
}

fn bind_password(
    password: &str,
    header: &[u8],
    keyfile: &[u8],
) -> Result<Zeroizing<[u8; MAX_BOUND]>, OpenError> {
    if password.is_empty() || password.len() > MAX_PASSWORD || keyfile.len() > MAX_KEYFILE {
        return Err(OpenError::Invalid);
    }
    let mut bound = Zeroizing::new([0; MAX_BOUND]);
    let len = password.len();
    bound[..len].copy_from_slice(password.as_bytes());
    let end = len + BINDING_BYTES;
    bound[len..end].copy_from_slice(header);
    bound[end..end + keyfile.len()].copy_from_slice(keyfile);
    Ok(bound)
}

fn check_cancel(cancelled: &impl Fn() -> bool) -> Result<(), OpenError> {
    if cancelled() {
        Err(OpenError::Cancelled)
    } else {
        Ok(())
    }
}

fn cipher<C: KeyInit>(key: &[u8]) -> Result<C, OpenError> {
    C::new_from_slice(key).map_err(|_| OpenError::Invalid)
}

fn open_eax<C>(
    key: &[u8],
    nonce: &[u8],
    data: &mut [u8],
    tag: &[u8; TAG_SIZE],
    cancelled: &impl Fn() -> bool,
) -> Result<(), OpenError>
where
    C: KeyInit + BlockCipherEncrypt<BlockSize = U16> + Clone,
{
    let cipher = cipher::<C>(key)?;
    let (counter, actual) = eax_tag(&cipher, nonce, data, cancelled)?;
    if !constant_time_eq(&actual, tag) {
        return Err(OpenError::Integrity);
    }
    apply_ctr(&cipher, counter, data, cancelled)
}

fn eax_tag<C>(
    cipher: &C,
    nonce: &[u8],
    data: &[u8],
    cancelled: &impl Fn() -> bool,
) -> Result<(u128, [u8; TAG_SIZE]), OpenError>
where
    C: BlockCipherEncrypt<BlockSize = U16> + Clone,
{
    let nonce = eax_mac(cipher, 0, nonce, cancelled)?;
    let header = eax_mac(cipher, 1, &[], cancelled)?;
    let mut actual = eax_mac(cipher, 2, data, cancelled)?;
    for index in 0..TAG_SIZE {
        actual[index] ^= nonce[index] ^ header[index];
    }
    Ok((u128::from_be_bytes(nonce), actual))
}

fn eax_mac<C>(
    cipher: &C,
    domain: u8,
    data: &[u8],
    cancelled: &impl Fn() -> bool,
) -> Result<[u8; TAG_SIZE], OpenError>
where
    C: BlockCipherEncrypt<BlockSize = U16> + Clone,
{
    let mut prefix = [0; TAG_SIZE];
    prefix[TAG_SIZE - 1] = domain;
    let mut mac = Cmac::<C>::inner_init(cipher.clone());
    mac.update(&prefix);
    for chunk in data.chunks(WORK_CHUNK) {
        check_cancel(cancelled)?;
        mac.update(chunk);
    }
    Ok(mac.finalize().into_bytes().into())
}

fn apply_ctr<C: BlockCipherEncrypt<BlockSize = U16>>(
    cipher: &C,
    mut counter: u128,
    data: &mut [u8],
    cancelled: &impl Fn() -> bool,
) -> Result<(), OpenError> {
    for chunk in data.chunks_mut(WORK_CHUNK) {
        check_cancel(cancelled)?;
        for piece in chunk.chunks_mut(TAG_SIZE) {
            let mut mask = Zeroizing::new(Block::<C>::from(counter.to_be_bytes()));
            cipher.encrypt_block(&mut mask);
            for (byte, key) in piece.iter_mut().zip(mask.iter()) {
                *byte ^= *key;
            }
            counter = counter.wrapping_add(1);
        }
    }
    Ok(())
}
