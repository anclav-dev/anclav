//! Local `vault.enc` master-key backend resolution and atomic migration between
//! local keyfiles (`~/.config/anclav/keys`) and OS keyrings (macOS Keychain /
//! Linux Secret Service).

use std::fs;
use std::io;
use std::path::Path;
use std::sync::Arc;

use anclav_app::{AdapterError, StoreKind};

use crate::json;
use crate::keyfile::KeyfileMasterKey;
use crate::local_vault::{VAULT_FILE, VAULT_KEY_SERVICE, VAULT_LOCK_FILE};
use crate::store_settings::{MasterKeyBackend, SecretStoreSettings};
use crate::vault_choice::Vault;
use crate::vault_crypto::{MasterKeyProvider, VaultError, decrypt_blob, master_account};

type PortResult<T> = Result<T, AdapterError>;

#[cfg(any(target_os = "macos", test))]
fn has_legacy_data(home: &Path) -> bool {
    if home.join("servers.json").exists() {
        return true;
    }
    fs::read_dir(home.join("profiles"))
        .ok()
        .and_then(|mut entries| entries.next())
        .is_some()
}

/// Whether a keyfile already holds `scope`'s master key: then it stays there,
/// whichever session (desktop, ssh, cron) opens the vault.
fn has_keyfile(key_dir: Option<&Path>, scope: &str) -> bool {
    key_dir
        .is_some_and(|dir| crate::keyfile::keyfile_exists_in(dir, VAULT_KEY_SERVICE, &master_account(scope)))
}

/// Beside the key files: a note (no secret) that `scope`'s master key is in
/// the desktop keyring, so a session that cannot reach the keyring (ssh, cron)
/// says so instead of making a second key in a file.
#[cfg(any(not(target_os = "macos"), test))]
pub(crate) const KEYRING_MARK_SERVICE: &str = "anclav.keyring-mark";

/// Whether the desktop keyring was noted as holding `scope`'s master key.
#[cfg(any(not(target_os = "macos"), test))]
pub(crate) fn has_keyring_mark(key_dir: Option<&Path>, scope: &str) -> bool {
    key_dir.is_some_and(|dir| {
        crate::keyfile::keyfile_exists_in(dir, KEYRING_MARK_SERVICE, &master_account(scope))
    })
}

#[cfg(any(target_os = "macos", test))]
pub(crate) fn resolve_macos_auto_in(key_dir: Option<&Path>, home: &Path, scope: &str) -> MasterKeyBackend {
    if has_keyfile(key_dir, scope) {
        return MasterKeyBackend::Keyfile;
    }
    if home.join(VAULT_FILE).exists() || has_legacy_data(home) {
        MasterKeyBackend::Keychain
    } else {
        MasterKeyBackend::Keyfile
    }
}

/// Linux `Auto`: an existing keyfile for `scope` first (a session without the
/// desktop keyring made it, or the person chose it); then the Secret Service
/// when it was noted as holding the key (even from a session that cannot reach
/// it: that is then an error, never a second key) or when this session reaches
/// one; else a keyfile. A key the other storage holds is still found,
/// read-only, when the chosen one has none (`WithFallback`).
#[cfg(any(not(target_os = "macos"), test))]
pub(crate) fn resolve_linux_auto_in(
    key_dir: Option<&Path>,
    scope: &str,
    secret_service: impl FnOnce() -> bool,
) -> MasterKeyBackend {
    if has_keyfile(key_dir, scope) {
        MasterKeyBackend::Keyfile
    } else if has_keyring_mark(key_dir, scope) || secret_service() {
        MasterKeyBackend::Keychain
    } else {
        MasterKeyBackend::Keyfile
    }
}

/// Resolves a configured [`MasterKeyBackend`] into a concrete backend
/// ([`MasterKeyBackend::Keyfile`] or [`MasterKeyBackend::Keychain`]; never `Auto`).
///
/// Under [`MasterKeyBackend::Auto`]:
/// - On macOS: uses `Keyfile` if a keyfile already exists for `scope`; else
///   keeps existing installs that already have `vault.enc` on `Keychain`; else
///   uses `Keyfile` for fresh installs (zero Keychain prompts from day 1).
/// - On Linux: uses `Keyfile` if a keyfile already exists for `scope`; else
///   `Keychain` (`FreeDesktop` Secret Service) when available; else `Keyfile`.
#[must_use]
pub fn resolve_master_key_backend(
    configured: MasterKeyBackend,
    home: &Path,
    scope: &str,
) -> MasterKeyBackend {
    match configured {
        MasterKeyBackend::Keyfile => MasterKeyBackend::Keyfile,
        MasterKeyBackend::Keychain => MasterKeyBackend::Keychain,
        MasterKeyBackend::Auto => {
            #[cfg(target_os = "macos")]
            {
                resolve_macos_auto_in(crate::keyfile::default_key_dir().as_deref(), home, scope)
            }
            #[cfg(not(target_os = "macos"))]
            {
                let _ = home;
                resolve_linux_auto_in(
                    crate::keyfile::default_key_dir().as_deref(),
                    scope,
                    crate::linux_keyring::secret_service_available,
                )
            }
        }
    }
}

fn provider_for(backend: MasterKeyBackend) -> Arc<dyn MasterKeyProvider> {
    match backend {
        MasterKeyBackend::Keyfile => Arc::new(KeyfileMasterKey::default()),
        MasterKeyBackend::Keychain | MasterKeyBackend::Auto => {
            #[cfg(target_os = "macos")]
            {
                Arc::new(crate::vault_crypto::KeychainMasterKey)
            }
            #[cfg(not(target_os = "macos"))]
            {
                Arc::new(crate::linux_keyring::SecretServiceOnly::default())
            }
        }
    }
}

/// Atomically migrates `vault.enc`'s master key from `source` to `target`:
///
/// 1. Reads the existing key from `source` (with legacy fallback).
/// 2. If `vault.enc` exists, verifies the key decrypts `vault.enc` before writing
///    anything to `target` or updating settings.
/// 3. Stores into `target` and reads back to verify exact byte equality.
/// 4. Commits `settings.json` via `commit_settings` (rolling back `target` on failure).
/// 5. Best-effort deletes the old key from `source` only when `delete_source` is `true`.
pub(crate) fn migrate_master_key(
    vault_path: &Path,
    scope: &str,
    source: &dyn MasterKeyProvider,
    target: &dyn MasterKeyProvider,
    delete_source: bool,
    commit_settings: impl FnOnce() -> PortResult<()>,
) -> PortResult<()> {
    let account = master_account(scope);
    let vault_bytes = match fs::read(vault_path) {
        Ok(bytes) => Some(bytes),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.into()),
    };

    let source_key = match source.load(&account)? {
        Some(key) => Some(key),
        None => source.load_legacy(&account)?,
    };

    let mut created_target = false;
    if let Some(ref key) = source_key {
        if let Some(bytes) = vault_bytes.as_deref() {
            decrypt_blob(key, scope, bytes)?;
        }
        let target_existed = target.load(&account).ok().flatten().is_some();
        target.store(&account, key)?;
        let read_back = target.load(&account)?;
        if read_back.as_ref() != Some(key) {
            if !target_existed && read_back.is_some() {
                let _ = target.delete(&account);
            }
            return Err("master key read-back verification failed in target backend".into());
        }
        created_target = !target_existed;
    } else if let Some(bytes) = vault_bytes.as_deref() {
        let target_key = target
            .load(&account)?
            .ok_or_else(|| Box::new(VaultError::MissingMasterKey) as AdapterError)?;
        decrypt_blob(&target_key, scope, bytes)?;
    }

    if let Err(err) = commit_settings() {
        if created_target {
            let _ = target.delete(&account);
        }
        return Err(err);
    }

    if source_key.is_some() && delete_source {
        let _ = source.delete(&account);
    }
    Ok(())
}

fn resolve_master_key_backend_without_scope(configured: MasterKeyBackend, home: &Path) -> MasterKeyBackend {
    match configured {
        MasterKeyBackend::Keyfile => MasterKeyBackend::Keyfile,
        MasterKeyBackend::Keychain => MasterKeyBackend::Keychain,
        MasterKeyBackend::Auto => {
            #[cfg(target_os = "macos")]
            {
                resolve_macos_auto_in(None, home, "")
            }
            #[cfg(not(target_os = "macos"))]
            {
                let _ = home;
                resolve_linux_auto_in(None, "", crate::linux_keyring::secret_service_available)
            }
        }
    }
}

impl Vault {
    /// Returns the concrete master-key backend currently active for `vault.enc`
    /// ([`MasterKeyBackend::Keyfile`] or [`MasterKeyBackend::Keychain`]; never `Auto`).
    #[must_use]
    pub fn active_master_key_backend(&self) -> MasterKeyBackend {
        let configured = self
            .settings
            .load()
            .map(|s| s.secrets.master_key_backend)
            .unwrap_or_default();
        let Some(scope) = self.scope_id() else {
            return resolve_master_key_backend_without_scope(configured, &self.opener.home);
        };
        resolve_master_key_backend(configured, &self.opener.home, &scope)
    }

    /// Human-readable label for the active local `vault.enc` master-key backend.
    #[must_use]
    pub fn local_backend_label(&self) -> &'static str {
        if self.has_ram_master_key() {
            return "Windows DPAPI (vault.enc)";
        }
        if self.opener.files.is_some() {
            return "file vault (test)";
        }
        if self.active_master_key_backend() == MasterKeyBackend::Keyfile {
            return "local keyfile (~/.config/anclav/keys)";
        }
        #[cfg(target_os = "macos")]
        {
            "macOS Keychain (vault.enc)"
        }
        #[cfg(not(target_os = "macos"))]
        {
            crate::linux_keyring::backend_label()
        }
    }

    /// Switches `vault.enc`'s master-key storage to `target` (`Keyfile` or `Keychain`),
    /// atomically migrating and verifying any existing master key first.
    pub fn set_master_key_backend(&self, target: MasterKeyBackend) -> PortResult<()> {
        if self.has_ram_master_key() {
            return Err("master key storage is managed by Windows DPAPI".into());
        }
        if target.is_auto() {
            return Err("master key storage target must be \"keyfile\" or \"keychain\"".into());
        }
        let _held = self.hold_writes()?;
        // The scope written on disk, not one remembered from before another
        // process committed a new one (`anclav doctor --new-scope`).
        self.current()?;
        let mut secrets = self.settings.load()?.secrets;
        if secrets.kind != StoreKind::Keychain {
            return Err("Master key storage only applies to the local encrypted vault".into());
        }
        let scope = self.scope_id().ok_or_else(crate::vault_choice::no_scope_error)?;
        let current = resolve_master_key_backend(secrets.master_key_backend, &self.opener.home, &scope);
        let commit = |updated: &SecretStoreSettings| -> PortResult<()> {
            let prev = self.current().ok();
            let next_store = Arc::new(
                self.try_open(updated)
                    .ok_or_else(crate::vault_choice::no_scope_error)?,
            );
            self.switch(updated, next_store)?;
            if let Some(old) = prev {
                old.clear_cache();
            }
            Ok(())
        };

        if self.opener.files.is_some() || current == target {
            secrets.master_key_backend = target;
            return commit(&secrets);
        }

        let _vault_lock = json::hold(&self.opener.home.join(VAULT_LOCK_FILE), false)?;
        let source_provider = provider_for(current);
        let target_provider = provider_for(target);
        let vault_path = self.opener.home.join(VAULT_FILE);
        secrets.master_key_backend = target;
        migrate_master_key(
            &vault_path,
            &scope,
            source_provider.as_ref(),
            target_provider.as_ref(),
            self.copied_from().is_none(),
            || commit(&secrets),
        )
    }
}

#[cfg(test)]
#[path = "vault_key_backend_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "vault_key_backend_auto_tests.rs"]
mod auto_tests;
