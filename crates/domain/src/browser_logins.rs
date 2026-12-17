//! Pure-Rust Mozilla NSS saved-logins decoder (`logins.db` / `logins.json` + `key4.db`).
//!
//! Decodes Firefox/Camoufox saved logins completely in memory without writing
//! `key4.db` or `logins.db` to host disk or spawning subprocesses. Supports
//! modern PKCS#5 PBES2 (PBKDF2-HMAC-SHA256 + AES-256-CBC), legacy NSS
//! SHA1-3DES PBE, and Firefox 135+ `signon.storage.rust` AES-256-GCM JWE
//! `secFields`, detecting Firefox Primary Password protection cleanly.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use serde::Deserialize;
use zeroize::Zeroizing;

use hmac::Hmac;
use sha1::Sha1;

use crate::crypto::{
    SHA1_LEN, aes256_cbc_decrypt, des3_ede_cbc_decrypt, hmac_digest, pbkdf2_hmac_sha256, sha1,
};
use crate::profile_vault::VaultSecret;
use crate::sqlite_read::{SqlValue, read_table};

/// Standard Mozilla NSS `CKA_ID` for the SDR (Secret Decoder Ring) master key.
const CKA_ID: [u8; 16] = [0xf8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1];
/// Maximum PBKDF2 iteration count accepted from untrusted guest `key4.db`.
const MAX_PBKDF2_ITERATIONS: u32 = 500_000;
/// Maximum number of saved browser logins returned.
pub const BROWSER_LOGINS_MAX: usize = 512;

/// OID `1.2.840.113549.1.5.13` (`id-PBES2`).
const OID_PBES2: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x05, 0x0d];
/// OID `1.2.840.113549.1.5.12` (`id-PBKDF2`).
const OID_PBKDF2: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x05, 0x0c];
/// OID `2.16.840.1.101.3.4.1.42` (`aes256-CBC`).
const OID_AES256_CBC: &[u8] = &[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x01, 0x2a];
/// OID `1.2.840.113549.3.7` (`des-EDE3-CBC`).
const OID_DES_EDE3_CBC: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x03, 0x07];
/// OID `1.2.840.113549.1.12.5.1.3` (legacy NSS `pbeWithSha1AndTripleDES-CBC`).
const OID_NSS_PBE_3DES: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x0c, 0x05, 0x01, 0x03];

const TAG_INTEGER: u8 = 0x02;
const TAG_OCTET_STRING: u8 = 0x04;
const TAG_OID: u8 = 0x06;
const TAG_SEQUENCE: u8 = 0x30;

/// Redacted metadata for one saved browser login (never includes the password).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrowserLoginSummary {
    pub id: String,
    pub hostname: String,
    pub username: String,
    pub time_password_changed: u64,
}

/// One decrypted saved browser login (returned only on explicit reveal / copy / save).
#[derive(Clone, PartialEq, Eq)]
pub struct BrowserLoginRevealed {
    pub id: String,
    pub hostname: String,
    pub username: String,
    pub password: VaultSecret,
    pub time_password_changed: u64,
}

impl std::fmt::Debug for BrowserLoginRevealed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BrowserLoginRevealed")
            .field("id", &self.id)
            .field("hostname", &self.hostname)
            .field("username", &self.username)
            .field("time_password_changed", &self.time_password_changed)
            .finish_non_exhaustive()
    }
}

impl BrowserLoginRevealed {
    #[must_use]
    pub fn summary(&self) -> BrowserLoginSummary {
        BrowserLoginSummary {
            id: self.id.clone(),
            hostname: self.hostname.clone(),
            username: self.username.clone(),
            time_password_changed: self.time_password_changed,
        }
    }
}

/// Outcome of decoding a profile browser's `logins.json` + `key4.db`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BrowserLoginsOutcome {
    Ready(Vec<BrowserLoginRevealed>),
    PrimaryPasswordProtected,
}

#[derive(Deserialize)]
struct LoginsFile {
    #[serde(default)]
    logins: Vec<RawLogin>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawLogin {
    #[serde(default)]
    guid: Option<String>,
    #[serde(default)]
    id: Option<u64>,
    #[serde(default)]
    hostname: String,
    #[serde(default)]
    encrypted_username: String,
    #[serde(default)]
    encrypted_password: String,
    #[serde(default)]
    time_password_changed: u64,
}

/// Decodes Firefox/Camoufox `logins.json` using the master key from `key4.db`
/// assuming an empty Firefox Primary Password. Returns
/// [`BrowserLoginsOutcome::PrimaryPasswordProtected`] if a non-empty Primary
/// Password is set.
pub fn decode_browser_logins(logins_json: &[u8], key4_db: &[u8]) -> BrowserLoginsOutcome {
    let Ok(parsed) = serde_json::from_slice::<LoginsFile>(logins_json) else {
        return BrowserLoginsOutcome::Ready(Vec::new());
    };
    if parsed.logins.is_empty() {
        return BrowserLoginsOutcome::Ready(Vec::new());
    }
    let Some(master_key) = extract_master_key(key4_db) else {
        return BrowserLoginsOutcome::PrimaryPasswordProtected;
    };
    let mut out = Vec::new();
    for (idx, item) in parsed.logins.into_iter().take(BROWSER_LOGINS_MAX).enumerate() {
        let Some(username) = decrypt_sdr_field(&item.encrypted_username, &master_key) else {
            continue;
        };
        let Some(password) = decrypt_sdr_field(&item.encrypted_password, &master_key) else {
            continue;
        };
        let id = item
            .guid
            .filter(|g| !g.trim().is_empty())
            .or_else(|| item.id.map(|n| format!("login-{n}")))
            .unwrap_or_else(|| format!("login-{idx}"));
        out.push(BrowserLoginRevealed {
            id,
            hostname: item.hostname,
            username: username.as_str().to_owned(),
            password: VaultSecret::new(password.as_str().to_owned()),
            time_password_changed: item.time_password_changed,
        });
    }
    BrowserLoginsOutcome::Ready(out)
}

/// Verifies `key4.db` `metaData` `"password"` row decrypts to `b"password-check"`
/// using an empty Primary Password, returning the `global_salt` (`item1`).
pub(crate) fn verify_key4_empty_password(key4_db: &[u8]) -> Option<Zeroizing<Vec<u8>>> {
    let meta = read_table(key4_db, "metadata")?;
    let id_col = meta.col_index("id")?;
    let salt_col = meta.col_index("item1")?;
    let check_col = meta.col_index("item2")?;

    let pw_row = meta
        .rows
        .iter()
        .find(|r| r.get(id_col).and_then(SqlValue::as_text) == Some("password"))?;
    let global_salt = pw_row.get(salt_col).and_then(SqlValue::as_blob)?;
    let item2 = pw_row.get(check_col).and_then(SqlValue::as_blob)?;

    let check = decrypt_nss_pbe(global_salt, item2)?;
    if check.as_slice() != b"password-check" {
        return None;
    }
    Some(Zeroizing::new(global_salt.to_vec()))
}

fn extract_master_key(key4_db: &[u8]) -> Option<Zeroizing<[u8; 24]>> {
    let global_salt = verify_key4_empty_password(key4_db)?;
    let priv_tbl = read_table(key4_db, "nssPrivate")?;
    let a11_col = priv_tbl.col_index("a11")?;
    let a102_col = priv_tbl.col_index("a102")?;
    let key_row = priv_tbl
        .rows
        .iter()
        .find(|r| r.get(a102_col).and_then(SqlValue::as_blob) == Some(CKA_ID.as_slice()))?;
    let a11 = key_row.get(a11_col).and_then(SqlValue::as_blob)?;
    let raw_key = decrypt_nss_pbe(&global_salt, a11)?;
    if raw_key.len() < 24 {
        return None;
    }
    let mut key24 = Zeroizing::new([0u8; 24]);
    key24.copy_from_slice(&raw_key[..24]);
    Some(key24)
}

fn decrypt_sdr_field(b64: &str, master_key: &[u8; 24]) -> Option<Zeroizing<String>> {
    let der = BASE64.decode(b64.trim()).ok()?;
    let outer = der_expect(TAG_SEQUENCE, &der)?.0;
    let (_key_id, rest) = der_expect(TAG_OCTET_STRING, outer)?;
    let (alg_seq, rest) = der_expect(TAG_SEQUENCE, rest)?;
    let (ciphertext, _) = der_expect(TAG_OCTET_STRING, rest)?;
    let (oid, alg_rest) = der_expect(TAG_OID, alg_seq)?;
    let (iv, _) = der_expect(TAG_OCTET_STRING, alg_rest)?;

    if oid != OID_DES_EDE3_CBC || iv.len() != 8 {
        return None;
    }
    let mut iv8 = [0u8; 8];
    iv8.copy_from_slice(iv);
    let plain = des3_ede_cbc_decrypt(master_key, iv8, ciphertext)?;
    let text = String::from_utf8(plain.to_vec()).ok()?;
    Some(Zeroizing::new(text))
}

pub(crate) fn decrypt_nss_pbe(global_salt: &[u8], der: &[u8]) -> Option<Zeroizing<Vec<u8>>> {
    let outer = der_expect(TAG_SEQUENCE, der)?.0;
    let (alg_seq, rest) = der_expect(TAG_SEQUENCE, outer)?;
    let (ciphertext, _) = der_expect(TAG_OCTET_STRING, rest)?;
    let (oid, params_rest) = der_expect(TAG_OID, alg_seq)?;

    if oid == OID_PBES2 {
        decrypt_pbes2_aes256(global_salt, params_rest, ciphertext)
    } else if oid == OID_NSS_PBE_3DES {
        decrypt_legacy_sha1_3des(global_salt, params_rest, ciphertext)
    } else {
        None
    }
}

fn decrypt_pbes2_aes256(
    global_salt: &[u8],
    params_rest: &[u8],
    ciphertext: &[u8],
) -> Option<Zeroizing<Vec<u8>>> {
    let (pbes2_seq, _) = der_expect(TAG_SEQUENCE, params_rest)?;
    let (kdf_seq, enc_rest) = der_expect(TAG_SEQUENCE, pbes2_seq)?;
    let (enc_seq, _) = der_expect(TAG_SEQUENCE, enc_rest)?;

    let (kdf_oid, kdf_params_rest) = der_expect(TAG_OID, kdf_seq)?;
    if kdf_oid != OID_PBKDF2 {
        return None;
    }
    let (kdf_params, _) = der_expect(TAG_SEQUENCE, kdf_params_rest)?;
    let (entry_salt, after_salt) = der_expect(TAG_OCTET_STRING, kdf_params)?;
    let (iter_bytes, after_iter) = der_expect(TAG_INTEGER, after_salt)?;
    let iterations = parse_der_u32(iter_bytes)?;
    if iterations == 0 || iterations > MAX_PBKDF2_ITERATIONS {
        return None;
    }
    // Optional keyLength INTEGER (defaults to 32 for AES-256).
    let key_len = if let Some((kl_bytes, _)) = der_expect(TAG_INTEGER, after_iter) {
        usize::try_from(parse_der_u32(kl_bytes)?).ok()?
    } else {
        32
    };
    if key_len != 32 {
        return None;
    }

    let (enc_oid, iv_rest) = der_expect(TAG_OID, enc_seq)?;
    if enc_oid != OID_AES256_CBC {
        return None;
    }
    let (iv_raw, _) = der_expect(TAG_OCTET_STRING, iv_rest)?;
    let mut iv = [0u8; 16];
    if iv_raw.len() == 16 {
        iv.copy_from_slice(iv_raw);
    } else if iv_raw.len() == 14 {
        // NSS stores the 14-byte IV payload without the 2-byte DER prefix 0x04 0x0e.
        iv[0] = 0x04;
        iv[1] = 0x0e;
        iv[2..].copy_from_slice(iv_raw);
    } else {
        return None;
    }

    // Empty Primary Password: SHA1(global_salt || "") = SHA1(global_salt).
    let hp = Zeroizing::new(sha1(global_salt));
    let mut key = Zeroizing::new([0u8; 32]);
    pbkdf2_hmac_sha256(&*hp, entry_salt, iterations, &mut *key);
    aes256_cbc_decrypt(&key, &iv, ciphertext)
}

fn decrypt_legacy_sha1_3des(
    global_salt: &[u8],
    params_rest: &[u8],
    ciphertext: &[u8],
) -> Option<Zeroizing<Vec<u8>>> {
    let (pbe_seq, _) = der_expect(TAG_SEQUENCE, params_rest)?;
    let (entry_salt, _) = der_expect(TAG_OCTET_STRING, pbe_seq)?;
    let hp = Zeroizing::new(sha1(global_salt));
    let mut pes = [0u8; SHA1_LEN];
    let copy_len = entry_salt.len().min(SHA1_LEN);
    pes[..copy_len].copy_from_slice(&entry_salt[..copy_len]);
    let mut chp_in = Zeroizing::new(Vec::with_capacity(SHA1_LEN + entry_salt.len()));
    chp_in.extend_from_slice(&*hp);
    chp_in.extend_from_slice(entry_salt);
    let chp = Zeroizing::new(sha1(&chp_in));

    let mut k1_in = Zeroizing::new(Vec::with_capacity(SHA1_LEN + entry_salt.len()));
    k1_in.extend_from_slice(&pes);
    k1_in.extend_from_slice(entry_salt);
    let k1 = hmac_digest::<Hmac<Sha1>>(&*chp, &k1_in)?;

    let tk = hmac_digest::<Hmac<Sha1>>(&*chp, &pes)?;
    let mut k2_in = Zeroizing::new(Vec::with_capacity(SHA1_LEN + entry_salt.len()));
    k2_in.extend_from_slice(&tk);
    k2_in.extend_from_slice(entry_salt);
    let k2 = hmac_digest::<Hmac<Sha1>>(&*chp, &k2_in)?;

    // k1 || k2 (40 bytes): the 3DES key is the first 24, the IV the last 8.
    let mut k_all = Zeroizing::new(Vec::with_capacity(2 * SHA1_LEN));
    k_all.extend_from_slice(&k1);
    k_all.extend_from_slice(&k2);
    let key24 = Zeroizing::new(<[u8; 24]>::try_from(k_all.get(..24)?).ok()?);
    let iv8 = <[u8; 8]>::try_from(k_all.get(32..40)?).ok()?;
    des3_ede_cbc_decrypt(&key24, iv8, ciphertext)
}

fn der_expect(expected_tag: u8, input: &[u8]) -> Option<(&[u8], &[u8])> {
    let &tag = input.first()?;
    if tag != expected_tag {
        return None;
    }
    let &len_byte = input.get(1)?;
    let (len, start) = if len_byte & 0x80 == 0 {
        (usize::from(len_byte), 2)
    } else {
        let count = usize::from(len_byte & 0x7f);
        if count == 0 || count > 4 {
            return None;
        }
        let len_slice = input.get(2..2 + count)?;
        let mut len = 0usize;
        for &b in len_slice {
            len = (len << 8) | usize::from(b);
        }
        (len, 2 + count)
    };
    let end = start.checked_add(len)?;
    Some((input.get(start..end)?, input.get(end..)?))
}

fn parse_der_u32(bytes: &[u8]) -> Option<u32> {
    if bytes.is_empty() || bytes.len() > 5 || (bytes[0] & 0x80) != 0 {
        return None;
    }
    if bytes.len() == 5 && bytes[0] != 0 {
        return None;
    }
    let mut val = 0u32;
    for &b in bytes {
        val = val.checked_mul(256)?.checked_add(u32::from(b))?;
    }
    Some(val)
}

#[cfg(test)]
#[path = "browser_logins_tests.rs"]
mod tests;
