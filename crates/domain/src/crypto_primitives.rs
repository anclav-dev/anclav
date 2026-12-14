//! Minimal pure-Rust cryptographic primitives shared by TOTP (`totp.rs`) and
//! Mozilla NSS browser-login decryption (`browser_logins.rs`).
//!
//! Zero `unsafe`; reuses `sha2` already in `anclav-domain`.

use sha2::{Digest, Sha256, Sha512};
use zeroize::Zeroizing;

/// SHA-1 digest size in bytes.
pub const SHA1_LEN: usize = 20;
/// SHA-1 / SHA-256 HMAC block size in bytes.
const SHA1_BLOCK_LEN: usize = 64;
const SHA256_BLOCK_LEN: usize = 64;
/// SHA-512 HMAC block size in bytes.
const SHA512_BLOCK_LEN: usize = 128;

const IPAD: u8 = 0x36;
const OPAD: u8 = 0x5c;

/// Pure-Rust FIPS 180-4 SHA-1 (used only for RFC 6238 TOTP and Mozilla NSS PBE).
pub(crate) fn sha1(data: &[u8]) -> [u8; SHA1_LEN] {
    const H0: [u32; 5] = [0x6745_2301, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476, 0xc3d2_e1f0];

    let mut state = H0;
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = Zeroizing::new(Vec::with_capacity(data.len() + 72));
    padded.extend_from_slice(data);
    padded.push(0x80);
    while padded.len() % SHA1_BLOCK_LEN != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    let mut schedule = Zeroizing::new([0u32; 80]);
    for chunk in padded.chunks_exact(SHA1_BLOCK_LEN) {
        for (idx, word) in chunk.chunks_exact(4).enumerate() {
            schedule[idx] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for idx in 16..80 {
            schedule[idx] = (schedule[idx - 3] ^ schedule[idx - 8] ^ schedule[idx - 14] ^ schedule[idx - 16])
                .rotate_left(1);
        }
        let [mut h0, mut h1, mut h2, mut h3, mut h4] = state;
        for (round, &word) in schedule.iter().enumerate() {
            let (func, round_k) = match round {
                0..=19 => ((h1 & h2) | ((!h1) & h3), 0x5a82_7999u32),
                20..=39 => (h1 ^ h2 ^ h3, 0x6ed9_eba1u32),
                40..=59 => ((h1 & h2) | (h1 & h3) | (h2 & h3), 0x8f1b_bcdc_u32),
                _ => (h1 ^ h2 ^ h3, 0xca62_c1d6u32),
            };
            let temp = h0
                .rotate_left(5)
                .wrapping_add(func)
                .wrapping_add(h4)
                .wrapping_add(round_k)
                .wrapping_add(word);
            h4 = h3;
            h3 = h2;
            h2 = h1.rotate_left(30);
            h1 = h0;
            h0 = temp;
        }
        state[0] = state[0].wrapping_add(h0);
        state[1] = state[1].wrapping_add(h1);
        state[2] = state[2].wrapping_add(h2);
        state[3] = state[3].wrapping_add(h3);
        state[4] = state[4].wrapping_add(h4);
    }

    let mut out = [0u8; SHA1_LEN];
    for (i, word) in state.iter().enumerate() {
        out[i * 4..(i + 1) * 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

/// RFC 2104 HMAC-SHA1.
pub(crate) fn hmac_sha1(key: &[u8], msg: &[u8]) -> [u8; SHA1_LEN] {
    let mut k = Zeroizing::new([0u8; SHA1_BLOCK_LEN]);
    if key.len() > SHA1_BLOCK_LEN {
        k[..SHA1_LEN].copy_from_slice(&sha1(key));
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let mut inner = Zeroizing::new(Vec::with_capacity(SHA1_BLOCK_LEN + msg.len()));
    inner.extend(k.iter().map(|b| b ^ IPAD));
    inner.extend_from_slice(msg);
    let inner_hash = sha1(&inner);

    let mut outer = Zeroizing::new(Vec::with_capacity(SHA1_BLOCK_LEN + SHA1_LEN));
    outer.extend(k.iter().map(|b| b ^ OPAD));
    outer.extend_from_slice(&inner_hash);
    sha1(&outer)
}

/// RFC 2104 HMAC-SHA256.
pub(crate) fn hmac_sha256(key: &[u8], msg: &[u8]) -> [u8; 32] {
    let mut k = Zeroizing::new([0u8; SHA256_BLOCK_LEN]);
    if key.len() > SHA256_BLOCK_LEN {
        let digest = Sha256::digest(key);
        k[..32].copy_from_slice(&digest);
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let mut inner = Sha256::new();
    let ipad_key = Zeroizing::new(std::array::from_fn::<u8, SHA256_BLOCK_LEN, _>(|i| k[i] ^ IPAD));
    inner.update(*ipad_key);
    inner.update(msg);
    let inner_hash = inner.finalize();

    let mut outer = Sha256::new();
    let opad_key = Zeroizing::new(std::array::from_fn::<u8, SHA256_BLOCK_LEN, _>(|i| k[i] ^ OPAD));
    outer.update(*opad_key);
    outer.update(inner_hash);
    outer.finalize().into()
}

/// RFC 2104 HMAC-SHA512.
pub(crate) fn hmac_sha512(key: &[u8], msg: &[u8]) -> [u8; 64] {
    let mut k = Zeroizing::new([0u8; SHA512_BLOCK_LEN]);
    if key.len() > SHA512_BLOCK_LEN {
        let digest = Sha512::digest(key);
        k[..64].copy_from_slice(&digest);
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let mut inner = Sha512::new();
    let ipad_key = Zeroizing::new(std::array::from_fn::<u8, SHA512_BLOCK_LEN, _>(|i| k[i] ^ IPAD));
    inner.update(*ipad_key);
    inner.update(msg);
    let inner_hash = inner.finalize();

    let mut outer = Sha512::new();
    let opad_key = Zeroizing::new(std::array::from_fn::<u8, SHA512_BLOCK_LEN, _>(|i| k[i] ^ OPAD));
    outer.update(*opad_key);
    outer.update(inner_hash);
    outer.finalize().into()
}

/// RFC 2898 PBKDF2-HMAC-SHA256; writes `out.len()` derived bytes.
pub(crate) fn pbkdf2_hmac_sha256(password: &[u8], salt: &[u8], iterations: u32, out: &mut [u8]) {
    if iterations == 0 || out.is_empty() {
        return;
    }
    let mut k = Zeroizing::new([0u8; SHA256_BLOCK_LEN]);
    if password.len() > SHA256_BLOCK_LEN {
        let digest = Sha256::digest(password);
        k[..32].copy_from_slice(&digest);
    } else {
        k[..password.len()].copy_from_slice(password);
    }
    let ipad_key = Zeroizing::new(std::array::from_fn::<u8, SHA256_BLOCK_LEN, _>(|i| k[i] ^ IPAD));
    let opad_key = Zeroizing::new(std::array::from_fn::<u8, SHA256_BLOCK_LEN, _>(|i| k[i] ^ OPAD));
    let mut inner_base = Sha256::new();
    inner_base.update(*ipad_key);
    let mut outer_base = Sha256::new();
    outer_base.update(*opad_key);

    let hmac_round = |msg: &[u8]| -> Zeroizing<[u8; 32]> {
        let mut inner = inner_base.clone();
        inner.update(msg);
        let inner_hash = inner.finalize();
        let mut outer = outer_base.clone();
        outer.update(inner_hash);
        Zeroizing::new(outer.finalize().into())
    };

    let mut salt_block = Vec::with_capacity(salt.len() + 4);
    for (block_idx, chunk) in out.chunks_mut(32).enumerate() {
        let idx = u32::try_from(block_idx + 1).unwrap_or(u32::MAX);
        salt_block.clear();
        salt_block.extend_from_slice(salt);
        salt_block.extend_from_slice(&idx.to_be_bytes());
        let mut u = hmac_round(&salt_block);
        let mut t = Zeroizing::new(*u);
        for _ in 1..iterations {
            u = hmac_round(&*u);
            for (ti, ui) in t.iter_mut().zip(u.iter()) {
                *ti ^= *ui;
            }
        }
        chunk.copy_from_slice(&t[..chunk.len()]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(bytes: &[u8]) -> String {
        let mut s = String::with_capacity(bytes.len() * 2);
        for b in bytes {
            use std::fmt::Write as _;
            let _ = write!(s, "{b:02x}");
        }
        s
    }

    #[test]
    fn sha1_matches_fips_180_4_vectors() {
        assert_eq!(hex(&sha1(b"")), "da39a3ee5e6b4b0d3255bfef95601890afd80709");
        assert_eq!(hex(&sha1(b"abc")), "a9993e364706816aba3e25717850c26c9cd0d89d");
        assert_eq!(
            hex(&sha1(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq")),
            "84983e441c3bd26ebaae4aa1f95129e5e54670f1"
        );
    }

    #[test]
    fn hmac_and_pbkdf2_match_rfc_vectors() {
        assert_eq!(
            hex(&hmac_sha1(b"Jefe", b"what do ya want for nothing?")),
            "effcdf6ae5eb2fa2d27416d5f184df9c259a7c79"
        );
        assert_eq!(
            hex(&hmac_sha256(b"Jefe", b"what do ya want for nothing?")),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
        let mut dk = [0u8; 32];
        pbkdf2_hmac_sha256(b"password", b"salt", 1, &mut dk);
        assert_eq!(
            hex(&dk),
            "120fb6cffcf8b32c43e7225256c4f837a86548c92ccc35480805987cb70be17b"
        );
        pbkdf2_hmac_sha256(b"password", b"salt", 2, &mut dk);
        assert_eq!(
            hex(&dk),
            "ae4d0c95af6b46d32d0adff928f06dd02a303f8ef3c251dfd6e2d85a95474c43"
        );
        pbkdf2_hmac_sha256(b"password", b"salt", 4096, &mut dk);
        assert_eq!(
            hex(&dk),
            "c5e478d59288c841aa530db6845c4c8d962893a001ce4e11a4963873aa98134a"
        );
    }
}
