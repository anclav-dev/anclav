//! Local AEAD secret vault (`vault.enc`) encrypted with a single master key in
//! the macOS Keychain (`service = "anclav.vault"`, `account = "<scope>.master"`).
//!
//! Instead of one Keychain item per profile or server (which triggers repeated
//! macOS password prompts), Anclav keeps a single 32-byte Key Encryption Key
//! per data directory in Keychain, cached once per process, and stores all
//! profile and server secrets in `<ANCLAV_HOME>/vault.enc` encrypted with
//! `XChaCha20-Poly1305`. Legacy `enclave.vault` master keys
//! are read strictly read-only and copied into `anclav.vault` on first unlock.

use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError, RwLock};

use anclav_app::{AdapterError, ProxyVault, SecretVault, ServerVault};
use anclav_domain::{ProfileSecrets, ProxyId, ProxySecrets, ServerId, ServerSecrets, VaultId};

use crate::json;
use crate::store_settings::MasterKeyBackend;
pub(crate) use crate::vault_crypto::MasterKeyProvider;
use crate::vault_crypto::{
    MasterKey, VaultBlob, VaultError, decrypt_blob, encrypt_blob, generate_master_key, local_backends,
    master_account, write_vault_atomic,
};
use crate::vault_migrate::{self, LegacySource};

type PortResult<T> = Result<T, AdapterError>;

/// Encrypted local secret vault file inside `ANCLAV_HOME`.
pub const VAULT_FILE: &str = "vault.enc";
/// Keychain service holding the single 32-byte master key per data directory.
pub const VAULT_KEY_SERVICE: &str = "anclav.vault";
/// Exclusive lock in `ANCLAV_HOME` serializing `vault.enc` migration and writes across processes.
pub(crate) const VAULT_LOCK_FILE: &str = "vault.lock";

/// Restores `previous` vault bytes on rollback, or removes `vault_path` if none existed before.
fn rollback_vault(vault_path: &Path, previous: Option<&[u8]>) {
    let _ = previous.map_or_else(
        || fs::remove_file(vault_path),
        |old| write_vault_atomic(vault_path, old),
    );
}

/// Single-master-key local encrypted vault (`vault.enc`).
pub struct LocalVault {
    home: PathBuf,
    pub(crate) vault_path: PathBuf,
    pub(crate) lock_path: PathBuf,
    scope: String,
    /// `true` when this data directory was copied/restored and still shares its
    /// scope with the original: never delete shared Keychain items or master keys.
    shared_scope: bool,
    pub(crate) keys: Arc<dyn MasterKeyProvider>,
    legacy: Arc<dyn LegacySource>,
    cached_key: RwLock<Option<MasterKey>>,
    /// Serializes cold/retry Keychain loads (`vault.lock` -> `key_load_lock` -> `cached_key`).
    key_load_lock: Mutex<()>,
}

impl fmt::Debug for LocalVault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LocalVault")
            .field("vault_path", &self.vault_path)
            .field("scope", &self.scope)
            .field("shared_scope", &self.shared_scope)
            .field("key_cached", &self.cached_key.read().is_ok_and(|k| k.is_some()))
            .finish_non_exhaustive()
    }
}

impl LocalVault {
    /// Local encrypted vault (`vault.enc`) using the resolved master-key `backend`.
    pub fn open_local(home: PathBuf, scope: String, shared_scope: bool, backend: MasterKeyBackend) -> Self {
        let (keys, legacy) = local_backends(backend);
        Self::with_backends(home, scope, shared_scope, keys, legacy)
    }

    /// Production OS-keyring-backed local vault (`Keychain` on macOS, `Secret Service`/keyfile on Linux).
    pub fn keychain(home: PathBuf, scope: String, shared_scope: bool) -> Self {
        Self::open_local(home, scope, shared_scope, MasterKeyBackend::Keychain)
    }

    pub(crate) fn with_backends(
        home: PathBuf,
        scope: String,
        shared_scope: bool,
        keys: Arc<dyn MasterKeyProvider>,
        legacy: Arc<dyn LegacySource>,
    ) -> Self {
        let vault_path = home.join(VAULT_FILE);
        let lock_path = home.join(VAULT_LOCK_FILE);
        Self {
            home,
            vault_path,
            lock_path,
            scope,
            shared_scope,
            keys,
            legacy,
            cached_key: RwLock::new(None),
            key_load_lock: Mutex::new(()),
        }
    }

    pub(crate) fn scope(&self) -> &str {
        &self.scope
    }

    /// Returns this data directory's 32-byte master key (initializing `vault.enc`
    /// and its Keychain master key on first use), reusing the in-process cache.
    pub(crate) fn master_key(&self) -> PortResult<MasterKey> {
        if let Some(key) = self.read_cached_key() {
            return Ok(key);
        }
        let shared = json::hold(&self.lock_path, true)?;
        match fs::read(&self.vault_path) {
            Ok(bytes) => return Ok(self.decrypt_with_retry(&bytes, true)?.0),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
        drop(shared);
        let _excl = json::hold(&self.lock_path, false)?;
        Ok(self.read_or_migrate_locked()?.0)
    }

    /// Clears the in-process cached master key and reloads it from Keychain.
    pub(crate) fn reload_master_key(&self) -> PortResult<MasterKey> {
        self.clear_cache();
        self.master_key()
    }

    /// Wipes the cached master key from this process's memory.
    pub(crate) fn clear_cache(&self) {
        *self.cached_key.write().unwrap_or_else(PoisonError::into_inner) = None;
    }

    fn cache_key(&self, key: &MasterKey) {
        *self.cached_key.write().unwrap_or_else(PoisonError::into_inner) = Some(key.clone());
    }

    /// Loads the master key from `anclav.vault` (falling back read-only to legacy
    /// `enclave.vault`) and verifies decryption before copying
    /// a legacy key into `anclav.vault`.
    fn load_and_decrypt_fresh(&self, bytes: &[u8], copy_legacy: bool) -> PortResult<(MasterKey, VaultBlob)> {
        let account = master_account(&self.scope);
        if let Some(fresh) = self.keys.load(&account)? {
            let blob = decrypt_blob(&fresh, &self.scope, bytes)?;
            return Ok((fresh, blob));
        }
        let legacy_key = self
            .keys
            .load_legacy(&account)?
            .ok_or_else(|| Box::new(VaultError::MissingMasterKey) as AdapterError)?;
        let blob = decrypt_blob(&legacy_key, &self.scope, bytes)?;
        if copy_legacy {
            self.keys.store(&account, &legacy_key)?;
        }
        Ok((legacy_key, blob))
    }

    fn read_cached_key(&self) -> Option<MasterKey> {
        self.cached_key
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn try_decrypt(&self, key: &MasterKey, bytes: &[u8]) -> PortResult<Option<VaultBlob>> {
        match decrypt_blob(key, &self.scope, bytes) {
            Ok(blob) => Ok(Some(blob)),
            Err(VaultError::Decrypt) => Ok(None),
            Err(e) => Err(Box::new(e)),
        }
    }

    /// Decrypts `bytes` with the cached master key if present; on a cache miss
    /// or decryption mismatch, serializes the Keychain reload and double-checks the cache.
    fn decrypt_with_retry(&self, bytes: &[u8], copy_legacy: bool) -> PortResult<(MasterKey, VaultBlob)> {
        let tried = self.read_cached_key();
        if let Some(ref key) = tried
            && let Some(blob) = self.try_decrypt(key, bytes)?
        {
            return Ok((key.clone(), blob));
        }
        let _load = self.key_load_lock.lock().unwrap_or_else(PoisonError::into_inner);
        let current = self.read_cached_key();
        if let Some(key) = current.as_ref()
            && tried.as_ref() != Some(key)
            && let Some(blob) = self.try_decrypt(key, bytes)?
        {
            return Ok((key.clone(), blob));
        }
        if current.is_some() {
            self.clear_cache();
        }
        let (fresh, blob) = self.load_and_decrypt_fresh(bytes, copy_legacy)?;
        self.cache_key(&fresh);
        Ok((fresh, blob))
    }

    fn read_or_migrate_locked(&self) -> PortResult<(MasterKey, VaultBlob)> {
        match fs::read(&self.vault_path) {
            Ok(bytes) => self.decrypt_with_retry(&bytes, true),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                let (key, blob) = vault_migrate::migrate_or_init(
                    &self.vault_path,
                    &self.scope,
                    self.keys.as_ref(),
                    self.legacy.as_ref(),
                    !self.shared_scope,
                )?;
                self.cache_key(&key);
                Ok((key, blob))
            }
            Err(e) => Err(e.into()),
        }
    }

    fn read_blob(&self) -> PortResult<VaultBlob> {
        let shared = json::hold(&self.lock_path, true)?;
        match fs::read(&self.vault_path) {
            Ok(bytes) => return Ok(self.decrypt_with_retry(&bytes, true)?.1),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
        drop(shared);
        let _excl = json::hold(&self.lock_path, false)?;
        Ok(self.read_or_migrate_locked()?.1)
    }

    fn mutate_blob(&self, mutate: impl FnOnce(&mut VaultBlob) -> bool) -> PortResult<()> {
        let _excl = json::hold(&self.lock_path, false)?;
        let (key, mut blob) = self.read_or_migrate_locked()?;
        if !mutate(&mut blob) {
            return Ok(());
        }
        let encoded = encrypt_blob(&key, &self.scope, &blob)?;
        write_vault_atomic(&self.vault_path, &encoded)?;
        Ok(())
    }

    /// Removes `vault.enc` (once verified empty) and clears the cache; deletes the
    /// Keychain master key only when this directory owns its scope (`!shared_scope`).
    pub(crate) fn finish_move_out(&self) -> PortResult<()> {
        let _excl = json::hold(&self.lock_path, false)?;
        match fs::read(&self.vault_path) {
            Ok(bytes) => {
                let (_, blob) = self.decrypt_with_retry(&bytes, false)?;
                if !blob.is_empty() {
                    return Ok(());
                }
                if let Err(e) = fs::remove_file(&self.vault_path)
                    && e.kind() != io::ErrorKind::NotFound
                {
                    return Err(e.into());
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
        if !self.shared_scope {
            self.keys.delete(&master_account(&self.scope))?;
        }
        self.clear_cache();
        Ok(())
    }

    /// Re-encrypts `vault.enc` under `new_scope` with a fresh master key without
    /// modifying or deleting any legacy items or master key belonging to the
    /// original scope.
    pub(crate) fn rekey(
        &self,
        new_scope: &str,
        commit_scope: impl FnOnce() -> io::Result<()>,
    ) -> PortResult<Self> {
        let _excl = json::hold(&self.lock_path, false)?;
        let (previous, blob) = match fs::read(&self.vault_path) {
            Ok(bytes) => {
                let (_, blob) = self.decrypt_with_retry(&bytes, false)?;
                (Some(bytes), blob)
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                let (blob, _) = vault_migrate::read_legacy(&self.scope, self.legacy.as_ref())?;
                (None, blob)
            }
            Err(e) => return Err(e.into()),
        };
        let new_key = generate_master_key();
        let new_account = master_account(new_scope);
        self.keys.store(&new_account, &new_key)?;
        let encoded = match encrypt_blob(&new_key, new_scope, &blob) {
            Ok(bytes) => bytes,
            Err(e) => {
                let _ = self.keys.delete(&new_account);
                return Err(Box::new(e));
            }
        };
        if let Err(e) = write_vault_atomic(&self.vault_path, &encoded) {
            let _ = self.keys.delete(&new_account);
            return Err(e.into());
        }
        let verified = fs::read(&self.vault_path)
            .map_err(|e| Box::new(VaultError::Io(e)) as AdapterError)
            .and_then(|on_disk| {
                decrypt_blob(&new_key, new_scope, &on_disk).map_err(|e| Box::new(e) as AdapterError)
            });
        match verified {
            Ok(read_back) if read_back == blob => {}
            Ok(_) => {
                rollback_vault(&self.vault_path, previous.as_deref());
                let _ = self.keys.delete(&new_account);
                return Err(Box::new(VaultError::Decrypt));
            }
            Err(e) => {
                rollback_vault(&self.vault_path, previous.as_deref());
                let _ = self.keys.delete(&new_account);
                return Err(e);
            }
        }
        if let Err(e) = commit_scope() {
            rollback_vault(&self.vault_path, previous.as_deref());
            let _ = self.keys.delete(&new_account);
            return Err(e.into());
        }
        let fresh = Self::with_backends(
            self.home.clone(),
            new_scope.to_owned(),
            false,
            Arc::clone(&self.keys),
            Arc::clone(&self.legacy),
        );
        fresh.cache_key(&new_key);
        Ok(fresh)
    }
}

impl SecretVault for LocalVault {
    fn get(&self, key: &VaultId) -> PortResult<ProfileSecrets> {
        Ok(self.read_blob()?.profiles.remove(key).unwrap_or_default())
    }

    fn set(&self, key: &VaultId, secrets: &ProfileSecrets) -> PortResult<()> {
        self.mutate_blob(|blob| {
            if secrets.is_empty() {
                blob.profiles.remove(key).is_some()
            } else {
                blob.profiles.insert(key.clone(), secrets.clone());
                true
            }
        })
    }

    fn keys(&self) -> PortResult<Vec<VaultId>> {
        Ok(self.read_blob()?.profiles.into_keys().collect())
    }
}

impl ServerVault for LocalVault {
    fn get(&self, id: &ServerId) -> PortResult<ServerSecrets> {
        Ok(self.read_blob()?.servers.remove(id).unwrap_or_default())
    }

    fn set(&self, id: &ServerId, secrets: &ServerSecrets) -> PortResult<()> {
        self.mutate_blob(|blob| {
            if secrets.is_empty() {
                blob.servers.remove(id).is_some()
            } else {
                blob.servers.insert(id.clone(), secrets.clone());
                true
            }
        })
    }
}

impl ProxyVault for LocalVault {
    fn get(&self, id: &ProxyId) -> PortResult<ProxySecrets> {
        Ok(self.read_blob()?.proxies.remove(id.as_str()).unwrap_or_default())
    }

    fn set(&self, id: &ProxyId, secrets: &ProxySecrets) -> PortResult<()> {
        self.mutate_blob(|blob| {
            if secrets.is_empty() {
                blob.proxies.remove(id.as_str()).is_some()
            } else {
                blob.proxies.insert(id.as_str().to_owned(), secrets.clone());
                true
            }
        })
    }
}

#[cfg(test)]
#[path = "local_vault_tests.rs"]
pub(crate) mod tests;
