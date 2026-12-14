//! Pure-Rust, zero-unsafe NIST SP 800-38D AES-256-GCM decryption for
//! Firefox/Camoufox `logins.db` JWE `secFields` (`alg: "dir"`, `enc: "A256GCM"`).

use zeroize::Zeroizing;

use crate::nss_aes::{aes256_encrypt_block_with_rk, aes256_expand_key};

const BLOCK_LEN: usize = 16;
const IV_LEN: usize = 12;
/// NIST SP 800-38D maximum plaintext/ciphertext length for 96-bit IV: `(2^32 - 2) * 16`.
const MAX_GCM_DATA_BYTES: u64 = ((1u64 << 32) - 2) * (BLOCK_LEN as u64);
/// GHASH reduction polynomial `R = 0xe1 || 0^120` in big-endian `u128`.
const GHASH_R: u128 = 0xe1u128 << 120;

/// Decrypts and authenticates `ciphertext` with AES-256-GCM (96-bit IV, 128-bit tag).
///
/// Verifies the authentication tag in constant time before decrypting and returns
/// `None` if authentication fails or input lengths exceed SP 800-38D limits.
pub(crate) fn aes256_gcm_decrypt(
    key: &[u8; 32],
    iv: &[u8; IV_LEN],
    aad: &[u8],
    ciphertext: &[u8],
    tag: &[u8; BLOCK_LEN],
) -> Option<Zeroizing<Vec<u8>>> {
    let ct_len = u64::try_from(ciphertext.len()).ok()?;
    let aad_len = u64::try_from(aad.len()).ok()?;
    if ct_len > MAX_GCM_DATA_BYTES {
        return None;
    }
    let aad_bits = aad_len.checked_mul(8)?;
    let ct_bits = ct_len.checked_mul(8)?;

    let rk = Zeroizing::new(aes256_expand_key(key));
    let h = Zeroizing::new(aes256_encrypt_block_with_rk([0u8; BLOCK_LEN], &rk));

    let j0 = counter_block(iv, 1);
    let s = ghash(&h, aad, ciphertext, aad_bits, ct_bits);
    let ej0 = Zeroizing::new(aes256_encrypt_block_with_rk(j0, &rk));

    let mut expected_tag = Zeroizing::new([0u8; BLOCK_LEN]);
    for i in 0..BLOCK_LEN {
        expected_tag[i] = ej0[i] ^ s[i];
    }

    if !ct_eq_16(&expected_tag, tag) {
        return None;
    }

    let mut plaintext = Zeroizing::new(Vec::with_capacity(ciphertext.len()));
    gctr(&rk, iv, ciphertext, &mut plaintext);
    Some(plaintext)
}

/// Encrypts `plaintext` with AES-256-GCM (test fixture helper).
#[cfg(test)]
pub(crate) fn aes256_gcm_encrypt(
    key: &[u8; 32],
    iv: &[u8; IV_LEN],
    aad: &[u8],
    plaintext: &[u8],
) -> (Vec<u8>, [u8; BLOCK_LEN]) {
    let rk = Zeroizing::new(aes256_expand_key(key));
    let h = Zeroizing::new(aes256_encrypt_block_with_rk([0u8; BLOCK_LEN], &rk));

    let mut ciphertext = Vec::with_capacity(plaintext.len());
    gctr(&rk, iv, plaintext, &mut ciphertext);

    let aad_bits = u64::try_from(aad.len()).expect("aad len fits") * 8;
    let ct_bits = u64::try_from(ciphertext.len()).expect("ct len fits") * 8;
    let s = ghash(&h, aad, &ciphertext, aad_bits, ct_bits);
    let ej0 = Zeroizing::new(aes256_encrypt_block_with_rk(counter_block(iv, 1), &rk));
    let mut tag = [0u8; BLOCK_LEN];
    for i in 0..BLOCK_LEN {
        tag[i] = ej0[i] ^ s[i];
    }
    (ciphertext, tag)
}

fn counter_block(iv: &[u8; IV_LEN], counter: u32) -> [u8; BLOCK_LEN] {
    let mut block = [0u8; BLOCK_LEN];
    block[..IV_LEN].copy_from_slice(iv);
    block[IV_LEN..].copy_from_slice(&counter.to_be_bytes());
    block
}

fn gctr(rk: &[[u8; BLOCK_LEN]; 15], iv: &[u8; IV_LEN], input: &[u8], output: &mut Vec<u8>) {
    let mut counter = 2u32;
    for chunk in input.chunks(BLOCK_LEN) {
        let ks = Zeroizing::new(aes256_encrypt_block_with_rk(counter_block(iv, counter), rk));
        for (&b, &k) in chunk.iter().zip(ks.iter()) {
            output.push(b ^ k);
        }
        counter = counter.wrapping_add(1);
    }
}

fn ghash(h: &[u8; BLOCK_LEN], aad: &[u8], ciphertext: &[u8], aad_bits: u64, ct_bits: u64) -> [u8; BLOCK_LEN] {
    let h_int = u128::from_be_bytes(*h);
    let mut y = 0u128;
    ghash_update(&mut y, h_int, aad);
    ghash_update(&mut y, h_int, ciphertext);

    let mut len_block = [0u8; BLOCK_LEN];
    len_block[..8].copy_from_slice(&aad_bits.to_be_bytes());
    len_block[8..].copy_from_slice(&ct_bits.to_be_bytes());
    y ^= u128::from_be_bytes(len_block);
    y = gf128_mul(y, h_int);
    y.to_be_bytes()
}

fn ghash_update(y: &mut u128, h: u128, data: &[u8]) {
    for chunk in data.chunks(BLOCK_LEN) {
        let mut block = [0u8; BLOCK_LEN];
        block[..chunk.len()].copy_from_slice(chunk);
        *y ^= u128::from_be_bytes(block);
        *y = gf128_mul(*y, h);
    }
}

/// NIST SP 800-38D Algorithm 1: multiplication in `GF(2^128)` (constant-time).
fn gf128_mul(x: u128, y: u128) -> u128 {
    let mut z = 0u128;
    let mut v = y;
    for i in 0..128 {
        let bit = (x >> (127 - i)) & 1;
        let mask = 0u128.wrapping_sub(bit);
        z ^= v & mask;

        let lsb = v & 1;
        let r_mask = 0u128.wrapping_sub(lsb);
        v = (v >> 1) ^ (GHASH_R & r_mask);
    }
    z
}

fn ct_eq_16(a: &[u8; BLOCK_LEN], b: &[u8; BLOCK_LEN]) -> bool {
    let mut diff = 0u8;
    for i in 0..BLOCK_LEN {
        diff |= a[i] ^ b[i];
    }
    diff == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        assert_eq!(s.len() % 2, 0);
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    fn hex_arr<const N: usize>(s: &str) -> [u8; N] {
        hex(s).try_into().unwrap()
    }

    #[test]
    fn nist_sp_800_38d_test_case_13_empty_pt_and_aad() {
        let key = [0u8; 32];
        let iv = [0u8; 12];
        let tag: [u8; 16] = hex_arr("530f8afbc74536b9a963b4f1c4cb738b");
        let pt = aes256_gcm_decrypt(&key, &iv, &[], &[], &tag).unwrap();
        assert!(pt.is_empty());
        let (ct, enc_tag) = aes256_gcm_encrypt(&key, &iv, &[], &[]);
        assert!(ct.is_empty());
        assert_eq!(enc_tag, tag);
    }

    #[test]
    fn nist_sp_800_38d_test_case_14_zero_block_empty_aad() {
        let key = [0u8; 32];
        let iv = [0u8; 12];
        let ct = hex("cea7403d4d606b6e074ec5d3baf39d18");
        let tag: [u8; 16] = hex_arr("d0d1c8a799996bf0265b98b5d48ab919");
        let pt = aes256_gcm_decrypt(&key, &iv, &[], &ct, &tag).unwrap();
        assert_eq!(pt.as_slice(), &[0u8; 16]);
    }

    #[test]
    fn nist_sp_800_38d_test_case_15_multiblock_empty_aad() {
        let key: [u8; 32] = hex_arr("feffe9928665731c6d6a8f9467308308feffe9928665731c6d6a8f9467308308");
        let iv: [u8; 12] = hex_arr("cafebabefacedbaddecaf888");
        let expected_pt = hex("d9313225f88406e5a55909c5aff5269a86a7a9531534f7da2e4c303d8a318a72\
             1c3c0c95956809532fcf0e2449a6b525b16aedf5aa0de657ba637b391aafd255");
        let ct = hex("522dc1f099567d07f47f37a32a84427d643a8cdcbfe5c0c97598a2bd2555d1aa\
             8cb08e48590dbb3da7b08b1056828838c5f61e6393ba7a0abcc9f662898015ad");
        let tag: [u8; 16] = hex_arr("b094dac5d93471bdec1a502270e3cc6c");
        let pt = aes256_gcm_decrypt(&key, &iv, &[], &ct, &tag).unwrap();
        assert_eq!(pt.as_slice(), expected_pt.as_slice());
    }

    #[test]
    fn nist_sp_800_38d_test_case_16_non_empty_aad_and_tamper_rejection() {
        let key: [u8; 32] = hex_arr("feffe9928665731c6d6a8f9467308308feffe9928665731c6d6a8f9467308308");
        let iv: [u8; 12] = hex_arr("cafebabefacedbaddecaf888");
        let aad = hex("feedfacedeadbeeffeedfacedeadbeefabaddad2");
        let expected_pt = hex("d9313225f88406e5a55909c5aff5269a86a7a9531534f7da2e4c303d8a318a72\
             1c3c0c95956809532fcf0e2449a6b525b16aedf5aa0de657ba637b39");
        let ct = hex("522dc1f099567d07f47f37a32a84427d643a8cdcbfe5c0c97598a2bd2555d1aa\
             8cb08e48590dbb3da7b08b1056828838c5f61e6393ba7a0abcc9f662");
        let tag: [u8; 16] = hex_arr("76fc6ece0f4e1768cddf8853bb2d551b");

        let pt = aes256_gcm_decrypt(&key, &iv, &aad, &ct, &tag).unwrap();
        assert_eq!(pt.as_slice(), expected_pt.as_slice());

        // Tampered tag rejected.
        let mut bad_tag = tag;
        bad_tag[15] ^= 0x01;
        assert!(aes256_gcm_decrypt(&key, &iv, &aad, &ct, &bad_tag).is_none());

        // Tampered ciphertext rejected.
        let mut bad_ct = ct.clone();
        bad_ct[0] ^= 0x80;
        assert!(aes256_gcm_decrypt(&key, &iv, &aad, &bad_ct, &tag).is_none());

        // Tampered AAD rejected.
        let mut bad_aad = aad.clone();
        bad_aad[19] ^= 0x04;
        assert!(aes256_gcm_decrypt(&key, &iv, &bad_aad, &ct, &tag).is_none());

        // Wrong key and wrong IV rejected.
        let mut bad_key = key;
        bad_key[31] ^= 0x01;
        assert!(aes256_gcm_decrypt(&bad_key, &iv, &aad, &ct, &tag).is_none());

        let mut bad_iv = iv;
        bad_iv[0] ^= 0x01;
        assert!(aes256_gcm_decrypt(&key, &bad_iv, &aad, &ct, &tag).is_none());
    }
}
