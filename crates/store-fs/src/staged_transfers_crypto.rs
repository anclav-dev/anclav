//! AEAD encryption (`XChaCha20-Poly1305`) and HKDF-SHA256 domain-separated key
//! derivation for staged browser session transfers (`pending-transfers/<id>.enc`).
//!
//! Wire format:
//! `magic ("ANCLTRN1", 8B) || version (1B = 1) || nonce (24B CSPRNG) || ciphertext`
//! with `aad = magic || version || transfer_id`.

use std::fmt;
use std::sync::Arc;

use anclav_app::AdapterError;
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use rand::RngCore;
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use crate::local_vault::LocalVault;

/// Binary magic prefix for encrypted staged transfer blobs (`8` bytes).
pub const STAGED_TRANSFER_MAGIC: [u8; 8] = *b"ANCLTRN1";
const STAGED_TRANSFER_VERSION: u8 = 1;
/// HKDF-SHA256 info label binding derived keys exclusively to staged transfers.
const STAGED_TRANSFER_HKDF_INFO: &[u8] = b"anclav-staged-transfer-v1";
const KEY_LEN: usize = 32;
const NONCE_LEN: usize = 24;
const TAG_LEN: usize = 16;
const HMAC_BLOCK_LEN: usize = 64;

/// Fixed binary header size: `magic (8) || version (1) || nonce (24)`.
pub(crate) const HEADER_LEN: usize = STAGED_TRANSFER_MAGIC.len() + 1 + NONCE_LEN;
/// Total per-file encryption overhead (`header + Poly1305 tag`).
pub(crate) const OVERHEAD_BYTES: usize = HEADER_LEN + TAG_LEN;

/// 256-bit `XChaCha20-Poly1305` key for staged transfers, wiped on drop.
#[derive(Clone)]
pub struct StagedTransferKey(Zeroizing<[u8; KEY_LEN]>);

impl fmt::Debug for StagedTransferKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("StagedTransferKey([redacted])")
    }
}

impl StagedTransferKey {
    /// Derives a domain-separated 256-bit staged-transfer key from `master_key`
    /// and `scope` using RFC 5869 HKDF-SHA256 (`info = "anclav-staged-transfer-v1"`).
    pub fn derive_from_master(master_key: &[u8; KEY_LEN], scope: &str) -> Self {
        let zero_salt = [0u8; KEY_LEN];
        let salt = if scope.is_empty() {
            &zero_salt[..]
        } else {
            scope.as_bytes()
        };
        let prk = Zeroizing::new(hmac_sha256(salt, master_key));
        let mut info_block = Vec::with_capacity(STAGED_TRANSFER_HKDF_INFO.len() + 1);
        info_block.extend_from_slice(STAGED_TRANSFER_HKDF_INFO);
        info_block.push(1);
        let okm = Zeroizing::new(hmac_sha256(&*prk, &info_block));
        Self(okm)
    }

    /// Constructs a key directly from raw 32-byte key material (for tests).
    pub fn from_bytes(bytes: [u8; KEY_LEN]) -> Self {
        Self(Zeroizing::new(bytes))
    }

    #[cfg(test)]
    pub(crate) fn as_bytes(&self) -> &[u8; KEY_LEN] {
        &self.0
    }
}

/// On-demand provider for the staged-transfer encryption key.
///
/// Only invoked when encrypting a staged transfer or decrypting an existing
/// `.enc` file so scanning an empty `pending-transfers/` directory at startup
/// never triggers an unnecessary Keychain read.
pub trait StagedTransferKeyProvider: fmt::Debug + Send + Sync {
    fn staged_transfer_key(&self) -> Result<StagedTransferKey, AdapterError>;

    /// Invalidates any in-process key cache and reloads a fresh key from the
    /// backing store. Returns `Ok(None)` when the provider has no reloadable cache.
    fn reload_staged_transfer_key(&self) -> Result<Option<StagedTransferKey>, AdapterError> {
        Ok(None)
    }
}

impl StagedTransferKeyProvider for StagedTransferKey {
    fn staged_transfer_key(&self) -> Result<StagedTransferKey, AdapterError> {
        Ok(self.clone())
    }
}

impl<T: StagedTransferKeyProvider + ?Sized> StagedTransferKeyProvider for Arc<T> {
    fn staged_transfer_key(&self) -> Result<StagedTransferKey, AdapterError> {
        (**self).staged_transfer_key()
    }

    fn reload_staged_transfer_key(&self) -> Result<Option<StagedTransferKey>, AdapterError> {
        (**self).reload_staged_transfer_key()
    }
}

impl StagedTransferKeyProvider for LocalVault {
    fn staged_transfer_key(&self) -> Result<StagedTransferKey, AdapterError> {
        let master = self.master_key()?;
        Ok(StagedTransferKey::derive_from_master(&master, self.scope()))
    }

    fn reload_staged_transfer_key(&self) -> Result<Option<StagedTransferKey>, AdapterError> {
        let master = self.reload_master_key()?;
        Ok(Some(StagedTransferKey::derive_from_master(&master, self.scope())))
    }
}

/// Best-effort overwrites a small regular file with zeros (refusing symlinks).
pub(crate) fn best_effort_zero_file(path: &std::path::Path, mut remaining: u64) {
    use std::fs::File;
    use std::io::Write;

    use rustix::fs::{Mode, OFlags, open as open_fd};

    const ZERO_SCRUB_CHUNK_BYTES: usize = 4096;

    let Ok(fd) = open_fd(path, OFlags::WRONLY | OFlags::NOFOLLOW, Mode::empty()) else {
        return;
    };
    let mut file = File::from(fd);
    let zeros = [0u8; ZERO_SCRUB_CHUNK_BYTES];
    while remaining > 0 {
        let step = usize::try_from(remaining.min(ZERO_SCRUB_CHUNK_BYTES as u64)).unwrap_or(0);
        if step == 0 || file.write_all(&zeros[..step]).is_err() {
            break;
        }
        remaining = remaining.saturating_sub(step as u64);
    }
    let _ = file.sync_all();
}

/// Returns `true` when `bytes` begins with [`STAGED_TRANSFER_MAGIC`].
pub(crate) fn has_magic(bytes: &[u8]) -> bool {
    bytes.starts_with(&STAGED_TRANSFER_MAGIC)
}

fn build_aad(transfer_id: &str) -> Vec<u8> {
    let mut aad = Vec::with_capacity(STAGED_TRANSFER_MAGIC.len() + 1 + transfer_id.len());
    aad.extend_from_slice(&STAGED_TRANSFER_MAGIC);
    aad.push(STAGED_TRANSFER_VERSION);
    aad.extend_from_slice(transfer_id.as_bytes());
    aad
}

/// Encrypts `plaintext` bound to `transfer_id` via AEAD AAD.
pub(crate) fn encrypt_transfer(
    key: &StagedTransferKey,
    transfer_id: &str,
    plaintext: &[u8],
) -> Result<Vec<u8>, ()> {
    let mut nonce = [0u8; NONCE_LEN];
    rand::rng().fill_bytes(&mut nonce);
    let aad = build_aad(transfer_id);
    let key_bytes: &[u8; KEY_LEN] = &key.0;
    let cipher = XChaCha20Poly1305::new(key_bytes.into());
    let ciphertext = cipher
        .encrypt(
            &XNonce::from(nonce),
            Payload {
                msg: plaintext,
                aad: &aad,
            },
        )
        .map_err(|_| ())?;
    let mut out = Vec::with_capacity(HEADER_LEN + ciphertext.len());
    out.extend_from_slice(&STAGED_TRANSFER_MAGIC);
    out.push(STAGED_TRANSFER_VERSION);
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&ciphertext);
    Ok(out)
}

/// Decrypts and authenticates an on-disk staged transfer blob bound to `transfer_id`.
pub(crate) fn decrypt_transfer(
    key: &StagedTransferKey,
    transfer_id: &str,
    bytes: &[u8],
) -> Result<Zeroizing<Vec<u8>>, ()> {
    if bytes.len() < OVERHEAD_BYTES {
        return Err(());
    }
    if bytes[..STAGED_TRANSFER_MAGIC.len()] != STAGED_TRANSFER_MAGIC
        || bytes[STAGED_TRANSFER_MAGIC.len()] != STAGED_TRANSFER_VERSION
    {
        return Err(());
    }
    let nonce_start = STAGED_TRANSFER_MAGIC.len() + 1;
    let mut nonce = [0u8; NONCE_LEN];
    nonce.copy_from_slice(&bytes[nonce_start..HEADER_LEN]);
    let ciphertext = &bytes[HEADER_LEN..];
    let aad = build_aad(transfer_id);
    let key_bytes: &[u8; KEY_LEN] = &key.0;
    let cipher = XChaCha20Poly1305::new(key_bytes.into());
    let plaintext = cipher
        .decrypt(
            &XNonce::from(nonce),
            Payload {
                msg: ciphertext,
                aad: &aad,
            },
        )
        .map_err(|_| ())?;
    Ok(Zeroizing::new(plaintext))
}

/// RFC 2104 HMAC-SHA256 with key padding wiped on drop.
fn hmac_sha256(key: &[u8], msg: &[u8]) -> [u8; KEY_LEN] {
    let mut block_key = Zeroizing::new([0u8; HMAC_BLOCK_LEN]);
    if key.len() > HMAC_BLOCK_LEN {
        let digest = Sha256::digest(key);
        block_key[..KEY_LEN].copy_from_slice(&digest);
    } else {
        block_key[..key.len()].copy_from_slice(key);
    }
    let mut ipad = Zeroizing::new([0x36u8; HMAC_BLOCK_LEN]);
    let mut opad = Zeroizing::new([0x5cu8; HMAC_BLOCK_LEN]);
    for i in 0..HMAC_BLOCK_LEN {
        ipad[i] ^= block_key[i];
        opad[i] ^= block_key[i];
    }
    let mut inner = Sha256::new();
    inner.update(*ipad);
    inner.update(msg);
    let inner_hash: Zeroizing<[u8; KEY_LEN]> = Zeroizing::new(inner.finalize().into());
    let mut outer = Sha256::new();
    outer.update(*opad);
    outer.update(*inner_hash);
    outer.finalize().into()
}

/// Loads or creates the 32-byte key file used only by test-build `FileVault` instances.
#[cfg(target_os = "macos")]
pub(crate) fn load_or_create_file_master_key(
    dir: &std::path::Path,
) -> std::io::Result<Zeroizing<[u8; KEY_LEN]>> {
    use std::fs::{self, File};
    use std::io::{self, Write};
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    use std::sync::atomic::{AtomicU64, Ordering};

    use rustix::fs::{Mode, OFlags, open as open_fd};

    use crate::json::{PRIVATE_DIR, PRIVATE_FILE};

    const FILE_KEY_NAME: &str = "staged-transfer.key";
    static FILE_KEY_SEQ: AtomicU64 = AtomicU64::new(0);

    let path = dir.join(FILE_KEY_NAME);
    if let Some(existing) = read_key_file(&path)? {
        return Ok(existing);
    }
    fs::DirBuilder::new()
        .recursive(true)
        .mode(PRIVATE_DIR)
        .create(dir)?;
    fs::set_permissions(dir, fs::Permissions::from_mode(PRIVATE_DIR))?;
    let mut fresh = Zeroizing::new([0u8; KEY_LEN]);
    rand::rng().fill_bytes(&mut *fresh);
    let seq = FILE_KEY_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = dir.join(format!(".staged-key-{}-{seq}.tmp", std::process::id()));
    let mode = Mode::RUSR | Mode::WUSR;
    let flags = OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW;
    let fd = open_fd(&tmp, flags, mode).map_err(io::Error::from)?;
    let mut file = File::from(fd);
    let write_res = (|| -> io::Result<()> {
        file.write_all(&*fresh)?;
        file.sync_all()?;
        file.set_permissions(fs::Permissions::from_mode(PRIVATE_FILE))?;
        Ok(())
    })();
    drop(file);
    if let Err(e) = write_res {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    match fs::hard_link(&tmp, &path) {
        Ok(()) => {
            let _ = fs::remove_file(&tmp);
            Ok(fresh)
        }
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            let _ = fs::remove_file(&tmp);
            read_key_file(&path)?.ok_or_else(|| io::Error::other("staged transfer key missing after race"))
        }
        Err(e) => {
            let _ = fs::remove_file(&tmp);
            Err(e)
        }
    }
}

#[cfg(target_os = "macos")]
fn read_key_file(path: &std::path::Path) -> std::io::Result<Option<Zeroizing<[u8; KEY_LEN]>>> {
    use std::fs::File;
    use std::io::{self, Read};

    use rustix::fs::{Mode, OFlags, open as open_fd};

    let fd = match open_fd(path, OFlags::RDONLY | OFlags::NOFOLLOW, Mode::empty()) {
        Ok(fd) => fd,
        Err(e) if e == rustix::io::Errno::NOENT => return Ok(None),
        Err(e) => return Err(io::Error::from(e)),
    };
    let mut file = File::from(fd);
    let mut buf = Zeroizing::new(Vec::with_capacity(KEY_LEN + 1));
    file.by_ref().take((KEY_LEN + 1) as u64).read_to_end(&mut buf)?;
    if buf.len() != KEY_LEN {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid staged transfer key file length",
        ));
    }
    let mut key = Zeroizing::new([0u8; KEY_LEN]);
    key.copy_from_slice(&buf);
    Ok(Some(key))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hkdf_derivation_is_deterministic_domain_separated_and_never_echoes_raw_key() {
        let master = [0x42u8; KEY_LEN];
        let k1 = StagedTransferKey::derive_from_master(&master, "scope-a");
        let k2 = StagedTransferKey::derive_from_master(&master, "scope-a");
        let k_other_scope = StagedTransferKey::derive_from_master(&master, "scope-b");
        assert_eq!(k1.as_bytes(), k2.as_bytes());
        assert_ne!(k1.as_bytes(), &master);
        assert_ne!(k1.as_bytes(), k_other_scope.as_bytes());
        assert_eq!(format!("{k1:?}"), "StagedTransferKey([redacted])");
    }

    #[test]
    fn hmac_sha256_matches_rfc_4231_vector() {
        use std::fmt::Write as _;

        let mac = hmac_sha256(b"Jefe", b"what do ya want for nothing?");
        let mut hex = String::with_capacity(mac.len() * 2);
        for b in mac {
            let _ = write!(&mut hex, "{b:02x}");
        }
        assert_eq!(
            hex,
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
    }
}
