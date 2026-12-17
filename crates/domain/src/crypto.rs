//! The ciphers, MACs and key derivations that TOTP (`totp.rs`) and the
//! Firefox/Camoufox saved-logins readers (`browser_logins*.rs`) need, taken
//! from `RustCrypto`: pure Rust (the guest agent builds without a C compiler),
//! constant-time AES and GHASH, the GCM tag compared in constant time, cipher
//! keys and plaintext buffers wiped on drop.
//!
//! One limit: `hmac 0.12`, `sha1 0.10` and `pbkdf2 0.12` (the digest 0.10 line
//! the rest of the tree uses) do not wipe their internal state when dropped, so
//! a keyed HMAC state (the TOTP secret's, NSS's derived keys') can stay in freed
//! memory; what they return is wiped. The digest 0.11 line wipes; move with it.
//!
//! What stays ours is only the shape NSS gives these calls: the ASN.1 around
//! them and the limits on what a guest-written `key4.db` may ask for.

use aes::Aes256;
use aes_gcm::aead::AeadInOut;
use aes_gcm::{Aes256Gcm, KeyInit as _};
use cbc::cipher::block_padding::Pkcs7;
use cbc::cipher::{BlockModeDecrypt, KeyIvInit};
use des::TdesEde3;
use hmac::Mac;
use hmac::digest::KeyInit;
use sha1::{Digest as _, Sha1};
use sha2::Sha256;
use zeroize::Zeroizing;

/// SHA-1 digest size in bytes.
pub(crate) const SHA1_LEN: usize = 20;
/// AES-256-GCM nonce (IV) size NSS writes: 96 bits.
pub(crate) const GCM_IV_LEN: usize = 12;
/// AES-256-GCM tag size NSS writes: 128 bits.
pub(crate) const GCM_TAG_LEN: usize = 16;
/// AES block size, and so the CBC IV size.
pub(crate) const AES_BLOCK_LEN: usize = 16;
/// DES block size, and so the 3DES-CBC IV size.
pub(crate) const DES_BLOCK_LEN: usize = 8;

/// FIPS 180-4 SHA-1 (NSS's password hashing and RFC 6238 TOTP only).
pub(crate) fn sha1(data: &[u8]) -> [u8; SHA1_LEN] {
    Sha1::digest(data).into()
}

/// RFC 2104 HMAC with the MAC `M` (`Hmac<Sha1>`, `Hmac<Sha256>`, ...).
///
/// HMAC takes a key of any length, so `None` never happens in practice; it is
/// the library's fallible constructor passed on instead of a panic.
pub(crate) fn hmac_digest<M: Mac + KeyInit>(key: &[u8], msg: &[u8]) -> Option<Zeroizing<Vec<u8>>> {
    let mut mac = <M as Mac>::new_from_slice(key).ok()?;
    mac.update(msg);
    Some(Zeroizing::new(mac.finalize().into_bytes().to_vec()))
}

/// RFC 8018 PBKDF2-HMAC-SHA256 into `out` (all of it).
pub(crate) fn pbkdf2_hmac_sha256(password: &[u8], salt: &[u8], iterations: u32, out: &mut [u8]) {
    if iterations == 0 || out.is_empty() {
        return;
    }
    pbkdf2::pbkdf2_hmac::<Sha256>(password, salt, iterations, out);
}

/// AES-256-CBC with PKCS#7 padding checked and removed; `None` when the length
/// is not whole blocks or the padding is wrong.
pub(crate) fn aes256_cbc_decrypt(
    key: &[u8; 32],
    iv: &[u8; AES_BLOCK_LEN],
    ciphertext: &[u8],
) -> Option<Zeroizing<Vec<u8>>> {
    let mode = cbc::Decryptor::<Aes256>::new_from_slices(key, iv).ok()?;
    cbc_decrypt(mode, ciphertext, AES_BLOCK_LEN)
}

/// 3DES-EDE-CBC (NSS's legacy key and field encryption) with PKCS#7 padding
/// checked and removed.
pub(crate) fn des3_ede_cbc_decrypt(
    key: &[u8; 24],
    iv: [u8; DES_BLOCK_LEN],
    ciphertext: &[u8],
) -> Option<Zeroizing<Vec<u8>>> {
    let mode = cbc::Decryptor::<TdesEde3>::new_from_slices(key, &iv).ok()?;
    cbc_decrypt(mode, ciphertext, DES_BLOCK_LEN)
}

/// Decrypts in a buffer that is wiped on drop, so no plaintext copy outlives it.
fn cbc_decrypt<M: BlockModeDecrypt>(
    mode: M,
    ciphertext: &[u8],
    block_len: usize,
) -> Option<Zeroizing<Vec<u8>>> {
    if ciphertext.is_empty() || !ciphertext.len().is_multiple_of(block_len) {
        return None;
    }
    let mut buf = Zeroizing::new(ciphertext.to_vec());
    let plain_len = mode.decrypt_padded::<Pkcs7>(&mut buf).ok()?.len();
    buf.truncate(plain_len);
    Some(buf)
}

/// AES-256-GCM (96-bit IV, 128-bit tag): the tag is checked before anything is
/// returned; `None` when it does not match.
pub(crate) fn aes256_gcm_decrypt(
    key: &[u8; 32],
    iv: &[u8; GCM_IV_LEN],
    aad: &[u8],
    ciphertext: &[u8],
    tag: &[u8; GCM_TAG_LEN],
) -> Option<Zeroizing<Vec<u8>>> {
    let cipher = Aes256Gcm::new_from_slice(key).ok()?;
    let mut buf = Zeroizing::new(ciphertext.to_vec());
    cipher
        .decrypt_inout_detached(&(*iv).into(), aad, buf.as_mut_slice().into(), &(*tag).into())
        .ok()?;
    Some(buf)
}

/// AES-256-CBC with PKCS#7 padding (test fixtures only).
#[cfg(test)]
pub(crate) fn aes256_cbc_encrypt(key: &[u8; 32], iv: &[u8; AES_BLOCK_LEN], plaintext: &[u8]) -> Vec<u8> {
    use cbc::cipher::BlockModeEncrypt as _;
    let mode = cbc::Encryptor::<Aes256>::new_from_slices(key, iv).unwrap();
    let mut buf = plaintext.to_vec();
    buf.resize(plaintext.len() + AES_BLOCK_LEN, 0);
    let len = mode
        .encrypt_padded::<Pkcs7>(&mut buf, plaintext.len())
        .unwrap()
        .len();
    buf.truncate(len);
    buf
}

/// 3DES-EDE-CBC with PKCS#7 padding (test fixtures only).
#[cfg(test)]
pub(crate) fn des3_ede_cbc_encrypt(key: &[u8; 24], iv: [u8; DES_BLOCK_LEN], plaintext: &[u8]) -> Vec<u8> {
    use cbc::cipher::BlockModeEncrypt as _;
    let mode = cbc::Encryptor::<TdesEde3>::new_from_slices(key, &iv).unwrap();
    let mut buf = plaintext.to_vec();
    buf.resize(plaintext.len() + DES_BLOCK_LEN, 0);
    let len = mode
        .encrypt_padded::<Pkcs7>(&mut buf, plaintext.len())
        .unwrap()
        .len();
    buf.truncate(len);
    buf
}

/// AES-256-GCM, returning the ciphertext and its tag (test fixtures only).
#[cfg(test)]
pub(crate) fn aes256_gcm_encrypt(
    key: &[u8; 32],
    iv: &[u8; GCM_IV_LEN],
    aad: &[u8],
    plaintext: &[u8],
) -> (Vec<u8>, [u8; GCM_TAG_LEN]) {
    let cipher = Aes256Gcm::new_from_slice(key).unwrap();
    let mut buf = plaintext.to_vec();
    let tag = cipher
        .encrypt_inout_detached(&(*iv).into(), aad, buf.as_mut_slice().into())
        .unwrap();
    (buf, tag.into())
}

#[cfg(test)]
#[path = "crypto_tests.rs"]
mod tests;
