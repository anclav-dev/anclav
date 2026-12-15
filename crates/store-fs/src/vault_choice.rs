//! Which store keeps the secrets (ADR 0021): the Keychain (the default),
//! 1Password or Bitwarden, as the person chose in settings. The app and the
//! command line follow each other: the choice is read again whenever
//! `settings.json` changed, and a lock both take (`secrets.lock`) keeps every
//! secret write out while a move runs, in whichever process. In test builds only
//! (debug, or the `test-hooks` feature `cargo xtask vm-test` builds with), files
//! under the data directory stand in for the Keychain when `ANCLAV_VAULT=file`,
//! so tests never touch the person's Keychain. A release build ignores it.

use std::fs::File;
use std::io;
use std::path::PathBuf;
use std::sync::{Arc, PoisonError, RwLock};
use std::time::SystemTime;

use anclav_app::{AdapterError, ProxyVault, SecretVault, ServerVault};
use anclav_domain::{ProfileSecrets, ProxyId, ProxySecrets, ServerId, ServerSecrets, VaultId};

use crate::bitwarden::BwSession;
use crate::json;
use crate::layout::Layout;
use crate::manager_program::ProgramDirs;
use crate::opened_store::{Opener, Store};
use crate::scope::{random_scope, scope_of, set_scope};
use crate::settings::FsSettings;
use crate::staged_transfers_crypto::StagedTransferKey;
#[cfg(target_os = "macos")]
use crate::store_settings::MasterKeyBackend;
use crate::store_settings::SecretStoreSettings;
#[cfg(target_os = "macos")]
use crate::vault::KeychainVault;

#[path = "vault_staged_key.rs"]
mod staged_key;

type PortResult<T> = Result<T, AdapterError>;

/// Held by each secret write (shared) and by a move (alone), across processes.
const LOCK_FILE: &str = "secrets.lock";
/// The scope of a test build's items (its data directory is its own).
const TEST_SCOPE: &str = "0000000000000000";

/// The store in use and the choice it was opened for; none while the settings
/// cannot be read (no secret is read or written then: the store is not known).
#[derive(Debug)]
struct InUse {
    store: Option<Arc<Store>>,
    chosen: Option<SecretStoreSettings>,
    /// When the settings were last written, as seen when this was opened.
    seen: Option<SystemTime>,
}

/// The store in use, and what opens the others.
#[derive(Debug)]
pub struct Vault {
    scope: String,
    /// Where the data directory was copied from (its items are shared).
    copied_from: Option<PathBuf>,
    pub(crate) opener: Opener,
    pub(crate) settings: FsSettings,
    lock: PathBuf,
    in_use: RwLock<InUse>,
    /// Cached key for staged transfers when an external manager (1Password/Bitwarden) is active.
    staged_key: RwLock<Option<(String, StagedTransferKey)>>,
}

/// In a test build, `ANCLAV_VAULT=file`: secrets in files, with a warning. A build
/// for people has no such switch at all (not even the variable's name).
#[cfg(any(debug_assertions, feature = "test-hooks"))]
fn test_files(layout: &Layout) -> Option<(PathBuf, String)> {
    const VAULT_ENV: &str = "ANCLAV_VAULT";
    (std::env::var(VAULT_ENV).ok()? == "file").then(|| {
        let warning = format!(
            "WARNING: {VAULT_ENV}=file keeps the exits' secrets in plain files under the data \
             directory; for tests only"
        );
        (files_of(layout), warning)
    })
}

#[cfg(not(any(debug_assertions, feature = "test-hooks")))]
fn test_files(_: &Layout) -> Option<(PathBuf, String)> {
    None
}

fn files_of(layout: &Layout) -> PathBuf {
    const FILE_VAULT_DIR: &str = "vault";
    layout.home().join(FILE_VAULT_DIR)
}

fn modified(settings: &FsSettings) -> Option<SystemTime> {
    std::fs::metadata(settings.path()).and_then(|m| m.modified()).ok()
}

impl Vault {
    /// The chosen store, and a warning to show (a test build keeping secrets in
    /// files, a copied data directory sharing its items).
    pub fn from_env(layout: &Layout) -> io::Result<(Self, Option<String>)> {
        let scope = scope_of(layout.home())?;
        if let Some((dir, warning)) = test_files(layout) {
            // A test build's data directory knows it was copied as any other does.
            let vault = Self::with(
                layout,
                TEST_SCOPE.into(),
                scope.copied_from,
                Some(dir),
                ProgramDirs::from_env(),
            );
            return Ok((vault, Some(warning)));
        }
        let warning = scope.copied_from.as_ref().map(|from| {
            format!(
                "WARNING: this data directory was copied (or restored) from {}: both share their \
                 secret store items, so removing a profile in one forgets its secrets for the \
                 other. `anclav doctor --new-scope` gives this one items of its own",
                from.display()
            )
        });
        let vault = Self::with(layout, scope.id, scope.copied_from, None, ProgramDirs::from_env());
        Ok((vault, warning))
    }

    /// Where this data directory was copied (or restored) from: then its
    /// secret store items are the original's too.
    pub fn copied_from(&self) -> Option<&std::path::Path> {
        self.copied_from.as_deref()
    }

    /// Files under `layout` for the Keychain, managers' programs looked for in
    /// `dirs` only: for tests.
    pub fn for_tests(layout: &Layout, dirs: ProgramDirs) -> Self {
        Self::with(layout, TEST_SCOPE.into(), None, Some(files_of(layout)), dirs)
    }

    #[cfg(test)]
    pub(crate) fn for_external_tests(layout: &Layout, scope: &str, dirs: ProgramDirs) -> Self {
        Self::with(layout, scope.to_owned(), None, None, dirs)
    }

    fn with(
        layout: &Layout,
        scope: String,
        copied_from: Option<PathBuf>,
        files: Option<PathBuf>,
        dirs: ProgramDirs,
    ) -> Self {
        let shared_scope = copied_from.is_some();
        let vault = Self {
            scope,
            copied_from,
            opener: Opener {
                home: layout.home().to_owned(),
                shared_scope,
                files,
                dirs,
                session: BwSession::default(),
            },
            settings: FsSettings::new(layout.clone()),
            lock: layout.home().join(LOCK_FILE),
            in_use: RwLock::new(InUse {
                store: None,
                chosen: None,
                seen: None,
            }),
            staged_key: RwLock::new(None),
        };
        vault.reload();
        vault
    }

    /// Reads the choice again; the store is reopened only when it changed.
    /// An unrelated `settings.json` edit clears cached Keychain/staged keys
    /// without wiping an active Bitwarden `BW_SESSION`.
    fn reload(&self) {
        let seen = modified(&self.settings);
        let chosen = self.settings.load().ok().and_then(|s| s.secrets.checked().ok());
        let mut in_use = self.in_use.write().unwrap_or_else(PoisonError::into_inner);
        if chosen != in_use.chosen {
            if let Some(prev) = in_use.store.as_ref() {
                prev.clear_cache();
            }
            *self.staged_key.write().unwrap_or_else(PoisonError::into_inner) = None;
            in_use.store = chosen.as_ref().map(|c| Arc::new(self.open(c)));
        } else if in_use.seen != seen {
            if let Some(prev) = in_use.store.as_ref()
                && let Store::Keychain(local) = &**prev
            {
                local.clear_cache();
            }
            *self.staged_key.write().unwrap_or_else(PoisonError::into_inner) = None;
        }
        in_use.chosen = chosen;
        in_use.seen = seen;
    }

    /// The data directory's part of its items' names.
    pub(crate) fn scope(&self) -> &str {
        &self.scope
    }

    /// The folder of files that stand in for the Keychain (a test build).
    pub(crate) fn files(&self) -> Option<&std::path::Path> {
        self.opener.files.as_deref()
    }

    /// The store `chosen` names, opened (not yet in use).
    pub fn open(&self, chosen: &SecretStoreSettings) -> Store {
        self.opener.open(&self.scope, chosen)
    }

    /// The store in use now, as the settings say (another process may have
    /// moved the secrets meanwhile).
    pub fn current(&self) -> PortResult<Arc<Store>> {
        let seen = modified(&self.settings);
        let changed = {
            let in_use = self.in_use.read().unwrap_or_else(PoisonError::into_inner);
            in_use.seen != seen || in_use.store.is_none()
        };
        if changed {
            self.reload();
        }
        self.in_use
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .store
            .clone()
            .ok_or_else(|| "settings.json cannot be read, so the secret store is not known".into())
    }

    /// Keeps every secret write out, in every process, until dropped: a move
    /// holds it.
    pub fn hold_writes(&self) -> io::Result<File> {
        json::hold(&self.lock, false)
    }

    /// `chosen` with what must be learnt before the secrets go there: the
    /// 1Password account signed in now, pinned.
    pub fn pinned(&self, mut chosen: SecretStoreSettings) -> PortResult<SecretStoreSettings> {
        if let (None, Store::OnePassword(op)) = (&chosen.onepassword_account, &self.open(&chosen)) {
            chosen.onepassword_account = Some(op.account_now()?);
        }
        Ok(chosen)
    }

    /// Makes `store` the one in use, `chosen` saved as the setting first.
    pub fn switch(&self, chosen: &SecretStoreSettings, store: Arc<Store>) -> PortResult<()> {
        self.settings.update(|s| s.secrets = chosen.clone())?;
        let mut in_use = self.in_use.write().unwrap_or_else(PoisonError::into_inner);
        in_use.store = Some(store);
        in_use.chosen = Some(chosen.clone());
        in_use.seen = modified(&self.settings);
        *self.staged_key.write().unwrap_or_else(PoisonError::into_inner) = None;
        Ok(())
    }

    /// Gives the data directory items of its own (after a copy): the secrets of
    /// `keys`, `server_ids`, and `proxy_ids` are copied to a new scope, while
    /// the original's stay as they are.
    pub fn new_scope(
        &mut self,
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
            let fresh = self.opener.open(&id, &chosen);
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
        self.scope = id;
        self.copied_from = None;
        self.opener.shared_scope = false;
        let mut in_use = self.in_use.write().unwrap_or_else(PoisonError::into_inner);
        in_use.store = Some(Arc::new(fresh));
        *self.staged_key.write().unwrap_or_else(PoisonError::into_inner) = None;
        Ok(())
    }

    /// Secrets an earlier version kept in the Keychain under the profile's id alone.
    pub fn unscoped(&self, profile_id: &str) -> Result<ProfileSecrets, AdapterError> {
        #[cfg(target_os = "macos")]
        {
            if self.opener.files.is_some() || self.active_master_key_backend() == MasterKeyBackend::Keyfile {
                return Ok(ProfileSecrets::default());
            }
            KeychainVault::new(self.scope.clone()).unscoped(profile_id)
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = profile_id;
            Ok(ProfileSecrets::default())
        }
    }

    pub fn forget_unscoped(&self, profile_id: &str) -> Result<(), AdapterError> {
        #[cfg(target_os = "macos")]
        {
            if self.opener.files.is_some() || self.active_master_key_backend() == MasterKeyBackend::Keyfile {
                return Ok(());
            }
            KeychainVault::new(self.scope.clone()).forget_unscoped(profile_id)
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = profile_id;
            Ok(())
        }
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

    /// A write, while no move runs (in any process), to the store in use after it.
    fn writing<T>(&self, write: impl FnOnce(&Store) -> PortResult<T>) -> PortResult<T> {
        let _held = json::hold(&self.lock, true)?;
        write(&*self.current()?)
    }
}

impl SecretVault for Vault {
    fn get(&self, key: &VaultId) -> PortResult<ProfileSecrets> {
        SecretVault::get(&*self.current()?, key)
    }
    fn set(&self, key: &VaultId, secrets: &ProfileSecrets) -> PortResult<()> {
        self.writing(|store| SecretVault::set(store, key, secrets))
    }
    fn keys(&self) -> PortResult<Vec<VaultId>> {
        self.current()?.keys()
    }
}

impl ServerVault for Vault {
    fn get(&self, id: &ServerId) -> PortResult<ServerSecrets> {
        ServerVault::get(&*self.current()?, id)
    }
    fn set(&self, id: &ServerId, secrets: &ServerSecrets) -> PortResult<()> {
        self.writing(|store| ServerVault::set(store, id, secrets))
    }
}

impl ProxyVault for Vault {
    fn get(&self, id: &ProxyId) -> PortResult<ProxySecrets> {
        ProxyVault::get(&*self.current()?, id)
    }
    fn set(&self, id: &ProxyId, secrets: &ProxySecrets) -> PortResult<()> {
        self.writing(|store| ProxyVault::set(store, id, secrets))
    }
}
