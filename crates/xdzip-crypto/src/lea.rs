//! LEA block encryption from ISO/IEC 29192-2:2019, §6.2.
//! EGG uses only block encryption to construct its CTR keystream.

use std::io;
use zeroize::Zeroizing;

const DELTA: [u32; 8] = [
    0xc3ef_e9db,
    0x4462_6b02,
    0x79e2_7c8a,
    0x78df_30ec,
    0x715e_a49e,
    0xc785_da0a,
    0xe04e_f22a,
    0xe5c4_0957,
];
const KEY_ROTATIONS: [u32; 6] = [1, 3, 6, 11, 13, 17];

pub(super) struct Lea {
    keys: Zeroizing<[[u32; 6]; 32]>,
    rounds: usize,
}

impl Lea {
    pub(super) fn new(key: &[u8]) -> io::Result<Self> {
        let rounds = match key.len() {
            16 => 24,
            32 => 32,
            _ => return Err(io::ErrorKind::InvalidData.into()),
        };
        let mut words = Zeroizing::new([0u32; 8]);
        for (word, bytes) in words.iter_mut().zip(key.chunks_exact(4)) {
            *word = u32::from_le_bytes(bytes.try_into().expect("four-byte key word"));
        }
        let mut keys = Zeroizing::new([[0u32; 6]; 32]);
        for (round, round_key) in keys[..rounds].iter_mut().enumerate() {
            if rounds == 24 {
                let delta = DELTA[round % 4].rotate_left(round as u32);
                for (index, (word, rotation)) in
                    words[..4].iter_mut().zip(KEY_ROTATIONS).enumerate()
                {
                    *word = word
                        .wrapping_add(delta.rotate_left(index as u32))
                        .rotate_left(rotation);
                }
                *round_key = [words[0], words[1], words[2], words[1], words[3], words[1]];
            } else {
                let delta = DELTA[round % 8].rotate_left(round as u32);
                for (index, (round_word, rotation)) in
                    round_key.iter_mut().zip(KEY_ROTATIONS).enumerate()
                {
                    let word = &mut words[(round * 6 + index) % 8];
                    *word = word
                        .wrapping_add(delta.rotate_left(index as u32))
                        .rotate_left(rotation);
                    *round_word = *word;
                }
            }
        }
        Ok(Self { keys, rounds })
    }

    pub(super) fn encrypt_block(&self, block: &mut [u8; 16]) {
        let mut state = Zeroizing::new([0u32; 4]);
        for (word, bytes) in state.iter_mut().zip(block.chunks_exact(4)) {
            *word = u32::from_le_bytes(bytes.try_into().expect("four-byte state word"));
        }
        for key in &self.keys[..self.rounds] {
            let a = (state[0] ^ key[0])
                .wrapping_add(state[1] ^ key[1])
                .rotate_left(9);
            let b = (state[1] ^ key[2])
                .wrapping_add(state[2] ^ key[3])
                .rotate_right(5);
            let c = (state[2] ^ key[4])
                .wrapping_add(state[3] ^ key[5])
                .rotate_right(3);
            state[3] = state[0];
            state[0] = a;
            state[1] = b;
            state[2] = c;
        }
        for (bytes, word) in block.chunks_exact_mut(4).zip(state.iter()) {
            bytes.copy_from_slice(&word.to_le_bytes());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ks_x_3246_known_answers_for_egg_key_sizes() {
        let mut block = *b"\x10\x11\x12\x13\x14\x15\x16\x17\x18\x19\x1a\x1b\x1c\x1d\x1e\x1f";
        let key = b"\x0f\x1e\x2d\x3c\x4b\x5a\x69\x78\x87\x96\xa5\xb4\xc3\xd2\xe1\xf0";
        Lea::new(key).unwrap().encrypt_block(&mut block);
        assert_eq!(
            &block,
            b"\x9f\xc8\x4e\x35\x28\xc6\xc6\x18\x55\x32\xc7\xa7\x04\x64\x8b\xfd"
        );

        let mut block = *b"0123456789:;<=>?";
        let key = b"\x0f\x1e\x2d\x3c\x4b\x5a\x69\x78\x87\x96\xa5\xb4\xc3\xd2\xe1\xf0\xf0\xe1\xd2\xc3\xb4\xa5\x96\x87\x78\x69\x5a\x4b\x3c\x2d\x1e\x0f";
        Lea::new(key).unwrap().encrypt_block(&mut block);
        assert_eq!(
            &block,
            b"\xd6\x51\xaf\xf6\x47\xb1\x89\xc1\x3a\x89\x00\xca\x27\xf9\xe1\x97"
        );
    }
}
