//! `StagedTransferKeyProvider` implementation for [`Vault`].

use std::sync::PoisonError;

use super::{PortResult, Vault};
use crate::json;
#[cfg(not(target_os = "macos"))]
use crate::linux_keyring::LinuxMasterKey;
use crate::opened_store::Store;
use crate::staged_transfers_crypto::{
    StagedTransferKey, StagedTransferKeyProvider, load_or_create_file_master_key,
};
#[cfg(target_os = "macos")]
use crate::vault_crypto::KeychainMasterKey;
use crate::vault_crypto::{MasterKeyProvider, generate_master_key, master_account};

impl StagedTransferKeyProvider for Vault {
    fn staged_transfer_key(&self) -> PortResult<StagedTransferKey> {
        let scope = self.scope();
        if let Some(dir) = self.opener.files.as_deref() {
            let raw = load_or_create_file_master_key(dir)?;
            return StagedTransferKey::derive_from_master(&raw, &scope);
        }
        let store = self.current()?;
        match &*store {
            Store::Keychain(local) => local.staged_transfer_key(),
            Store::Files(files) => {
                let raw = load_or_create_file_master_key(files.dir())?;
                StagedTransferKey::derive_from_master(&raw, &scope)
            }
            Store::OnePassword(_) | Store::Bitwarden(_) => {
                if let Some((cached, key)) = self
                    .staged_key
                    .read()
                    .unwrap_or_else(PoisonError::into_inner)
                    .as_ref()
                    && cached == &scope
                {
                    return Ok(key.clone());
                }
                let _held = json::hold(&self.lock, false)?;
                let account = master_account(&scope);
                #[cfg(target_os = "macos")]
                let keychain = KeychainMasterKey;
                #[cfg(not(target_os = "macos"))]
                let keychain = LinuxMasterKey::default();
                // A key that cannot be read (as opposed to one that is not
                // there) is an error: never one made anew over it.
                let master = if let Some(existing) = keychain.load(&account)? {
                    existing
                } else if let Some(legacy) = keychain.load_legacy(&account)? {
                    keychain.store(&account, &legacy)?;
                    legacy
                } else {
                    let fresh = generate_master_key();
                    keychain.store(&account, &fresh)?;
                    fresh
                };
                let derived = StagedTransferKey::derive_from_master(&master, &scope)?;
                *self.staged_key.write().unwrap_or_else(PoisonError::into_inner) =
                    Some((scope, derived.clone()));
                Ok(derived)
            }
        }
    }

    fn reload_staged_transfer_key(&self) -> PortResult<Option<StagedTransferKey>> {
        *self.staged_key.write().unwrap_or_else(PoisonError::into_inner) = None;
        if self.opener.files.is_some() {
            return self.staged_transfer_key().map(Some);
        }
        let store = self.current()?;
        if let Store::Keychain(local) = &*store {
            return local.reload_staged_transfer_key();
        }
        drop(store);
        self.staged_transfer_key().map(Some)
    }
}
