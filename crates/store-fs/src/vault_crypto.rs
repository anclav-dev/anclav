//! Wire format, AEAD encryption (`XChaCha20-Poly1305`), and atomic persistence
//! for the local secret vault (`vault.enc`).
//!
//! Layout:
//! `magic ("ANCLVLT1", 8B) || ver (1B = 1) || nonce (24B CSPRNG) || ciphertext`
//! with `aad = magic || ver || scope`.

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use anclav_app::AdapterError;
use anclav_domain::{ProfileSecrets, ProxySecrets, ServerId, ServerSecrets, VaultId};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use zeroize::Zeroizing;

use crate::json;
use crate::keyfile::KeyfileMasterKey;
use crate::store_settings::MasterKeyBackend;
use crate::vault_migrate::LegacySource;

/// Binary header magic (`8` bytes).
pub(crate) const VAULT_MAGIC: [u8; 8] = *b"ANCLVLT1";
/// Previous brand master-key Keychain service, read strictly read-only for seamless migration.
#[cfg(target_os = "macos")]
const LEGACY_VAULT_KEY_SERVICES: [&str; 1] = ["enclave.vault"];
/// Vault file format version (`1` byte).
pub(crate) const VAULT_VERSION: u8 = 1;
/// 256-bit Key Encryption Key length in bytes.
pub(crate) const MASTER_KEY_LEN: usize = 32;
/// `XChaCha20-Poly1305` nonce length in bytes.
pub(crate) const NONCE_LEN: usize = 24;
/// Poly1305 authentication tag length in bytes.
const TAG_LEN: usize = 16;
/// Random suffix size in bytes for temporary vault files.
const TEMP_NONCE_LEN: usize = 8;
/// Fixed header size: `magic (8) || ver (1) || nonce (24)`.
const HEADER_LEN: usize = VAULT_MAGIC.len() + 1 + NONCE_LEN;
const MIN_VAULT_BYTES: usize = HEADER_LEN + TAG_LEN;

/// 32-byte Key Encryption Key wiped from memory on drop.
pub(crate) type MasterKey = Zeroizing<[u8; MASTER_KEY_LEN]>;

/// Keychain account name for a data directory's master key.
pub(crate) fn master_account(scope: &str) -> String {
    format!("{scope}.master")
}

/// Generates a fresh 32-byte random master key from the OS CSPRNG.
pub(crate) fn generate_master_key() -> MasterKey {
    let mut key = Zeroizing::new([0u8; MASTER_KEY_LEN]);
    rand::rng().fill_bytes(&mut *key);
    key
}

/// Typed failures of the encrypted local vault (never contains secret values).
#[derive(Debug, Error)]
pub(crate) enum VaultError {
    #[error("local secret vault has an unexpected format")]
    Format,
    #[error("local secret vault could not be decrypted (wrong key, scope, or tampered file)")]
    Decrypt,
    #[error("local secret vault could not be encrypted")]
    Encrypt,
    #[error("the vault master key for vault.enc is missing")]
    MissingMasterKey,
    #[error("the vault master key of anclav is not valid")]
    InvalidMasterKey,
    #[error("local secret vault payload is not valid JSON")]
    Payload,
    #[error("local secret vault I/O failed: {0}")]
    Io(#[from] io::Error),
}

/// All profile, server and saved proxy secrets kept inside `vault.enc`.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct VaultBlob {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub profiles: BTreeMap<VaultId, ProfileSecrets>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub servers: BTreeMap<ServerId, ServerSecrets>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub proxies: BTreeMap<String, ProxySecrets>,
}

impl VaultBlob {
    pub(crate) fn is_empty(&self) -> bool {
        self.profiles.is_empty() && self.servers.is_empty() && self.proxies.is_empty()
    }
}

impl fmt::Debug for VaultBlob {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("VaultBlob")
            .field("profiles", &self.profiles.len())
            .field("servers", &self.servers.len())
            .field("proxies", &self.proxies.len())
            .finish()
    }
}

fn build_aad(magic: [u8; 8], scope: &str) -> Vec<u8> {
    let mut aad = Vec::with_capacity(magic.len() + 1 + scope.len());
    aad.extend_from_slice(&magic);
    aad.push(VAULT_VERSION);
    aad.extend_from_slice(scope.as_bytes());
    aad
}

/// Encrypts `blob` into `magic || ver || nonce || XChaCha20-Poly1305(json, aad)`.
pub(crate) fn encrypt_blob(key: &MasterKey, scope: &str, blob: &VaultBlob) -> Result<Vec<u8>, VaultError> {
    let plaintext = Zeroizing::new(serde_json::to_vec(blob).map_err(|_| VaultError::Payload)?);
    let mut nonce = [0u8; NONCE_LEN];
    rand::rng().fill_bytes(&mut nonce);
    let aad = build_aad(VAULT_MAGIC, scope);
    let key_bytes: &[u8; MASTER_KEY_LEN] = key;
    let cipher = XChaCha20Poly1305::new(key_bytes.into());
    let ciphertext = cipher
        .encrypt(
            &XNonce::from(nonce),
            Payload {
                msg: plaintext.as_slice(),
                aad: &aad,
            },
        )
        .map_err(|_| VaultError::Encrypt)?;
    let mut out = Vec::with_capacity(HEADER_LEN + ciphertext.len());
    out.extend_from_slice(&VAULT_MAGIC);
    out.push(VAULT_VERSION);
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&ciphertext);
    Ok(out)
}

/// Decrypts and authenticates `vault.enc` bytes bound to `scope`.
pub(crate) fn decrypt_blob(key: &MasterKey, scope: &str, bytes: &[u8]) -> Result<VaultBlob, VaultError> {
    if bytes.len() < MIN_VAULT_BYTES {
        return Err(VaultError::Format);
    }
    let magic: [u8; 8] = bytes[..VAULT_MAGIC.len()]
        .try_into()
        .map_err(|_| VaultError::Format)?;
    if magic != VAULT_MAGIC || bytes[VAULT_MAGIC.len()] != VAULT_VERSION {
        return Err(VaultError::Format);
    }
    let nonce_start = VAULT_MAGIC.len() + 1;
    let mut nonce = [0u8; NONCE_LEN];
    nonce.copy_from_slice(&bytes[nonce_start..HEADER_LEN]);
    let ciphertext = &bytes[HEADER_LEN..];
    let aad = build_aad(magic, scope);
    let key_bytes: &[u8; MASTER_KEY_LEN] = key;
    let cipher = XChaCha20Poly1305::new(key_bytes.into());
    let plaintext = Zeroizing::new(
        cipher
            .decrypt(
                &XNonce::from(nonce),
                Payload {
                    msg: ciphertext,
                    aad: &aad,
                },
            )
            .map_err(|_| VaultError::Decrypt)?,
    );
    serde_json::from_slice(&plaintext).map_err(|_| VaultError::Payload)
}

/// Backend storing the single 32-byte master key (Keychain or keyfile in production, mocked in tests).
pub(crate) trait MasterKeyProvider: fmt::Debug + Send + Sync {
    fn load(&self, account: &str) -> Result<Option<MasterKey>, AdapterError>;
    fn load_legacy(&self, _account: &str) -> Result<Option<MasterKey>, AdapterError> {
        Ok(None)
    }
    fn store(&self, account: &str, key: &MasterKey) -> Result<(), AdapterError>;
    fn delete(&self, account: &str) -> Result<(), AdapterError>;
}

pub(crate) fn decode_master_key(bytes: &[u8]) -> Result<MasterKey, AdapterError> {
    if bytes.len() != MASTER_KEY_LEN {
        return Err(Box::new(VaultError::InvalidMasterKey));
    }
    let mut key = Zeroizing::new([0u8; MASTER_KEY_LEN]);
    key.copy_from_slice(bytes);
    Ok(key)
}

/// No-op [`LegacySource`] used on Linux and whenever the local keyfile backend is
/// active so macOS Keychain is never touched during vault initialization.
#[derive(Debug, Default)]
pub(crate) struct NoopLegacySource;

impl LegacySource for NoopLegacySource {
    fn accounts(&self, _service: &'static str) -> Result<Vec<String>, AdapterError> {
        Ok(Vec::new())
    }

    fn read_profile(&self, _service: &'static str, _account: &str) -> Result<ProfileSecrets, AdapterError> {
        Ok(ProfileSecrets::default())
    }

    fn read_server(&self, _service: &'static str, _account: &str) -> Result<ServerSecrets, AdapterError> {
        Ok(ServerSecrets::default())
    }

    fn delete(&self, _service: &'static str, _account: &str) -> Result<(), AdapterError> {
        Ok(())
    }
}

/// macOS Keychain implementation of [`MasterKeyProvider`].
#[cfg(target_os = "macos")]
#[derive(Debug, Default)]
pub(crate) struct KeychainMasterKey;

#[cfg(target_os = "macos")]
impl MasterKeyProvider for KeychainMasterKey {
    fn load(&self, account: &str) -> Result<Option<MasterKey>, AdapterError> {
        let Some(bytes) = crate::vault::keychain::read_bytes(crate::local_vault::VAULT_KEY_SERVICE, account)?
        else {
            return Ok(None);
        };
        decode_master_key(&bytes).map(Some)
    }

    fn load_legacy(&self, account: &str) -> Result<Option<MasterKey>, AdapterError> {
        for service in LEGACY_VAULT_KEY_SERVICES {
            if let Some(bytes) = crate::vault::keychain::read_bytes(service, account)? {
                return decode_master_key(&bytes).map(Some);
            }
        }
        Ok(None)
    }

    fn store(&self, account: &str, key: &MasterKey) -> Result<(), AdapterError> {
        crate::vault::keychain::write_bytes(crate::local_vault::VAULT_KEY_SERVICE, account, &key[..])
    }

    fn delete(&self, account: &str) -> Result<(), AdapterError> {
        crate::vault::keychain::forget_item(crate::local_vault::VAULT_KEY_SERVICE, account)
    }
}

#[cfg(target_os = "macos")]
pub(crate) fn platform_backends() -> (Arc<dyn MasterKeyProvider>, Arc<dyn LegacySource>) {
    (
        Arc::new(KeychainMasterKey),
        Arc::new(crate::vault_migrate::KeychainLegacySource),
    )
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn platform_backends() -> (Arc<dyn MasterKeyProvider>, Arc<dyn LegacySource>) {
    (
        Arc::new(crate::linux_keyring::LinuxMasterKey::default()),
        Arc::new(NoopLegacySource),
    )
}

/// Selects the master-key provider and legacy migration source for a resolved
/// [`MasterKeyBackend`]. When `Keyfile` is selected, macOS Keychain is never touched.
pub(crate) fn local_backends(
    backend: MasterKeyBackend,
) -> (Arc<dyn MasterKeyProvider>, Arc<dyn LegacySource>) {
    if backend == MasterKeyBackend::Keyfile {
        return (Arc::new(KeyfileMasterKey::default()), Arc::new(NoopLegacySource));
    }
    #[cfg(not(target_os = "macos"))]
    if backend == MasterKeyBackend::Keychain {
        return (
            Arc::new(crate::linux_keyring::SecretServiceOnly),
            Arc::new(NoopLegacySource),
        );
    }
    platform_backends()
}

fn unique_temp(path: &Path) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let mut suffix = [0u8; TEMP_NONCE_LEN];
    rand::rng().fill_bytes(&mut suffix);
    let hex = u64::from_ne_bytes(suffix);
    path.with_extension(format!("enc.{}.{n}.{hex:016x}.tmp", std::process::id()))
}

/// Writes `bytes` to `path` with mode `0600`, backup exclusion, fsync, atomic
/// rename, and parent directory sync.
pub(crate) fn write_vault_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        json::private_dir(dir)?;
    }
    let tmp = unique_temp(path);
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(json::PRIVATE_FILE)
        .open(&tmp)?;
    let write_res = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    if let Err(e) = write_res {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    if let Err(e) = fs::set_permissions(&tmp, fs::Permissions::from_mode(json::PRIVATE_FILE)) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    // Mark before rename so `vault.enc` is excluded from Time Machine at all times.
    let _ = crate::backup::exclude(&tmp);
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    if let Some(dir) = path.parent() {
        fs::File::open(dir)?.sync_all()?;
    }
    Ok(())
}
