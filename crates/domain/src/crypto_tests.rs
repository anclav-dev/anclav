//! Known-answer tests: they pin the library calls to the published vectors
//! (FIPS 180-4, FIPS 197, RFC 2202/4231/6070, NIST SP 800-38D), so a version
//! bump or a wrong mode/padding choice fails here first.

use aes::cipher::{BlockCipherDecrypt as _, BlockCipherEncrypt as _};
use hmac::Hmac;
use sha2::{Sha256, Sha512};

use super::*;

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut s, b| {
            let _ = write!(s, "{b:02x}");
            s
        })
}

fn unhex(s: &str) -> Vec<u8> {
    assert_eq!(s.len() % 2, 0);
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

fn unhex_arr<const N: usize>(s: &str) -> [u8; N] {
    unhex(s).try_into().unwrap()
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
fn hmac_matches_rfc_2202_and_4231_vectors() {
    let msg = b"what do ya want for nothing?";
    assert_eq!(
        hex(&hmac_digest::<Hmac<Sha1>>(b"Jefe", msg).unwrap()),
        "effcdf6ae5eb2fa2d27416d5f184df9c259a7c79"
    );
    assert_eq!(
        hex(&hmac_digest::<Hmac<Sha256>>(b"Jefe", msg).unwrap()),
        "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
    );
    assert_eq!(
        hex(&hmac_digest::<Hmac<Sha512>>(b"Jefe", msg).unwrap()),
        "164b7a7bfcf819e2e395fbe73b56e0a387bd64222e831fd610270cd7ea250554\
         9758bf75c05a994a6d034f65f8f0e6fdcaeab1a34d4a6b4b636e070a38bce737"
    );
}

#[test]
fn pbkdf2_hmac_sha256_matches_published_vectors() {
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

#[test]
fn aes256_block_matches_fips_197_vector() {
    let key: [u8; 32] = unhex_arr("000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f");
    let pt: [u8; 16] = unhex_arr("00112233445566778899aabbccddeeff");
    let ct: [u8; 16] = unhex_arr("8ea2b7ca516745bfeafc49904b496089");
    let cipher = Aes256::new_from_slice(&key).unwrap();
    let mut block = pt.into();
    cipher.encrypt_block(&mut block);
    assert_eq!(<[u8; 16]>::from(block), ct);
    cipher.decrypt_block(&mut block);
    assert_eq!(<[u8; 16]>::from(block), pt);
}

#[test]
fn aes256_cbc_round_trips_and_rejects_bad_padding_or_length() {
    let key = [0x42u8; 32];
    let iv = [0x17u8; 16];
    let ct = aes256_cbc_encrypt(&key, &iv, b"password-check");
    assert_eq!(
        aes256_cbc_decrypt(&key, &iv, &ct).unwrap().as_slice(),
        b"password-check"
    );
    assert!(aes256_cbc_decrypt(&key, &iv, &[]).is_none());
    assert!(aes256_cbc_decrypt(&key, &iv, &ct[..ct.len() - 1]).is_none());
    // Wrong key: the last block's padding no longer checks out.
    assert!(aes256_cbc_decrypt(&[0x43u8; 32], &iv, &ct).is_none());
}

#[test]
fn aes256_cbc_matches_sp_800_38a_f_2_6() {
    // SP 800-38A F.2.5/F.2.6 (CBC-AES256), plus the PKCS#7 block NSS adds
    // (16 x 0x10, encrypted after the four vector blocks; from OpenSSL).
    let key: [u8; 32] = unhex_arr("603deb1015ca71be2b73aef0857d77811f352c073b6108d72d9810a30914dff4");
    let iv: [u8; 16] = unhex_arr("000102030405060708090a0b0c0d0e0f");
    let pt = unhex(
        "6bc1bee22e409f96e93d7e117393172aae2d8a571e03ac9c9eb76fac45af8e51\
         30c81c46a35ce411e5fbc1191a0a52eff69f2445df4f9b17ad2b417be66c3710",
    );
    let ct = unhex(
        "f58c4c04d6e5f1ba779eabfb5f7bfbd69cfc4e967edb808d679f777bc6702c7d\
         39f23369a9d9bacfa530e26304231461b2eb05e2c39be9fcda6c19078c6a9d1b\
         3f461796d6b0d6b2e0c2a72b4d80e644",
    );
    assert_eq!(
        aes256_cbc_decrypt(&key, &iv, &ct).unwrap().as_slice(),
        pt.as_slice()
    );
    assert_eq!(aes256_cbc_encrypt(&key, &iv, &pt), ct);
}

#[test]
fn des3_ede_cbc_matches_an_independent_implementation() {
    // OpenSSL `enc -des-ede3-cbc` (PKCS#7) of the same key, IV and text.
    let key = *b"0123456789abcdefABCDEFGH";
    let iv = *b"12345678";
    let ct = unhex("e3b3ca8f313560373740083c76a9910ebc459f4e9b58aa2b");
    assert_eq!(
        des3_ede_cbc_decrypt(&key, iv, &ct).unwrap().as_slice(),
        b"alice@example.com"
    );
    assert_eq!(des3_ede_cbc_encrypt(&key, iv, b"alice@example.com"), ct);
}

#[test]
fn des_matches_known_single_des_vector_and_3des_cbc_round_trips() {
    let des = des::Des::new_from_slice(&0x1334_5779_9bbc_dff1u64.to_be_bytes()).unwrap();
    let mut block = 0x0123_4567_89ab_cdefu64.to_be_bytes().into();
    des.encrypt_block(&mut block);
    assert_eq!(u64::from_be_bytes(block.into()), 0x85e8_1354_0f0a_b405);
    des.decrypt_block(&mut block);
    assert_eq!(u64::from_be_bytes(block.into()), 0x0123_4567_89ab_cdef);

    let key = *b"0123456789abcdefABCDEFGH";
    let iv = *b"12345678";
    let ct = des3_ede_cbc_encrypt(&key, iv, b"alice@example.com");
    assert_eq!(
        des3_ede_cbc_decrypt(&key, iv, &ct).unwrap().as_slice(),
        b"alice@example.com"
    );
    assert!(des3_ede_cbc_decrypt(&key, iv, &ct[..7]).is_none());
}

#[test]
fn gcm_nist_test_cases_13_and_14() {
    let key = [0u8; 32];
    let iv = [0u8; 12];
    let tag13: [u8; 16] = unhex_arr("530f8afbc74536b9a963b4f1c4cb738b");
    assert!(
        aes256_gcm_decrypt(&key, &iv, &[], &[], &tag13)
            .unwrap()
            .is_empty()
    );
    assert_eq!(aes256_gcm_encrypt(&key, &iv, &[], &[]), (Vec::new(), tag13));

    let ct = unhex("cea7403d4d606b6e074ec5d3baf39d18");
    let tag14: [u8; 16] = unhex_arr("d0d1c8a799996bf0265b98b5d48ab919");
    assert_eq!(
        aes256_gcm_decrypt(&key, &iv, &[], &ct, &tag14)
            .unwrap()
            .as_slice(),
        &[0u8; 16]
    );
}

const GCM_KEY_15: &str = "feffe9928665731c6d6a8f9467308308feffe9928665731c6d6a8f9467308308";
const GCM_IV_15: &str = "cafebabefacedbaddecaf888";
const GCM_PT_15: &str = "d9313225f88406e5a55909c5aff5269a86a7a9531534f7da2e4c303d8a318a72\
                         1c3c0c95956809532fcf0e2449a6b525b16aedf5aa0de657ba637b391aafd255";
const GCM_CT_15: &str = "522dc1f099567d07f47f37a32a84427d643a8cdcbfe5c0c97598a2bd2555d1aa\
                         8cb08e48590dbb3da7b08b1056828838c5f61e6393ba7a0abcc9f662898015ad";

#[test]
fn gcm_nist_test_case_15_multiblock_empty_aad() {
    let key: [u8; 32] = unhex_arr(GCM_KEY_15);
    let iv: [u8; 12] = unhex_arr(GCM_IV_15);
    let tag: [u8; 16] = unhex_arr("b094dac5d93471bdec1a502270e3cc6c");
    let pt = aes256_gcm_decrypt(&key, &iv, &[], &unhex(GCM_CT_15), &tag).unwrap();
    assert_eq!(pt.as_slice(), unhex(GCM_PT_15).as_slice());
}

#[test]
fn gcm_nist_test_case_16_aad_and_every_tampering_is_rejected() {
    let key: [u8; 32] = unhex_arr(GCM_KEY_15);
    let iv: [u8; 12] = unhex_arr(GCM_IV_15);
    let aad = unhex("feedfacedeadbeeffeedfacedeadbeefabaddad2");
    // Test case 16 is test case 15 cut to 60 bytes, with AAD.
    let expected_pt = &unhex(GCM_PT_15)[..60];
    let ct = unhex(GCM_CT_15)[..60].to_vec();
    let tag: [u8; 16] = unhex_arr("76fc6ece0f4e1768cddf8853bb2d551b");

    let pt = aes256_gcm_decrypt(&key, &iv, &aad, &ct, &tag).unwrap();
    assert_eq!(pt.as_slice(), expected_pt);

    let mut bad_tag = tag;
    bad_tag[15] ^= 0x01;
    assert!(aes256_gcm_decrypt(&key, &iv, &aad, &ct, &bad_tag).is_none());
    let mut bad_ct = ct.clone();
    bad_ct[0] ^= 0x80;
    assert!(aes256_gcm_decrypt(&key, &iv, &aad, &bad_ct, &tag).is_none());
    let mut bad_aad = aad.clone();
    bad_aad[19] ^= 0x04;
    assert!(aes256_gcm_decrypt(&key, &iv, &bad_aad, &ct, &tag).is_none());
    let mut bad_key = key;
    bad_key[31] ^= 0x01;
    assert!(aes256_gcm_decrypt(&bad_key, &iv, &aad, &ct, &tag).is_none());
    let mut bad_iv = iv;
    bad_iv[0] ^= 0x01;
    assert!(aes256_gcm_decrypt(&key, &bad_iv, &aad, &ct, &tag).is_none());
}
