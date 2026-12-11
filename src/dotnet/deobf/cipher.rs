/*
 * XRef — AES decryption and SHA-1 for the library calls an obfuscator's runtime makes
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The evaluator models `Aes`, `RijndaelManaged` (with its default 128-bit block) and `SHA1` with
//! these: AES decryption (FIPS-197) in CBC or ECB mode with PKCS #7 padding, and SHA-1 (FIPS
//! 180-4). Only decryption is needed: an obfuscator's runtime decrypts what the build encrypted.

/// `a * b` in GF(2^8) with the AES polynomial.
const fn multiply(mut a: u8, mut b: u8) -> u8 {
    let mut product = 0;
    while b != 0 {
        if b & 1 != 0 {
            product ^= a;
        }
        let high = a & 0x80;
        a <<= 1;
        if high != 0 {
            a ^= 0x1b;
        }
        b >>= 1;
    }
    product
}

/// The AES S-box and its inverse.
fn boxes() -> ([u8; 256], [u8; 256]) {
    let mut forward = [0_u8; 256];
    let mut inverse = [0_u8; 256];
    for x in 0..=255_u8 {
        // The multiplicative inverse, x^254, then the affine map.
        let inv = if x == 0 { 0 } else { (0..254).fold(1_u8, |inv, _| multiply(inv, x)) };
        let s = inv ^ inv.rotate_left(1) ^ inv.rotate_left(2) ^ inv.rotate_left(3) ^ inv.rotate_left(4) ^ 0x63;
        forward[usize::from(x)] = s;
        inverse[usize::from(s)] = x;
    }
    (forward, inverse)
}

/// An AES key schedule for decryption.
pub struct Aes {
    rounds: usize,
    words: Vec<[u8; 4]>,
    inverse: [u8; 256],
}

impl Aes {
    /// The schedule of a 16-, 24- or 32-byte key.
    pub fn new(key: &[u8]) -> Option<Self> {
        let nk = match key.len() {
            16 | 24 | 32 => key.len() / 4,
            _ => return None,
        };
        let rounds = nk + 6;
        let (forward, inverse) = boxes();
        let mut words: Vec<[u8; 4]> = key.as_chunks::<4>().0.to_vec();
        let mut rcon = 1_u8;
        for i in nk..4 * (rounds + 1) {
            let mut temp = words[i - 1];
            if i % nk == 0 {
                temp = [temp[1], temp[2], temp[3], temp[0]].map(|b| forward[usize::from(b)]);
                temp[0] ^= rcon;
                rcon = multiply(rcon, 2);
            } else if nk > 6 && i % nk == 4 {
                temp = temp.map(|b| forward[usize::from(b)]);
            }
            let before = words[i - nk];
            words.push([before[0] ^ temp[0], before[1] ^ temp[1], before[2] ^ temp[2], before[3] ^ temp[3]]);
        }
        Some(Self { rounds, words, inverse })
    }

    fn add_round_key(&self, state: &mut [u8; 16], round: usize) {
        for column in 0..4 {
            for row in 0..4 {
                state[row + 4 * column] ^= self.words[round * 4 + column][row];
            }
        }
    }

    /// Decrypt one 16-byte block in place.
    pub fn decrypt_block(&self, state: &mut [u8; 16]) {
        self.add_round_key(state, self.rounds);
        for round in (0..self.rounds).rev() {
            // Inverse ShiftRows: row r moves right by r columns.
            let old = *state;
            for row in 1..4 {
                for column in 0..4 {
                    state[row + 4 * ((column + row) % 4)] = old[row + 4 * column];
                }
            }
            for byte in state.iter_mut() {
                *byte = self.inverse[usize::from(*byte)];
            }
            self.add_round_key(state, round);
            if round > 0 {
                for column in 0..4 {
                    let a = [state[4 * column], state[4 * column + 1], state[4 * column + 2], state[4 * column + 3]];
                    for row in 0..4 {
                        state[4 * column + row] = multiply(a[row], 14)
                            ^ multiply(a[(row + 1) % 4], 11)
                            ^ multiply(a[(row + 2) % 4], 13)
                            ^ multiply(a[(row + 3) % 4], 9);
                    }
                }
            }
        }
    }
}

/// .NET's `CipherMode.CBC` and `CipherMode.ECB`.
pub const CBC: i64 = 1;
pub const ECB: i64 = 2;
/// .NET's `PaddingMode.None` and `PaddingMode.PKCS7`.
pub const NO_PADDING: i64 = 1;
pub const PKCS7: i64 = 2;

/// Decrypt `data` with `key` and `iv` in `mode`, removing `padding`; `None` for a mode, key or
/// length it does not handle, or padding that does not check.
pub fn decrypt(key: &[u8], iv: &[u8], mode: i64, padding: i64, data: &[u8]) -> Option<Vec<u8>> {
    if !data.len().is_multiple_of(16) || (mode == CBC && iv.len() != 16) {
        return None;
    }
    let aes = Aes::new(key)?;
    let mut previous: [u8; 16] = if mode == CBC { iv.try_into().ok()? } else { [0; 16] };
    let mut out = Vec::with_capacity(data.len());
    for chunk in data.as_chunks::<16>().0 {
        let mut block = *chunk;
        aes.decrypt_block(&mut block);
        match mode {
            CBC => {
                for (byte, chain) in block.iter_mut().zip(previous) {
                    *byte ^= chain;
                }
                previous = *chunk;
            }
            ECB => {}
            _ => return None,
        }
        out.extend_from_slice(&block);
    }
    match padding {
        PKCS7 => {
            let pad = usize::from(*out.last()?);
            if pad == 0 || pad > 16 || out[out.len() - pad..].iter().any(|&b| usize::from(b) != pad) {
                return None;
            }
            out.truncate(out.len() - pad);
        }
        NO_PADDING => {}
        _ => return None,
    }
    Some(out)
}

/// The SHA-1 digest of `data`, in the standard's own notation.
#[allow(clippy::many_single_char_names)]
pub fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [0x6745_2301, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476, 0xc3d2_e1f0];
    let mut message = data.to_vec();
    let bits = (data.len() as u64).wrapping_mul(8);
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&bits.to_be_bytes());
    for block in message.as_chunks::<64>().0 {
        let mut w = [0_u32; 80];
        for (i, word) in block.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes(*word);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, &word) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | (!b & d), 0x5a82_7999),
                20..=39 => (b ^ c ^ d, 0x6ed9_eba1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8f1b_bcdc),
                _ => (b ^ c ^ d, 0xca62_c1d6),
            };
            let temp = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(word);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }
        for (state, value) in h.iter_mut().zip([a, b, c, d, e]) {
            *state = state.wrapping_add(value);
        }
    }
    let mut digest = [0_u8; 20];
    for (chunk, word) in digest.as_chunks_mut::<4>().0.iter_mut().zip(h) {
        chunk.copy_from_slice(&word.to_be_bytes());
    }
    digest
}

/// The MD5 digest of `data` (RFC 1321), which a resolver hashes an assembly's name with.
#[allow(clippy::many_single_char_names)] // The RFC's names.
pub fn md5(data: &[u8]) -> [u8; 16] {
    const SHIFTS: [u32; 16] = [7, 12, 17, 22, 5, 9, 14, 20, 4, 11, 16, 23, 6, 10, 15, 21];
    let mut padded = data.to_vec();
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&((data.len() as u64).wrapping_mul(8)).to_le_bytes());
    let mut h: [u32; 4] = [0x6745_2301, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476];
    for block in padded.as_chunks::<64>().0 {
        let words: Vec<u32> = block.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect();
        let [mut a, mut b, mut c, mut d] = h;
        for i in 0..64_usize {
            let (f, g) = match i / 16 {
                0 => ((b & c) | (!b & d), i),
                1 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                2 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            // The sine table: floor(|sin(i + 1)| * 2^32).
            #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let k = (((i + 1) as f64).sin().abs() * 4_294_967_296.0) as u32;
            let rotated =
                a.wrapping_add(f).wrapping_add(k).wrapping_add(words[g]).rotate_left(SHIFTS[(i / 16) * 4 + i % 4]);
            a = d;
            d = c;
            c = b;
            b = b.wrapping_add(rotated);
        }
        for (state, value) in h.iter_mut().zip([a, b, c, d]) {
            *state = state.wrapping_add(value);
        }
    }
    let mut digest = [0_u8; 16];
    for (chunk, word) in digest.as_chunks_mut::<4>().0.iter_mut().zip(h) {
        chunk.copy_from_slice(&word.to_le_bytes());
    }
    digest
}

#[cfg(test)]
mod tests {
    use super::{Aes, CBC, NO_PADDING, decrypt, md5, sha1};

    #[test]
    fn md5_digests_the_rfc_1321_examples() {
        assert_eq!(md5(b"").to_vec(), hex("d41d8cd98f00b204e9800998ecf8427e"));
        assert_eq!(md5(b"abc").to_vec(), hex("900150983cd24fb0d6963f7d28e17f72"));
        let long = b"12345678901234567890123456789012345678901234567890123456789012345678901234567890";
        assert_eq!(md5(long).to_vec(), hex("57edf4a22be3c955ac49da2e2107b67a"));
    }

    fn hex(text: &str) -> Vec<u8> {
        (0..text.len()).step_by(2).map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap_or(0)).collect()
    }

    #[test]
    fn aes_decrypts_the_fips_197_vectors() {
        let plain = hex("00112233445566778899aabbccddeeff");
        for (key, cipher) in [
            ("000102030405060708090a0b0c0d0e0f", "69c4e0d86a7b0430d8cdb78070b4c55a"),
            ("000102030405060708090a0b0c0d0e0f1011121314151617", "dda97ca4864cdfe06eaf70a0ec0d7191"),
            ("000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f", "8ea2b7ca516745bfeafc49904b496089"),
        ] {
            let aes = Aes::new(&hex(key));
            assert!(aes.is_some(), "key {key}");
            let Some(aes) = aes else { return };
            let mut block = [0_u8; 16];
            block.copy_from_slice(&hex(cipher));
            aes.decrypt_block(&mut block);
            assert_eq!(block.to_vec(), plain, "key {key}");
        }
    }

    #[test]
    fn cbc_chains_the_blocks() {
        // NIST SP 800-38A F.2.2, CBC-AES128 decryption, first two blocks.
        let key = hex("2b7e151628aed2a6abf7158809cf4f3c");
        let iv = hex("000102030405060708090a0b0c0d0e0f");
        let cipher = hex("7649abac8119b246cee98e9b12e9197d5086cb9b507219ee95db113a917678b2");
        let plain = decrypt(&key, &iv, CBC, NO_PADDING, &cipher);
        assert_eq!(plain, Some(hex("6bc1bee22e409f96e93d7e117393172aae2d8a571e03ac9c9eb76fac45af8e51")));
    }

    #[test]
    fn sha1_digests_the_fips_180_examples() {
        assert_eq!(sha1(b"abc").to_vec(), hex("a9993e364706816aba3e25717850c26c9cd0d89d"));
        assert_eq!(sha1(b"").to_vec(), hex("da39a3ee5e6b4b0d3255bfef95601890afd80709"));
        let long = b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq";
        assert_eq!(sha1(long).to_vec(), hex("84983e441c3bd26ebaae4aa1f95129e5e54670f1"));
    }
}
