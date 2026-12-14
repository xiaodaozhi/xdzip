use xdzip_codec_api::{Cancellation, payload::DecodeError};
use zeroize::Zeroizing;

const CYCLES: u64 = 2048;
const ROUNDS: u64 = 32;
const SEED_KEY: [u32; 8] = [3, 10, 6, 12, 5, 9, 0, 7];

// GOST R 34.11-94 test parameter set (RFC 4357), ordered low nibble first.
const S_BOX: [[u8; 16]; 8] = [
    [4, 10, 9, 2, 13, 8, 0, 14, 6, 11, 1, 12, 7, 15, 5, 3],
    [14, 11, 4, 12, 6, 13, 15, 10, 2, 3, 8, 1, 0, 7, 5, 9],
    [5, 8, 1, 13, 10, 3, 4, 2, 14, 15, 12, 7, 6, 0, 9, 11],
    [7, 13, 10, 1, 0, 8, 9, 15, 14, 4, 6, 12, 11, 2, 5, 3],
    [6, 12, 7, 1, 5, 15, 13, 8, 4, 10, 9, 14, 0, 3, 11, 2],
    [4, 11, 10, 0, 7, 2, 1, 13, 3, 6, 8, 5, 9, 12, 15, 14],
    [13, 11, 4, 1, 3, 15, 5, 9, 0, 10, 14, 7, 6, 8, 2, 12],
    [1, 15, 13, 0, 5, 7, 10, 4, 9, 2, 3, 14, 6, 11, 8, 12],
];

const SUBSTITUTION: [[u32; 256]; 4] = {
    let mut tables = [[0; 256]; 4];
    let mut lane = 0;
    while lane < 4 {
        let mut byte = 0;
        while byte < 256 {
            let low = S_BOX[2 * lane][byte & 15] as u32;
            let high = S_BOX[2 * lane + 1][byte >> 4] as u32;
            tables[lane][byte] = ((low | (high << 4)) << (8 * lane)).rotate_left(11);
            byte += 1;
        }
        lane += 1;
    }
    tables
};

fn key_words(key: &[u8; 32]) -> Zeroizing<[u32; 8]> {
    Zeroizing::new(std::array::from_fn(|word| {
        let offset = 4 * word;
        u32::from_le_bytes(key[offset..offset + 4].try_into().unwrap())
    }))
}

fn encrypt_block(block: u64, key: &[u32; 8]) -> u64 {
    let (mut active, mut other) = (block as u32, (block >> 32) as u32);
    for &word in key.iter().cycle().take(24).chain(key.iter().rev()) {
        let [a, b, c, d] = active.wrapping_add(word).to_le_bytes();
        let mixed = SUBSTITUTION[0][usize::from(a)]
            | SUBSTITUTION[1][usize::from(b)]
            | SUBSTITUTION[2][usize::from(c)]
            | SUBSTITUTION[3][usize::from(d)];
        (active, other) = (other ^ mixed, active);
    }
    u64::from(other) | (u64::from(active) << 32)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Profile {
    ShortKey,
    FullKey,
    ExtendedPassword,
}

impl Profile {
    fn chunks(self, password: &[u8]) -> usize {
        1 + usize::from(self == Self::ExtendedPassword && password.len() > 32)
    }

    pub(crate) fn work(self, password: &[u8], packed: u64) -> Option<u64> {
        let key_blocks = 2 + 4 * CYCLES * self.chunks(password) as u64;
        packed
            .div_ceil(8)
            .checked_add(key_blocks)?
            .checked_mul(ROUNDS)
    }
}

pub(crate) struct Reader {
    key: Zeroizing<[u32; 8]>,
    feedback: Zeroizing<[u8; 8]>,
    cursor: usize,
}

impl Reader {
    pub(crate) fn new(
        profile: Profile,
        password: &[u8],
        timestamp: u32,
        modifier: u8,
        opened: &Cancellation,
        task: &Cancellation,
    ) -> Result<Self, DecodeError> {
        let seed = u64::from(timestamp) | (u64::from((modifier as i8 as i32) as u32) << 32);
        let mut material = Zeroizing::new([0u8; 64]);
        if profile == Profile::ShortKey {
            for (i, &byte) in password.iter().cycle().take(64).enumerate() {
                material[i % 5] = material[i % 5].wrapping_add(byte << (i % 7));
            }
        } else {
            let len = password.len().min(material.len());
            material[..len].copy_from_slice(&password[..len]);
        }

        // ARJ mixes the first half repeatedly, chaining ciphertext across both
        // iterations and the optional second 32-byte password key.
        let mut key_bytes = Zeroizing::new([0u8; 32]);
        key_bytes.copy_from_slice(&material[..32]);
        let mut feedback = Zeroizing::new(encrypt_block(seed, &SEED_KEY));
        for chunk in material
            .as_chunks::<32>()
            .0
            .iter()
            .take(profile.chunks(password))
        {
            let mixing_key = key_words(chunk);
            for _ in 0..CYCLES {
                opened
                    .check()
                    .and_then(|()| task.check())
                    .map_err(|_| DecodeError::Cancelled)?;
                for block in key_bytes.as_chunks_mut::<8>().0 {
                    let plain = u64::from_le_bytes(*block);
                    *feedback = plain ^ encrypt_block(*feedback, &mixing_key);
                    block.copy_from_slice(&feedback.to_le_bytes());
                }
            }
        }
        let key = key_words(&key_bytes);
        Ok(Self {
            feedback: Zeroizing::new(encrypt_block(seed, &key).to_le_bytes()),
            key,
            cursor: 0,
        })
    }

    pub(crate) fn decode(&mut self, bytes: &mut [u8]) {
        for byte in bytes {
            if self.cursor == 0 {
                *self.feedback =
                    encrypt_block(u64::from_le_bytes(*self.feedback), &self.key).to_le_bytes();
            }
            let slot = &mut self.feedback[self.cursor];
            let cipher = *byte;
            *byte ^= *slot;
            *slot = cipher;
            self.cursor = (self.cursor + 1) % 8;
        }
    }
}
