//! Wire format, AEAD encryption (`XChaCha20-Poly1305`), and atomic persistence
//! for the local secret vault (`vault.enc`).
//!
//! Layout:
//! `magic ("ANCLVLT1", 8B) || ver (1B = 1) || nonce (24B CSPRNG) || ciphertext`
//! with `aad = magic || ver || scope`.

use std::collections::BTreeMap;
use std::fmt;
use std::io;
use std::path::Path;
use std::sync::{Arc, PoisonError, RwLock};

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

/// RAM-only [`MasterKeyProvider`] for host-unsealed master keys (e.g. Windows
/// DPAPI sent over the WSL2 bridge), zeroized on drop and never written to disk.
pub(crate) struct RamMasterKey {
    keys: RwLock<BTreeMap<String, MasterKey>>,
    default_key: RwLock<Option<MasterKey>>,
}

impl RamMasterKey {
    pub(crate) fn new(raw: [u8; MASTER_KEY_LEN]) -> Self {
        Self {
            keys: RwLock::new(BTreeMap::new()),
            default_key: RwLock::new(Some(Zeroizing::new(raw))),
        }
    }
}

impl fmt::Debug for RamMasterKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let accounts = self.keys.read().unwrap_or_else(PoisonError::into_inner).len();
        let default_set = self.default_key.read().unwrap_or_else(PoisonError::into_inner).is_some();
        f.debug_struct("RamMasterKey")
            .field("accounts", &accounts)
            .field("default_set", &default_set)
            .finish()
    }
}

impl MasterKeyProvider for RamMasterKey {
    fn load(&self, account: &str) -> Result<Option<MasterKey>, AdapterError> {
        if let Some(key) = self.keys.read().unwrap_or_else(PoisonError::into_inner).get(account) {
            return Ok(Some(key.clone()));
        }
        Ok(self.default_key.read().unwrap_or_else(PoisonError::into_inner).clone())
    }

    fn store(&self, account: &str, key: &MasterKey) -> Result<(), AdapterError> {
        self.keys.write().unwrap_or_else(PoisonError::into_inner).insert(account.to_owned(), key.clone());
        *self.default_key.write().unwrap_or_else(PoisonError::into_inner) = Some(key.clone());
        Ok(())
    }

    fn delete(&self, account: &str) -> Result<(), AdapterError> {
        self.keys.write().unwrap_or_else(PoisonError::into_inner).remove(account);
        if account.is_empty() {
            *self.default_key.write().unwrap_or_else(PoisonError::into_inner) = None;
        }
        Ok(())
    }
}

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

/// The master key where the settings keep it (`primary`, the only place it is
/// ever written or deleted), and, read only, where the other local storage may
/// still hold it (`other`): for a copy of the data directory made before its
/// original switched storage, or a session that sees one of them only (a Linux
/// login without the desktop keyring). Which key is the vault's is decided by
/// authenticated decryption, never by where it was found.
#[derive(Debug)]
pub(crate) struct WithFallback {
    pub(crate) primary: Arc<dyn MasterKeyProvider>,
    pub(crate) other: Arc<dyn MasterKeyProvider>,
}

impl MasterKeyProvider for WithFallback {
    fn load(&self, account: &str) -> Result<Option<MasterKey>, AdapterError> {
        self.primary.load(account)
    }

    /// The chosen storage's errors stand; the other storage is only where an
    /// earlier choice may have left the key, so reading it is best effort: a
    /// keyring that fails (a server with `secret-tool` but no keyring service)
    /// never stops a key-file vault, as it never did before the fallback.
    fn load_legacy(&self, account: &str) -> Result<Option<MasterKey>, AdapterError> {
        if let Some(key) = self.primary.load_legacy(account)? {
            return Ok(Some(key));
        }
        if let Ok(Some(key)) = self.other.load(account) {
            return Ok(Some(key));
        }
        Ok(self.other.load_legacy(account).ok().flatten())
    }

    fn store(&self, account: &str, key: &MasterKey) -> Result<(), AdapterError> {
        self.primary.store(account, key)
    }

    fn delete(&self, account: &str) -> Result<(), AdapterError> {
        self.primary.delete(account)
    }
}

/// The OS keyring's master-key provider (macOS Keychain, Linux Secret Service).
pub(crate) fn keyring_provider() -> Arc<dyn MasterKeyProvider> {
    #[cfg(target_os = "macos")]
    {
        Arc::new(KeychainMasterKey)
    }
    #[cfg(not(target_os = "macos"))]
    {
        Arc::new(crate::linux_keyring::SecretServiceOnly::default())
    }
}

/// Selects the master-key provider and legacy migration source for a resolved
/// [`MasterKeyBackend`]. The other storage is only read, and only when the
/// chosen one has no key (or not the vault's): a fresh install on the keyfile
/// asks the Keychain once whether it holds the key, which never prompts.
pub(crate) fn local_backends(
    backend: MasterKeyBackend,
) -> (Arc<dyn MasterKeyProvider>, Arc<dyn LegacySource>) {
    let keyfile: Arc<dyn MasterKeyProvider> = Arc::new(KeyfileMasterKey::default());
    if backend == MasterKeyBackend::Keyfile {
        let keys = WithFallback {
            primary: keyfile,
            other: keyring_provider(),
        };
        return (Arc::new(keys), Arc::new(NoopLegacySource));
    }
    let keys = WithFallback {
        primary: keyring_provider(),
        other: keyfile,
    };
    #[cfg(target_os = "macos")]
    let legacy: Arc<dyn LegacySource> = Arc::new(crate::vault_migrate::KeychainLegacySource);
    #[cfg(not(target_os = "macos"))]
    let legacy: Arc<dyn LegacySource> = Arc::new(NoopLegacySource);
    (Arc::new(keys), legacy)
}

/// Writes `bytes` to `path` durably (mode `0600`, `fsync`, atomic rename,
/// directory `fsync`), kept out of backups before it gets its name.
pub(crate) fn write_vault_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        json::private_dir(dir)?;
    }
    // Marked before the rename so `vault.enc` is excluded from Time Machine at all times.
    json::write_durable_with(path, bytes, |tmp| {
        let _ = crate::backup::exclude(tmp);
    })
}
