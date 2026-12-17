//! Linux master-key storage for `vault.enc`: `FreeDesktop` Secret Service
//! (`secret-tool` over D-Bus) when a desktop keyring session is active, with a
//! private `0o600` host-local fallback keyfile under `$XDG_CONFIG_HOME/anclav/keys`
//! (`~/.config/anclav/keys`) for headless CLI / SSH / minimal-WM sessions.

#[path = "linux_secret_tool.rs"]
mod secret_tool;

#[cfg(test)]
use std::fs;
use std::io;
#[cfg(test)]
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use anclav_app::AdapterError;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use zeroize::Zeroizing;

pub(crate) use self::secret_tool::available as secret_service_available;
#[cfg(test)]
use crate::keyfile::{KEY_FILE_MODE, resolve_key_dir};
use crate::keyfile::{
    decode_base64_master_key, default_key_dir, delete_keyfile, key_file_path, list_keyfile_accounts,
    read_keyfile, sanitize_account, write_keyfile,
};
use crate::local_vault::VAULT_KEY_SERVICE;
use crate::vault_crypto::{MasterKey, MasterKeyProvider};
use crate::vault_key_backend::KEYRING_MARK_SERVICE;

type PortResult<T> = Result<T, AdapterError>;

/// Human-readable label of the active Linux master-key backend for diagnostics.
#[must_use]
pub fn backend_label() -> &'static str {
    if secret_service_available() {
        "Linux Secret Service (secret-tool)"
    } else {
        "local keyfile (~/.config/anclav/keys)"
    }
}

/// Linux implementation of [`MasterKeyProvider`]: prefers Secret Service via
/// `secret-tool`, falling back cleanly to a `0o600` file outside `ANCLAV_HOME`.
#[derive(Debug, Clone)]
pub(crate) struct LinuxMasterKey {
    key_dir: Option<PathBuf>,
    use_secret_service: bool,
}

impl Default for LinuxMasterKey {
    fn default() -> Self {
        Self {
            key_dir: default_key_dir(),
            use_secret_service: true,
        }
    }
}

impl LinuxMasterKey {
    #[cfg(test)]
    fn file_only(key_dir: PathBuf) -> Self {
        Self {
            key_dir: Some(key_dir),
            use_secret_service: false,
        }
    }

    fn require_key_dir(&self) -> PortResult<&Path> {
        let Some(dir) = self.key_dir.as_deref() else {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "could not resolve an absolute master key directory",
            )
            .into());
        };
        if !dir.is_absolute() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "master key directory must be an absolute path",
            )
            .into());
        }
        Ok(dir)
    }
}

impl MasterKeyProvider for LinuxMasterKey {
    fn load(&self, account: &str) -> PortResult<Option<MasterKey>> {
        let account = sanitize_account(account)?;
        if self.use_secret_service
            && let Some(encoded) = secret_tool::lookup(VAULT_KEY_SERVICE, account)?
        {
            return decode_base64_master_key(&encoded).map(Some);
        }
        let dir = self.require_key_dir()?;
        let path = key_file_path(dir, VAULT_KEY_SERVICE, account)?;
        read_keyfile(&path)
    }

    fn store(&self, account: &str, key: &MasterKey) -> PortResult<()> {
        let account = sanitize_account(account)?;
        let encoded = Zeroizing::new(STANDARD.encode(&key[..]));
        if self.use_secret_service && secret_tool::store(VAULT_KEY_SERVICE, account, &encoded) {
            // Remove any stale fallback keyfile so Secret Service and disk never diverge.
            if let Ok(dir) = self.require_key_dir() {
                let _ = delete_keyfile(dir, VAULT_KEY_SERVICE, account);
            }
            return Ok(());
        }
        let dir = self.require_key_dir()?;
        let path = key_file_path(dir, VAULT_KEY_SERVICE, account)?;
        write_keyfile(dir, &path, &encoded)?;
        // Clear any stale Secret Service entry after writing to the keyfile backend.
        if self.use_secret_service {
            secret_tool::clear(VAULT_KEY_SERVICE, account);
        }
        Ok(())
    }

    fn delete(&self, account: &str) -> PortResult<()> {
        let account = sanitize_account(account)?;
        if self.use_secret_service {
            secret_tool::clear(VAULT_KEY_SERVICE, account);
        }
        let dir = self.require_key_dir()?;
        delete_keyfile(dir, VAULT_KEY_SERVICE, account)
    }
}

/// Strict `FreeDesktop` Secret Service provider used during explicit backend
/// migration so switching between Secret Service and local keyfile never falls
/// back to or deletes the keyfile by accident. A key it stores is noted beside
/// the key files ([`KEYRING_MARK_SERVICE`]), so a session that cannot reach the
/// keyring later refuses instead of making a second key.
#[derive(Debug)]
pub(crate) struct SecretServiceOnly {
    key_dir: Option<PathBuf>,
}

impl Default for SecretServiceOnly {
    fn default() -> Self {
        Self {
            key_dir: default_key_dir(),
        }
    }
}

/// What the note says (no secret).
const KEYRING_MARK_TEXT: &str = "the desktop keyring holds this key";

/// The key is in a keyring this session cannot reach (ssh, cron, no D-Bus).
const UNREACHABLE: &str = "the vault master key is kept in the desktop keyring (Secret Service), which this \
     session cannot reach: use anclav from the desktop session, or there move the key to a file \
     (`anclav secrets key-storage keyfile`) to use it from ssh or cron too";

impl SecretServiceOnly {
    /// The mark's file for `account`, when the key directory is known.
    fn mark(&self, account: &str) -> Option<(PathBuf, PathBuf)> {
        let dir = self.key_dir.clone()?;
        let path = key_file_path(&dir, KEYRING_MARK_SERVICE, account).ok()?;
        Some((dir, path))
    }
}

/// `Ok(None)` (nothing there) from a keyring that cannot be reached is only
/// believed when the keyring was never noted as holding the key.
fn unreachable_with_mark(reachable: bool, marked: bool) -> PortResult<()> {
    if !reachable && marked {
        return Err(UNREACHABLE.into());
    }
    Ok(())
}

impl MasterKeyProvider for SecretServiceOnly {
    fn load(&self, account: &str) -> PortResult<Option<MasterKey>> {
        let account = sanitize_account(account)?;
        let marked = self.mark(account).is_some_and(|(_, path)| path.is_file());
        unreachable_with_mark(secret_service_available(), marked)?;
        let found = secret_tool::lookup(VAULT_KEY_SERVICE, account)?
            .map(|encoded| decode_base64_master_key(&encoded))
            .transpose()?;
        // A key stored before the note existed (0.3.7) gets it now: best
        // effort, the key itself is read either way.
        if found.is_some()
            && !marked
            && let Some((dir, path)) = self.mark(account)
        {
            let _ = write_keyfile(&dir, &path, KEYRING_MARK_TEXT);
        }
        Ok(found)
    }

    fn store(&self, account: &str, key: &MasterKey) -> PortResult<()> {
        let account = sanitize_account(account)?;
        let encoded = Zeroizing::new(STANDARD.encode(&key[..]));
        if !secret_tool::store(VAULT_KEY_SERVICE, account, &encoded) {
            return Err("Linux Secret Service (secret-tool) is not available".into());
        }
        if let Some((dir, path)) = self.mark(account) {
            write_keyfile(&dir, &path, KEYRING_MARK_TEXT)?;
        }
        Ok(())
    }

    fn delete(&self, account: &str) -> PortResult<()> {
        let account = sanitize_account(account)?;
        secret_tool::clear(VAULT_KEY_SERVICE, account);
        if let Some(dir) = self.key_dir.as_deref() {
            delete_keyfile(dir, KEYRING_MARK_SERVICE, account)?;
        }
        Ok(())
    }
}

/// Lists stored account names under `service` across Secret Service and keyfiles.
#[allow(
    clippy::unnecessary_wraps,
    reason = "matches macOS keychain::accounts signature"
)]
pub(crate) fn accounts(service: &str) -> PortResult<Vec<String>> {
    let mut found = secret_tool::accounts(service);
    for acct in list_keyfile_accounts(service) {
        if !found.iter().any(|existing| existing == &acct) {
            found.push(acct);
        }
    }
    Ok(found)
}

/// Removes an item from Secret Service and keyfiles.
pub(crate) fn forget_item(service: &str, account: &str) -> PortResult<()> {
    secret_tool::clear(service, account);
    let Some(dir) = default_key_dir() else {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "could not resolve an absolute master key directory",
        )
        .into());
    };
    delete_keyfile(&dir, service, account)
}

#[cfg(test)]
#[path = "linux_keyring_tests.rs"]
mod tests;
