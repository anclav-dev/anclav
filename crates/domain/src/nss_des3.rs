//! Pure-Rust, zero-unsafe 3DES-EDE-CBC decryption (FIPS 46-3 + PKCS#7 unpad)
//! for Mozilla NSS `logins.json` fields and legacy `key4.db` records.

use zeroize::Zeroizing;

use crate::nss_aes::unpad_pkcs7;

const BLOCK_LEN: usize = 8;

const IP: [u8; 64] = [
    58, 50, 42, 34, 26, 18, 10, 2, 60, 52, 44, 36, 28, 20, 12, 4, 62, 54, 46, 38, 30, 22, 14, 6, 64, 56, 48,
    40, 32, 24, 16, 8, 57, 49, 41, 33, 25, 17, 9, 1, 59, 51, 43, 35, 27, 19, 11, 3, 61, 53, 45, 37, 29, 21,
    13, 5, 63, 55, 47, 39, 31, 23, 15, 7,
];

const FP: [u8; 64] = [
    40, 8, 48, 16, 56, 24, 64, 32, 39, 7, 47, 15, 55, 23, 63, 31, 38, 6, 46, 14, 54, 22, 62, 30, 37, 5, 45,
    13, 53, 21, 61, 29, 36, 4, 44, 12, 52, 20, 60, 28, 35, 3, 43, 11, 51, 19, 59, 27, 34, 2, 42, 10, 50, 18,
    58, 26, 33, 1, 41, 9, 49, 17, 57, 25,
];

const E: [u8; 48] = [
    32, 1, 2, 3, 4, 5, 4, 5, 6, 7, 8, 9, 8, 9, 10, 11, 12, 13, 12, 13, 14, 15, 16, 17, 16, 17, 18, 19, 20,
    21, 20, 21, 22, 23, 24, 25, 24, 25, 26, 27, 28, 29, 28, 29, 30, 31, 32, 1,
];

const P: [u8; 32] = [
    16, 7, 20, 21, 29, 12, 28, 17, 1, 15, 23, 26, 5, 18, 31, 10, 2, 8, 24, 14, 32, 27, 3, 9, 19, 13, 30, 6,
    22, 11, 4, 25,
];

const PC1: [u8; 56] = [
    57, 49, 41, 33, 25, 17, 9, 1, 58, 50, 42, 34, 26, 18, 10, 2, 59, 51, 43, 35, 27, 19, 11, 3, 60, 52, 44,
    36, 63, 55, 47, 39, 31, 23, 15, 7, 62, 54, 46, 38, 30, 22, 14, 6, 61, 53, 45, 37, 29, 21, 13, 5, 28, 20,
    12, 4,
];

const PC2: [u8; 48] = [
    14, 17, 11, 24, 1, 5, 3, 28, 15, 6, 21, 10, 23, 19, 12, 4, 26, 8, 16, 7, 27, 20, 13, 2, 41, 52, 31, 37,
    47, 55, 30, 40, 51, 45, 33, 48, 44, 49, 39, 56, 34, 53, 46, 42, 50, 36, 29, 32,
];

const SHIFTS: [u32; 16] = [1, 1, 2, 2, 2, 2, 2, 2, 1, 2, 2, 2, 2, 2, 2, 1];

const SBOXES: [[u8; 64]; 8] = [
    [
        14, 4, 13, 1, 2, 15, 11, 8, 3, 10, 6, 12, 5, 9, 0, 7, 0, 15, 7, 4, 14, 2, 13, 1, 10, 6, 12, 11, 9, 5,
        3, 8, 4, 1, 14, 8, 13, 6, 2, 11, 15, 12, 9, 7, 3, 10, 5, 0, 15, 12, 8, 2, 4, 9, 1, 7, 5, 11, 3, 14,
        10, 0, 6, 13,
    ],
    [
        15, 1, 8, 14, 6, 11, 3, 4, 9, 7, 2, 13, 12, 0, 5, 10, 3, 13, 4, 7, 15, 2, 8, 14, 12, 0, 1, 10, 6, 9,
        11, 5, 0, 14, 7, 11, 10, 4, 13, 1, 5, 8, 12, 6, 9, 3, 2, 15, 13, 8, 10, 1, 3, 15, 4, 2, 11, 6, 7, 12,
        0, 5, 14, 9,
    ],
    [
        10, 0, 9, 14, 6, 3, 15, 5, 1, 13, 12, 7, 11, 4, 2, 8, 13, 7, 0, 9, 3, 4, 6, 10, 2, 8, 5, 14, 12, 11,
        15, 1, 13, 6, 4, 9, 8, 15, 3, 0, 11, 1, 2, 12, 5, 10, 14, 7, 1, 10, 13, 0, 6, 9, 8, 7, 4, 15, 14, 3,
        11, 5, 2, 12,
    ],
    [
        7, 13, 14, 3, 0, 6, 9, 10, 1, 2, 8, 5, 11, 12, 4, 15, 13, 8, 11, 5, 6, 15, 0, 3, 4, 7, 2, 12, 1, 10,
        14, 9, 10, 6, 9, 0, 12, 11, 7, 13, 15, 1, 3, 14, 5, 2, 8, 4, 3, 15, 0, 6, 10, 1, 13, 8, 9, 4, 5, 11,
        12, 7, 2, 14,
    ],
    [
        2, 12, 4, 1, 7, 10, 11, 6, 8, 5, 3, 15, 13, 0, 14, 9, 14, 11, 2, 12, 4, 7, 13, 1, 5, 0, 15, 10, 3, 9,
        8, 6, 4, 2, 1, 11, 10, 13, 7, 8, 15, 9, 12, 5, 6, 3, 0, 14, 11, 8, 12, 7, 1, 14, 2, 13, 6, 15, 0, 9,
        10, 4, 5, 3,
    ],
    [
        12, 1, 10, 15, 9, 2, 6, 8, 0, 13, 3, 4, 14, 7, 5, 11, 10, 15, 4, 2, 7, 12, 9, 5, 6, 1, 13, 14, 0, 11,
        3, 8, 9, 14, 15, 5, 2, 8, 12, 3, 7, 0, 4, 10, 1, 13, 11, 6, 4, 3, 2, 12, 9, 5, 15, 10, 11, 14, 1, 7,
        6, 0, 8, 13,
    ],
    [
        4, 11, 2, 14, 15, 0, 8, 13, 3, 12, 9, 7, 5, 10, 6, 1, 13, 0, 11, 7, 4, 9, 1, 10, 14, 3, 5, 12, 2, 15,
        8, 6, 1, 4, 11, 13, 12, 3, 7, 14, 10, 15, 6, 8, 0, 5, 9, 2, 6, 11, 13, 8, 1, 4, 10, 7, 9, 5, 0, 15,
        14, 2, 3, 12,
    ],
    [
        13, 2, 8, 4, 6, 15, 11, 1, 10, 9, 3, 14, 5, 0, 12, 7, 1, 15, 13, 8, 10, 3, 7, 4, 12, 5, 6, 11, 0, 14,
        9, 2, 7, 11, 4, 1, 9, 12, 14, 2, 0, 6, 10, 13, 15, 3, 5, 8, 2, 1, 14, 7, 4, 10, 8, 13, 15, 12, 9, 0,
        3, 5, 6, 11,
    ],
];

/// Decrypts `ciphertext` with 3DES-EDE-CBC and validates/strips PKCS#7 padding.
pub(crate) fn des3_ede_cbc_decrypt(
    key: &[u8; 24],
    iv: [u8; BLOCK_LEN],
    ciphertext: &[u8],
) -> Option<Zeroizing<Vec<u8>>> {
    if ciphertext.is_empty() || !ciphertext.len().is_multiple_of(BLOCK_LEN) {
        return None;
    }
    let k1 = Zeroizing::new(subkeys(&key[0..8]));
    let k2 = Zeroizing::new(subkeys(&key[8..16]));
    let k3 = Zeroizing::new(subkeys(&key[16..24]));
    let mut out = Zeroizing::new(Vec::with_capacity(ciphertext.len()));
    let mut prev = u64::from_be_bytes(iv);
    for chunk in ciphertext.chunks_exact(BLOCK_LEN) {
        let ct = u64::from_be_bytes([
            chunk[0], chunk[1], chunk[2], chunk[3], chunk[4], chunk[5], chunk[6], chunk[7],
        ]);
        let step1 = des_block(ct, &k3, true);
        let step2 = des_block(step1, &k2, false);
        let step3 = des_block(step2, &k1, true);
        out.extend_from_slice(&(step3 ^ prev).to_be_bytes());
        prev = ct;
    }
    unpad_pkcs7(&mut out, BLOCK_LEN)?;
    Some(out)
}

#[cfg(test)]
pub(crate) fn des3_ede_cbc_encrypt(key: &[u8; 24], iv: [u8; BLOCK_LEN], plaintext: &[u8]) -> Vec<u8> {
    let k1 = subkeys(&key[0..8]);
    let k2 = subkeys(&key[8..16]);
    let k3 = subkeys(&key[16..24]);
    let pad = BLOCK_LEN - (plaintext.len() % BLOCK_LEN);
    let mut padded = plaintext.to_vec();
    padded.resize(plaintext.len() + pad, u8::try_from(pad).unwrap());
    let mut out = Vec::with_capacity(padded.len());
    let mut prev = u64::from_be_bytes(iv);
    for chunk in padded.chunks_exact(BLOCK_LEN) {
        let pt = u64::from_be_bytes([
            chunk[0], chunk[1], chunk[2], chunk[3], chunk[4], chunk[5], chunk[6], chunk[7],
        ]) ^ prev;
        let step1 = des_block(pt, &k1, false);
        let step2 = des_block(step1, &k2, true);
        let ct = des_block(step2, &k3, false);
        out.extend_from_slice(&ct.to_be_bytes());
        prev = ct;
    }
    out
}

fn permute(input: u64, input_bits: u32, table: &[u8]) -> u64 {
    let mut out = 0u64;
    for &pos in table {
        let shift = input_bits - u32::from(pos);
        out = (out << 1) | ((input >> shift) & 1);
    }
    out
}

fn subkeys(key: &[u8]) -> [u64; 16] {
    let raw = u64::from_be_bytes([key[0], key[1], key[2], key[3], key[4], key[5], key[6], key[7]]);
    let permuted = permute(raw, 64, &PC1);
    let mut c = ((permuted >> 28) & 0x0fff_ffff) as u32;
    let mut d = (permuted & 0x0fff_ffff) as u32;
    let mut keys = [0u64; 16];
    for (i, &shift) in SHIFTS.iter().enumerate() {
        c = ((c << shift) | (c >> (28 - shift))) & 0x0fff_ffff;
        d = ((d << shift) | (d >> (28 - shift))) & 0x0fff_ffff;
        let cd = (u64::from(c) << 28) | u64::from(d);
        keys[i] = permute(cd, 56, &PC2);
    }
    keys
}

fn des_block(block: u64, keys: &[u64; 16], decrypt: bool) -> u64 {
    let ip = permute(block, 64, &IP);
    let mut left = u32::try_from(ip >> 32).unwrap_or(0);
    let mut right = u32::try_from(ip & 0xffff_ffff).unwrap_or(0);
    for i in 0..16 {
        let k = if decrypt { keys[15 - i] } else { keys[i] };
        let next_r = left ^ feistel(right, k);
        left = right;
        right = next_r;
    }
    let pre = (u64::from(right) << 32) | u64::from(left);
    permute(pre, 64, &FP)
}

fn feistel(r: u32, subkey: u64) -> u32 {
    let expanded = permute(u64::from(r), 32, &E) ^ subkey;
    let mut out = 0u32;
    for (idx, sbox) in SBOXES.iter().enumerate() {
        let chunk = usize::try_from((expanded >> (42 - idx * 6)) & 0x3f).unwrap_or(0);
        let row = ((chunk & 0x20) >> 4) | (chunk & 0x01);
        let col = (chunk >> 1) & 0x0f;
        let val = u32::from(sbox[row * 16 + col]);
        out = (out << 4) | val;
    }
    u32::try_from(permute(u64::from(out), 32, &P) & 0xffff_ffff).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn des3_ede_cbc_round_trips_and_matches_known_single_des_vector() {
        let single_key = 0x1334_5779_9bbc_dff1u64.to_be_bytes();
        let sk = subkeys(&single_key);
        let pt = 0x0123_4567_89ab_cdefu64;
        let ct = des_block(pt, &sk, false);
        assert_eq!(ct, 0x85e8_1354_0f0a_b405);
        assert_eq!(des_block(ct, &sk, true), pt);

        let triple_key = *b"0123456789abcdefABCDEFGH";
        let iv = *b"12345678";
        let ct_cbc = des3_ede_cbc_encrypt(&triple_key, iv, b"alice@example.com");
        let dec = des3_ede_cbc_decrypt(&triple_key, iv, &ct_cbc).unwrap();
        assert_eq!(&*dec, b"alice@example.com");
    }
}
