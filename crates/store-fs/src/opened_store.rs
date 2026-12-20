//! A secret store opened (ADR 0021): the Keychain (or, in tests, files), 1Password
//! or Bitwarden, as one type the vault keeps in use.

use std::path::PathBuf;
use std::sync::{Arc, PoisonError, RwLock};

use anclav_app::{
    AdapterError, ProxyVault, SecretStore, SecretVault, ServerVault, StoreKind, StoreState, StoreStatus,
};
use anclav_domain::{ProfileSecrets, ProxyId, ProxySecrets, ServerId, ServerSecrets, VaultId};

use crate::bitwarden::{Bitwarden, BwPlace, BwSession};
use crate::local_vault::LocalVault;
use crate::manager_program::ProgramDirs;
use crate::onepassword::OnePassword;
use crate::store_settings::SecretStoreSettings;
use crate::vault::FileVault;
use crate::vault_key_backend::resolve_master_key_backend;

type PortResult<T> = Result<T, AdapterError>;

/// One opened store.
#[derive(Debug)]
pub enum Store {
    Keychain(LocalVault),
    /// Stands in for the Keychain in tests.
    Files(FileVault),
    OnePassword(OnePassword),
    Bitwarden(Bitwarden),
}

impl Store {
    /// Wipes any in-process cached master key or Bitwarden session when cleared.
    pub(crate) fn clear_cache(&self) {
        match self {
            Self::Keychain(v) => v.clear_cache(),
            Self::Bitwarden(v) => v.clear_cache(),
            Self::Files(_) | Self::OnePassword(_) => {}
        }
    }
}

macro_rules! each {
    ($store:expr, $v:ident => $e:expr) => {
        match $store {
            Store::Keychain($v) => $e,
            Store::Files($v) => $e,
            Store::OnePassword($v) => $e,
            Store::Bitwarden($v) => $e,
        }
    };
}

impl SecretVault for Store {
    fn get(&self, key: &VaultId) -> PortResult<ProfileSecrets> {
        each!(self, v => SecretVault::get(v, key))
    }
    fn set(&self, key: &VaultId, secrets: &ProfileSecrets) -> PortResult<()> {
        each!(self, v => SecretVault::set(v, key, secrets))
    }
    fn keys(&self) -> PortResult<Vec<VaultId>> {
        each!(self, v => v.keys())
    }
}

impl ServerVault for Store {
    fn get(&self, id: &ServerId) -> PortResult<ServerSecrets> {
        each!(self, v => ServerVault::get(v, id))
    }
    fn set(&self, id: &ServerId, secrets: &ServerSecrets) -> PortResult<()> {
        each!(self, v => ServerVault::set(v, id, secrets))
    }
}

impl ProxyVault for Store {
    fn get(&self, id: &ProxyId) -> PortResult<ProxySecrets> {
        each!(self, v => ProxyVault::get(v, id))
    }
    fn set(&self, id: &ProxyId, secrets: &ProxySecrets) -> PortResult<()> {
        each!(self, v => ProxyVault::set(v, id, secrets))
    }
}

impl SecretStore for Store {
    fn kind(&self) -> StoreKind {
        match self {
            Self::Keychain(_) | Self::Files(_) => StoreKind::Keychain,
            Self::OnePassword(v) => v.kind(),
            Self::Bitwarden(v) => v.kind(),
        }
    }
    fn status(&self) -> StoreStatus {
        match self {
            Self::Keychain(_) | Self::Files(_) => StoreStatus {
                kind: StoreKind::Keychain,
                version: None,
                state: StoreState::Ready,
            },
            Self::OnePassword(v) => v.status(),
            Self::Bitwarden(v) => v.status(),
        }
    }
    fn unlock(&self, password: Option<&str>) -> PortResult<()> {
        match self {
            Self::Keychain(_) | Self::Files(_) => Ok(()),
            Self::OnePassword(v) => v.unlock(password),
            Self::Bitwarden(v) => v.unlock(password),
        }
    }
    fn place(&self) -> PortResult<String> {
        match self {
            Self::Keychain(v) => Ok(format!("keychain:{}", v.scope())),
            Self::Files(v) => Ok(format!("files:{}", v.dir().display())),
            Self::OnePassword(v) => v.place(),
            Self::Bitwarden(v) => v.place(),
        }
    }
    fn finish_move_out(&self) -> PortResult<()> {
        match self {
            Self::Keychain(v) => v.finish_move_out(),
            _ => Ok(()),
        }
    }
}

/// Explicit master-key provider override installed on [`Opener`], explicitly
/// tagging whether it is a mutable host-supplied [`crate::vault_crypto::RamMasterKey`]
/// (as opposed to a read-only `WslSocketMasterKey` or test mock).
#[derive(Debug, Clone)]
pub(crate) struct OverrideKey {
    pub(crate) provider: Arc<dyn crate::vault_crypto::MasterKeyProvider>,
    pub(crate) is_ram_key: bool,
}

/// What opens a store: the data directory (`vault.enc`), where files stand in
/// for the Keychain (test builds), where the managers' programs are, and this
/// run's Bitwarden session.
#[derive(Debug)]
pub struct Opener {
    pub home: PathBuf,
    pub files: Option<PathBuf>,
    pub dirs: ProgramDirs,
    pub session: BwSession,
    /// Optional explicit master-key provider overriding the OS keyring/keyfile
    /// (used for Windows DPAPI RAM-only keys in WSL2 and in unit tests).
    pub(crate) keys: RwLock<Option<OverrideKey>>,
}

impl Opener {
    /// The store `chosen` names for `scope`; `shared_scope`: the data directory
    /// is a copy that still shares the scope's items with its original.
    pub fn open(&self, scope: &str, shared_scope: bool, chosen: &SecretStoreSettings) -> Store {
        let scope = scope.to_owned();
        match chosen.kind {
            StoreKind::Keychain => {
                if let Some(ov) = self
                    .keys
                    .read()
                    .unwrap_or_else(PoisonError::into_inner)
                    .clone()
                {
                    return Store::Keychain(LocalVault::with_backends(
                        self.home.clone(),
                        scope,
                        shared_scope,
                        ov.provider,
                        Arc::new(crate::vault_crypto::NoopLegacySource),
                    ));
                }
                if let Some(dir) = &self.files {
                    Store::Files(FileVault::new(dir))
                } else {
                    let backend = resolve_master_key_backend(chosen.master_key_backend, &self.home, &scope);
                    Store::Keychain(LocalVault::open_local(
                        self.home.clone(),
                        scope,
                        shared_scope,
                        backend,
                    ))
                }
            }
            StoreKind::OnePassword => Store::OnePassword(OnePassword::new(
                scope,
                chosen.onepassword_vault.clone(),
                chosen.onepassword_account.clone(),
                self.dirs.clone(),
            )),
            StoreKind::Bitwarden => Store::Bitwarden(Bitwarden::new(
                scope,
                chosen.bitwarden_collection.clone().map_or_else(
                    || BwPlace::Folder(chosen.bitwarden_folder.clone()),
                    BwPlace::Collection,
                ),
                self.session.clone(),
                self.dirs.clone(),
            )),
        }
    }
}
