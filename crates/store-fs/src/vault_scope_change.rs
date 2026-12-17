//! A data directory's scope changing under a running vault: `anclav doctor
//! --new-scope` here, or in another process while this one runs.

use std::sync::{Arc, PoisonError};

use anclav_app::{AdapterError, ProxyVault, SecretVault, ServerVault};
use anclav_domain::{ProfileSecrets, ProxyId, ProxySecrets, ServerId, ServerSecrets, VaultId};

use super::Vault;
use crate::layout::Layout;
use crate::opened_store::Store;
use crate::scope::{Scope, random_scope, read_id, scope_of, set_scope};

impl Vault {
    /// Gives the data directory items of its own (after a copy): the secrets of
    /// `keys`, `server_ids`, and `proxy_ids` are copied to a new scope, while
    /// the original's stay as they are.
    pub fn new_scope(
        &self,
        layout: &Layout,
        keys: &[VaultId],
        server_ids: &[ServerId],
        proxy_ids: &[ProxyId],
    ) -> Result<(), AdapterError> {
        if self.opener.files.is_some() {
            return Ok(());
        }
        let _held = self.hold_writes()?;
        let chosen = self.settings.load()?.secrets;
        let id = random_scope();
        let old = self.current()?;
        let fresh = if let Store::Keychain(local) = &*old {
            Store::Keychain(local.rekey(&id, || set_scope(layout.home(), &id))?)
        } else {
            let fresh = self.opener.open(&id, false, &chosen);
            for key in keys {
                SecretVault::set(&fresh, key, &SecretVault::get(&*old, key)?)?;
            }
            for server_id in server_ids {
                let secrets = ServerVault::get(&*old, server_id)?;
                if !secrets.is_empty() {
                    ServerVault::set(&fresh, server_id, &secrets)?;
                }
            }
            for proxy_id in proxy_ids {
                let secrets = ProxyVault::get(&*old, proxy_id)?;
                if !secrets.is_empty() {
                    ProxyVault::set(&fresh, proxy_id, &secrets)?;
                }
            }
            // Only now that the new items exist does the directory name them.
            set_scope(layout.home(), &id)?;
            fresh
        };
        // Only wipe Keychain's cached master key on `old`: Bitwarden shares
        // `self.opener.session` with `fresh`, so clearing it would lock `fresh`.
        if let Store::Keychain(local) = &*old {
            local.clear_cache();
        }
        *self.scope.write().unwrap_or_else(PoisonError::into_inner) = Scope::own(&id);
        let mut in_use = self.in_use.write().unwrap_or_else(PoisonError::into_inner);
        in_use.store = Some(Arc::new(fresh));
        *self.staged_key.write().unwrap_or_else(PoisonError::into_inner) = None;
        Ok(())
    }

    /// Follows a scope another process gave the data directory since this one
    /// opened it: the store in use is dropped and opened again for it, so its
    /// secrets keep reading (they are encrypted for, or named by, the new one).
    pub(super) fn follow_scope(&self) {
        if !self.follows_scope {
            return;
        }
        let Ok(Some(id)) = read_id(&self.opener.home) else {
            return;
        };
        if id == self.scope.read().unwrap_or_else(PoisonError::into_inner).id {
            return;
        }
        let Ok(now) = scope_of(&self.opener.home) else {
            return;
        };
        *self.scope.write().unwrap_or_else(PoisonError::into_inner) = now;
        let mut in_use = self.in_use.write().unwrap_or_else(PoisonError::into_inner);
        if let Some(prev) = in_use.store.take() {
            prev.clear_cache();
        }
        in_use.chosen = None;
        *self.staged_key.write().unwrap_or_else(PoisonError::into_inner) = None;
    }
}

impl Vault {
    /// `use_store` on the store in use, once more after following the scope
    /// when the store found it changed by another process meanwhile (it waited
    /// for the vault's lock while a new scope was committed): it never acts on
    /// the data directory under the scope it remembered.
    pub(super) fn on_store<T>(
        &self,
        use_store: impl Fn(&Store) -> Result<T, AdapterError>,
    ) -> Result<T, AdapterError> {
        match use_store(&*self.current()?) {
            Err(e) if e.is::<crate::local_vault::ScopeChanged>() => use_store(&*self.current()?),
            done => done,
        }
    }
}

impl SecretVault for Vault {
    fn get(&self, key: &VaultId) -> Result<ProfileSecrets, AdapterError> {
        self.on_store(|store| SecretVault::get(store, key))
    }
    fn set(&self, key: &VaultId, secrets: &ProfileSecrets) -> Result<(), AdapterError> {
        self.writing(|store| SecretVault::set(store, key, secrets))
    }
    fn keys(&self) -> Result<Vec<VaultId>, AdapterError> {
        self.on_store(SecretVault::keys)
    }
}

impl ServerVault for Vault {
    fn get(&self, id: &ServerId) -> Result<ServerSecrets, AdapterError> {
        self.on_store(|store| ServerVault::get(store, id))
    }
    fn set(&self, id: &ServerId, secrets: &ServerSecrets) -> Result<(), AdapterError> {
        self.writing(|store| ServerVault::set(store, id, secrets))
    }
}

impl ProxyVault for Vault {
    fn get(&self, id: &ProxyId) -> Result<ProxySecrets, AdapterError> {
        self.on_store(|store| ProxyVault::get(store, id))
    }
    fn set(&self, id: &ProxyId, secrets: &ProxySecrets) -> Result<(), AdapterError> {
        self.writing(|store| ProxyVault::set(store, id, secrets))
    }
}
