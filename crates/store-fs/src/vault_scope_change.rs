//! A data directory's scope changing under a running vault: `anclav doctor
//! --new-scope` here, or in another process while this one runs.

use std::fs::File;
use std::io;
use std::sync::{Arc, PoisonError};
#[cfg(test)]
use std::time::Duration;

use anclav_app::{AdapterError, ProxyVault, SecretVault, ServerVault};
use anclav_domain::{ProfileSecrets, ProxyId, ProxySecrets, ServerId, ServerSecrets, VaultId};

use super::{PortResult, SecretsBusy, Vault, no_scope_error};
use crate::json;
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
        *self.scope.write().unwrap_or_else(PoisonError::into_inner) = Some(Scope::own(&id));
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
        if self
            .scope
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .is_some_and(|s| s.id == id)
        {
            return;
        }
        let Ok(now) = scope_of(&self.opener.home) else {
            return;
        };
        *self.scope.write().unwrap_or_else(PoisonError::into_inner) = Some(now);
        let mut in_use = self.in_use.write().unwrap_or_else(PoisonError::into_inner);
        if let Some(prev) = in_use.store.take() {
            prev.clear_cache();
        }
        in_use.chosen = None;
        *self.staged_key.write().unwrap_or_else(PoisonError::into_inner) = None;
    }
}

impl Vault {
    /// Keeps every secret write out, in every process, until dropped: a move
    /// holds it.
    /// Refused when a newer anclav changed the data (a move or a re-keying
    /// would rewrite every secret in this version's types).
    pub fn hold_writes(&self) -> io::Result<File> {
        if self.scope_id().is_none() {
            return Err(io::Error::other(no_scope_error()));
        }
        let held = json::hold(&self.lock, false)?;
        crate::data_format::admit(&self.opener.home).map_err(io::Error::other)?;
        Ok(held)
    }

    /// Wipes all in-process cached master keys, Bitwarden session tokens, and
    /// staged-transfer keys without touching Keychain or disk (e.g. during Panic Lock All).
    pub fn clear_memory_caches(&self) {
        if let Some(store) = self
            .in_use
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .store
            .as_ref()
        {
            store.clear_cache();
        }
        self.opener.session.clear();
        *self.staged_key.write().unwrap_or_else(PoisonError::into_inner) = None;
    }

    /// A write, while no move runs (in any process), to the store in use after
    /// it; [`SecretsBusy`] when a move outlasts [`super::WRITE_WAIT`].
    fn writing<T>(&self, write: impl Fn(&Store) -> PortResult<T>) -> PortResult<T> {
        if self.scope_id().is_none() {
            return Err(no_scope_error());
        }
        let Some(_held) = json::hold_within(&self.lock, true, self.write_wait)? else {
            return Err(Box::new(SecretsBusy));
        };
        crate::data_format::admit(&self.opener.home)?;
        self.on_store(write)
    }

    /// The same vault with writes waiting at most `wait` for a move: for tests.
    #[cfg(test)]
    pub(crate) fn waiting_at_most(mut self, wait: Duration) -> Self {
        self.write_wait = wait;
        self
    }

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
