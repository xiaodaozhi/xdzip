//! Fixed-storage cryptographic building blocks with erasable secret state.
//!
//! SHA-256/SHA-512 use the already admitted SHA-2 compression primitive. HMAC follows
//! RFC 2104, and BLAKE2s/sp follow RFC 7693 and the BLAKE2 tree specification.
//! Format-specific key derivation, credentials and authentication policy belong
//! to callers. No filesystem, process or archive authority is exposed here.

mod blake;
mod lea;
pub mod pea;
mod sha256;
mod sha512;
pub mod winzip_aes;
pub mod zip_crypto;

pub use blake::{Blake2s, Blake2sp};
pub use sha256::{HmacSha256, SecretSha256};
pub use sha512::{HmacSha512, SecretSha512};

#[cfg(test)]
mod tests;
