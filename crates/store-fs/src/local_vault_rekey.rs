//! A data directory's own scope after a copy (`anclav doctor --new-scope`):
//! `vault.enc` re-encrypted under a new master key, bound to the new scope.
//!
//! The steps, in this order, so that a crash at any point leaves secrets that
//! can be read:
//! 1. the new key is stored under `<new>.master` and read back;
//! 2. the vault, re-encrypted, is written durably beside the old one as
//!    `vault.enc.next` and read back;
//! 3. the scope is committed (`vault-scope`, durably);
//! 4. `vault.enc.next` is renamed over `vault.enc`.
//!
//! Until 3 the old `vault.enc`, scope and key are untouched; from 3 on the
//! pending file decrypts under the committed scope. Whoever opens the vault next
//! settles a pending file left behind by authenticated decryption: it becomes
//! `vault.enc` when it is the committed scope's, and is removed when it cannot
//! be (its rekey never committed). The old scope's key is never touched: the
//! original data directory still uses it.

use std::fs;
use std::io;
use std::sync::Arc;

use super::{LocalVault, PortResult};
use crate::json;
use crate::vault_crypto::{
    MasterKey, VaultBlob, VaultError, decrypt_blob, encrypt_blob, generate_master_key, master_account,
    write_vault_atomic,
};
use crate::vault_migrate;

/// A `vault.enc.next` that is not a vault file, kept aside (not deleted) once
/// `vault.enc` is shown to be the scope's.
pub(crate) const DAMAGED_PENDING_FILE: &str = "vault.enc.next.damaged";

/// The data directory's scope changed (another process committed a new one)
/// since this vault was opened: follow it and ask again.
#[derive(Debug, thiserror::Error)]
#[error("the data directory's secret scope changed meanwhile: open its secrets again")]
pub(crate) struct ScopeChanged;

/// A `vault.enc.next` left by an unfinished re-keying that cannot be settled
/// now. Both it and `vault.enc` are kept: neither may be deleted by hand.
#[derive(Debug, thiserror::Error)]
#[error("vault.enc.next (left by an unfinished `anclav doctor --new-scope`) cannot be settled: {0}")]
pub(crate) struct PendingUndecided(&'static str);

/// Where this scope's key is not: both files stay until anclav runs where it is.
const KEY_ELSEWHERE: &str = "keep both it and vault.enc (do not delete either) and open anclav where this \
     scope's master key is kept (the desktop session, or the key storage it was made in)";

impl LocalVault {
    /// The master key stored for this scope, from wherever it can be read.
    fn stored_key(&self) -> PortResult<Option<MasterKey>> {
        let account = master_account(&self.scope);
        match self.keys.load(&account)? {
            Some(key) => Ok(Some(key)),
            None => self.keys.load_legacy(&account),
        }
    }

    /// Verifies that the scope written on disk (`vault-scope`), if present,
    /// still matches `self.scope`; returns [`ScopeChanged`] when another process
    /// committed a new scope meanwhile.
    pub(crate) fn ensure_scope_current(&self) -> PortResult<()> {
        if crate::scope::read_id(&self.home)?.is_some_and(|on_disk| on_disk != self.scope) {
            return Err(Box::new(ScopeChanged));
        }
        Ok(())
    }

    /// Settles a `vault.enc.next` left by a rekey that stopped part-way (the
    /// exclusive `vault.lock` is held), under the scope written on disk, never
    /// one this process remembers: a process that waited for the lock while
    /// another committed a new scope gets [`ScopeChanged`] and follows it,
    /// whether `vault.enc.next` is still present or already renamed to `vault.enc`.
    /// The pending file is removed only once this scope's key is shown to open
    /// `vault.enc` (then it cannot be this scope's live data); when that cannot
    /// be shown, both files stay and this is an error, never a new key.
    pub(crate) fn settle_pending_locked(&self) -> PortResult<()> {
        self.ensure_scope_current()?;
        let bytes = match fs::read(&self.pending_path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e.into()),
        };
        let Some(key) = self.stored_key()? else {
            return Err(Box::new(PendingUndecided(KEY_ELSEWHERE)));
        };
        match decrypt_blob(&key, &self.scope, &bytes) {
            Ok(_) => fs::rename(&self.pending_path, &self.vault_path)?,
            Err(VaultError::Decrypt) if self.opens_vault(&key)? => fs::remove_file(&self.pending_path)?,
            Err(VaultError::Decrypt) if !self.vault_path.exists() => {
                // Staged from the secrets kept item by item, which are still in
                // place: a copy that never committed.
                return Err(Box::new(PendingUndecided(
                    "it does not open with this scope's master key and there is no vault.enc, so it is an \
                     unfinished copy of the secrets kept item by item, which are still in place: move \
                     vault.enc.next out of the data folder (keep it) and run `anclav doctor --new-scope` again",
                )));
            }
            Err(VaultError::Decrypt) => return Err(Box::new(PendingUndecided(KEY_ELSEWHERE))),
            // Damaged from outside (a sync tool, a partial copy): kept aside
            // once vault.enc is shown to be this scope's, else named.
            Err(_) if self.opens_vault(&key)? => fs::rename(&self.pending_path, self.damaged_path())?,
            Err(e) => {
                return Err(Box::new(PendingUndecided(match e {
                    VaultError::Format => {
                        "it is damaged (not a vault file) and vault.enc does not open: keep both (do not delete \
                         either) and open anclav where this scope's master key is kept"
                    }
                    _ => {
                        "it is damaged (its content does not read) and vault.enc does not open: keep both (do not \
                         delete either) and open anclav where this scope's master key is kept"
                    }
                })));
            }
        }
        json::sync_dir(&self.home)?;
        Ok(())
    }

    /// Where a damaged `vault.enc.next` is kept aside.
    fn damaged_path(&self) -> std::path::PathBuf {
        self.home.join(DAMAGED_PENDING_FILE)
    }

    /// Whether `key` decrypts `vault.enc` under this scope.
    fn opens_vault(&self, key: &MasterKey) -> PortResult<bool> {
        match fs::read(&self.vault_path) {
            Ok(bytes) => Ok(decrypt_blob(key, &self.scope, &bytes).is_ok()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e.into()),
        }
    }

    /// Re-encrypts `vault.enc` under `new_scope` with a fresh master key;
    /// `commit_scope` makes `new_scope` the data directory's. Nothing of the
    /// original scope (its key, its legacy items) is modified or deleted.
    pub(crate) fn rekey(
        &self,
        new_scope: &str,
        commit_scope: impl FnOnce() -> io::Result<()>,
    ) -> PortResult<Self> {
        let _excl = json::hold(&self.lock_path, false)?;
        self.settle_pending_locked()?;
        let new_key = self.stage_rekey_locked(new_scope)?;
        if let Err(e) = commit_scope() {
            // The scope may have been written before the failure (its origin
            // file is written after it): what the file says decides.
            match crate::scope::read_id(&self.home) {
                Ok(Some(now)) if now == new_scope => self.promote_pending()?,
                Ok(_) => self.abandon_pending(new_scope),
                // Not decidable now: the next open settles it.
                Err(_) => {}
            }
            return Err(e.into());
        }
        self.promote_pending()?;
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

    /// Steps 1 and 2: the new key stored, the vault written as `vault.enc.next`,
    /// both read back. On failure neither is left behind.
    pub(super) fn stage_rekey_locked(&self, new_scope: &str) -> PortResult<MasterKey> {
        let blob = match fs::read(&self.vault_path) {
            Ok(bytes) => self.decrypt_with_retry(&bytes, false)?.1,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                vault_migrate::read_legacy(&self.scope, self.legacy.as_ref())?.0
            }
            Err(e) => return Err(e.into()),
        };
        let new_key = generate_master_key();
        let new_account = master_account(new_scope);
        self.keys.store(&new_account, &new_key)?;
        if let Err(e) = self.write_pending(&new_account, &new_key, new_scope, &blob) {
            self.abandon_pending(new_scope);
            return Err(e);
        }
        Ok(new_key)
    }

    fn write_pending(&self, account: &str, key: &MasterKey, scope: &str, blob: &VaultBlob) -> PortResult<()> {
        if self.keys.load(account)?.as_ref() != Some(key) {
            return Err("the new master key did not read back".into());
        }
        write_vault_atomic(&self.pending_path, &encrypt_blob(key, scope, blob)?)?;
        if decrypt_blob(key, scope, &fs::read(&self.pending_path)?)? != *blob {
            return Err(Box::new(VaultError::Decrypt));
        }
        Ok(())
    }

    /// Step 4: the committed scope's vault takes `vault.enc`'s name.
    fn promote_pending(&self) -> PortResult<()> {
        fs::rename(&self.pending_path, &self.vault_path)?;
        json::sync_dir(&self.home)?;
        Ok(())
    }

    /// A rekey that will not commit: its file goes, then its (unused) key.
    fn abandon_pending(&self, new_scope: &str) {
        let _ = fs::remove_file(&self.pending_path);
        let _ = json::sync_dir(&self.home);
        let _ = self.keys.delete(&master_account(new_scope));
    }
}

#[cfg(test)]
#[path = "local_vault_rekey_tests.rs"]
mod tests;
