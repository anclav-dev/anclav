//! Pure-Rust decoder for Firefox 135+ / Camoufox 159 `signon.storage.rust`
//! `SQLite` `logins.db` + `key4.db` (`as-logins-key` AES-256-GCM JWE `secFields`).

use std::collections::BTreeSet;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::Deserialize;
use zeroize::Zeroizing;

use crate::browser_logins::{
    BROWSER_LOGINS_MAX, BrowserLoginRevealed, BrowserLoginsOutcome, decrypt_nss_pbe,
    verify_key4_empty_password,
};
use crate::nss_gcm::aes256_gcm_decrypt;
use crate::profile_vault::VaultSecret;
use crate::sqlite_read::{SqlTable, SqlValue, read_table};

/// `CKA_LABEL` (`a3` column in `key4.db` `nssPrivate`) for Mozilla's
/// `application-services` `NSSKeyManager::new("as-logins-key", ...)`.
const AS_LOGINS_KEY_LABEL: &[u8] = b"as-logins-key";
const AS_LOGINS_KEY_LABEL_STR: &str = "as-logins-key";
/// Base64url (no-pad) length of a 12-byte AES-GCM IV.
const JWE_IV_B64_LEN: usize = 16;
/// Base64url (no-pad) length of a 16-byte AES-GCM authentication tag.
const JWE_TAG_B64_LEN: usize = 22;
/// Maximum accepted JWE `secFields` ciphertext bytes (64 KiB).
const MAX_SEC_FIELDS_CIPHERTEXT_BYTES: usize = 64 * 1024;
/// Maximum accepted base64url JWE protected header bytes.
const MAX_JWE_HEADER_B64_BYTES: usize = 4 * 1024;
/// Maximum accepted base64url JWE ciphertext bytes for 64 KiB decoded payload.
const MAX_JWE_CIPHERTEXT_B64_BYTES: usize = (MAX_SEC_FIELDS_CIPHERTEXT_BYTES * 4).div_ceil(3) + 4;

struct RawDbLogin {
    guid: Option<String>,
    origin: String,
    time_password_changed: u64,
    sec_fields: String,
}

#[derive(Deserialize)]
struct JweHeader {
    alg: String,
    enc: String,
}

#[derive(Deserialize)]
struct SecureLoginFields {
    #[serde(default)]
    u: String,
    p: VaultSecret,
}

/// Decodes Firefox 135+ / Camoufox 159 `SQLite` `logins.db` using the 32-byte
/// `as-logins-key` from `key4.db` assuming an empty Primary Password.
///
/// Returns [`BrowserLoginsOutcome::PrimaryPasswordProtected`] if `key4.db`
/// `metaData` `"password"` verification fails with an empty Primary Password.
pub fn decode_browser_logins_db(logins_db: &[u8], key4_db: &[u8]) -> BrowserLoginsOutcome {
    let candidates = collect_db_candidates(logins_db);
    if candidates.is_empty() {
        return BrowserLoginsOutcome::Ready(Vec::new());
    }
    let Some(global_salt) = verify_key4_empty_password(key4_db) else {
        return BrowserLoginsOutcome::PrimaryPasswordProtected;
    };
    let Some(as_key) = extract_as_logins_key(key4_db, &global_salt) else {
        return BrowserLoginsOutcome::Ready(Vec::new());
    };

    let mut out = Vec::new();
    for (idx, item) in candidates.into_iter().enumerate() {
        if out.len() >= BROWSER_LOGINS_MAX {
            break;
        }
        let Some(fields) = decrypt_sec_fields(&item.sec_fields, &as_key) else {
            continue;
        };
        let id = item.guid.unwrap_or_else(|| format!("login-{idx}"));
        out.push(BrowserLoginRevealed {
            id,
            hostname: item.origin,
            username: fields.u,
            password: fields.p,
            time_password_changed: item.time_password_changed,
        });
    }
    BrowserLoginsOutcome::Ready(out)
}

fn collect_db_candidates(logins_db: &[u8]) -> Vec<RawDbLogin> {
    let mut seen_guids = BTreeSet::new();
    let mut out = Vec::new();

    if let Some(local) = read_table(logins_db, "loginsL") {
        collect_table_rows(&local, "is_deleted", &mut seen_guids, &mut out);
    }
    if let Some(mirror) = read_table(logins_db, "loginsM") {
        collect_table_rows(&mirror, "is_overridden", &mut seen_guids, &mut out);
    }
    out
}

fn collect_table_rows(
    table: &SqlTable,
    skip_flag_col: &str,
    seen_guids: &mut BTreeSet<String>,
    out: &mut Vec<RawDbLogin>,
) {
    let Some(origin_col) = table.col_index("origin") else {
        return;
    };
    let Some(sec_col) = table.col_index("secFields") else {
        return;
    };
    let guid_col = table.col_index("guid");
    let time_col = table.col_index("timePasswordChanged");
    let skip_col = table.col_index(skip_flag_col);

    for row in &table.rows {
        let guid = guid_col
            .and_then(|c| row.get(c))
            .and_then(SqlValue::as_text)
            .map(str::trim)
            .filter(|g| !g.is_empty())
            .map(str::to_owned);
        if let Some(ref g) = guid
            && !seen_guids.insert(g.clone())
        {
            continue;
        }
        let skipped = skip_col
            .and_then(|c| row.get(c))
            .and_then(SqlValue::as_i64)
            .unwrap_or(0)
            != 0;
        if skipped {
            continue;
        }
        let Some(origin) = row.get(origin_col).and_then(SqlValue::as_text) else {
            continue;
        };
        let Some(sec_fields) = row.get(sec_col).and_then(SqlValue::as_text) else {
            continue;
        };
        if sec_fields.trim().is_empty() {
            continue;
        }
        let time_password_changed = time_col
            .and_then(|c| row.get(c))
            .and_then(SqlValue::as_i64)
            .and_then(|n| u64::try_from(n).ok())
            .unwrap_or(0);
        out.push(RawDbLogin {
            guid,
            origin: origin.to_owned(),
            time_password_changed,
            sec_fields: sec_fields.to_owned(),
        });
    }
}

fn extract_as_logins_key(key4_db: &[u8], global_salt: &[u8]) -> Option<Zeroizing<[u8; 32]>> {
    let priv_tbl = read_table(key4_db, "nssPrivate")?;
    let a3_col = priv_tbl.col_index("a3")?;
    let a11_col = priv_tbl.col_index("a11")?;
    priv_tbl.rows.iter().find_map(|r| {
        let label_matches = matches!(
            r.get(a3_col),
            Some(SqlValue::Blob(b)) if b.as_slice() == AS_LOGINS_KEY_LABEL
        ) || matches!(
            r.get(a3_col),
            Some(SqlValue::Text(s)) if s.as_str() == AS_LOGINS_KEY_LABEL_STR
        );
        if !label_matches {
            return None;
        }
        let a11 = r.get(a11_col).and_then(SqlValue::as_blob)?;
        let raw_key = decrypt_nss_pbe(global_salt, a11)?;
        if raw_key.len() != 32 {
            return None;
        }
        let mut key32 = Zeroizing::new([0u8; 32]);
        key32.copy_from_slice(&raw_key);
        Some(key32)
    })
}

fn decrypt_sec_fields(sec_fields: &str, key: &[u8; 32]) -> Option<SecureLoginFields> {
    let mut parts = sec_fields.split('.');
    let protected_b64 = parts.next()?;
    let encrypted_key = parts.next()?;
    let iv_b64 = parts.next()?;
    let ciphertext_b64 = parts.next()?;
    let tag_b64 = parts.next()?;
    if parts.next().is_some() || !encrypted_key.is_empty() {
        return None;
    }
    if protected_b64.len() > MAX_JWE_HEADER_B64_BYTES
        || ciphertext_b64.len() > MAX_JWE_CIPHERTEXT_B64_BYTES
        || iv_b64.len() != JWE_IV_B64_LEN
        || tag_b64.len() != JWE_TAG_B64_LEN
    {
        return None;
    }

    let header_bytes = URL_SAFE_NO_PAD.decode(protected_b64.as_bytes()).ok()?;
    let header: JweHeader = serde_json::from_slice(&header_bytes).ok()?;
    if header.alg != "dir" || header.enc != "A256GCM" {
        return None;
    }

    let iv_vec = URL_SAFE_NO_PAD.decode(iv_b64.as_bytes()).ok()?;
    let iv: [u8; 12] = iv_vec.try_into().ok()?;
    let tag_vec = URL_SAFE_NO_PAD.decode(tag_b64.as_bytes()).ok()?;
    let tag: [u8; 16] = tag_vec.try_into().ok()?;
    let ciphertext = URL_SAFE_NO_PAD.decode(ciphertext_b64.as_bytes()).ok()?;
    if ciphertext.len() > MAX_SEC_FIELDS_CIPHERTEXT_BYTES {
        return None;
    }

    let plaintext = aes256_gcm_decrypt(key, &iv, protected_b64.as_bytes(), &ciphertext, &tag)?;
    serde_json::from_slice(&plaintext).ok()
}

#[cfg(test)]
#[path = "browser_logins_db_tests.rs"]
mod tests;
