//! Which store keeps the secrets (ADR 0021): the Keychain (the default),
//! 1Password or Bitwarden, as the person chose in settings. The app and the
//! command line follow each other: the choice is read again whenever
//! `settings.json` changed, and a lock both take (`secrets.lock`) keeps every
//! secret write out while a move runs, in whichever process. In test builds only
//! (debug, or the `test-hooks` feature `cargo xtask vm-test` builds with), files
//! under the data directory stand in for the Keychain when `ANCLAV_VAULT=file`,
//! so tests never touch the person's Keychain. A release build ignores it.

use std::io;
use std::path::PathBuf;
use std::sync::{Arc, PoisonError, RwLock};
use std::time::{Duration, SystemTime};

use anclav_app::AdapterError;

use crate::bitwarden::BwSession;
use crate::layout::Layout;
use crate::manager_program::ProgramDirs;
use crate::opened_store::{Opener, Store};
use crate::scope::{Scope, read_readonly, scope_of};
use crate::settings::FsSettings;
use crate::staged_transfers_crypto::StagedTransferKey;
use crate::store_settings::SecretStoreSettings;

#[path = "vault_ram_key.rs"]
mod ram_key;
#[path = "vault_scope_change.rs"]
mod scope_change;
#[path = "vault_staged_key.rs"]
mod staged_key;

type PortResult<T> = Result<T, AdapterError>;

/// Held by each secret write (shared) and by a move (alone), across processes.
const LOCK_FILE: &str = "secrets.lock";
/// How long a secret write waits for a move (or a re-keying) another process
/// runs before it says so: it never hangs, holding the locks it took, behind one.
const WRITE_WAIT: Duration = Duration::from_secs(10);

/// A secret write found the secrets being moved (or re-keyed) by another
/// process for longer than it waits.
#[derive(Debug, thiserror::Error)]
#[error(
    "the secrets are being moved to another store (or re-keyed) by another anclav process: try again when it finishes"
)]
pub struct SecretsBusy;
/// The scope of a test build's items (its data directory is its own).
const TEST_SCOPE: &str = "0000000000000000";

pub(crate) fn no_scope_error() -> AdapterError {
    "this data directory has no vault-scope yet".into()
}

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
    /// The data directory's part of its items' names, and where it was copied
    /// from (its items are shared then); `None` on a read-only vault opened
    /// before `vault-scope` exists.
    scope: RwLock<Option<Scope>>,
    /// Whether `scope` is the data directory's own (`vault-scope`), followed when
    /// another process changes it; not for tests' fixed scopes.
    follows_scope: bool,
    pub(crate) opener: Opener,
    pub(crate) settings: FsSettings,
    lock: PathBuf,
    /// How long a write waits for a move ([`WRITE_WAIT`]).
    write_wait: Duration,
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
            let scope = Scope {
                id: TEST_SCOPE.into(),
                copied_from: scope.copied_from,
            };
            let vault = Self::with(layout, Some(scope), false, Some(dir), ProgramDirs::from_env());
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
        let vault = Self::from_env_vault(layout, scope, ProgramDirs::from_env());
        Ok((vault, warning))
    }

    /// Like [`Self::from_env`], without creating `home`, `vault-scope`, or
    /// `vault-scope.origin` and without rewriting `vault-scope.origin`.
    /// When `vault-scope` is absent, scoped lookups are skipped while legacy
    /// unscoped items and `ANCLAV_VAULT=file` still work.
    pub fn from_env_readonly(layout: &Layout) -> io::Result<Self> {
        let scope = read_readonly(layout.home())?;
        if let Some((dir, _warning)) = test_files(layout) {
            let scope = Scope {
                id: TEST_SCOPE.into(),
                copied_from: scope.and_then(|s| s.copied_from),
            };
            return Ok(Self::with(
                layout,
                Some(scope),
                false,
                Some(dir),
                ProgramDirs::from_env(),
            ));
        }
        let vault = Self::with(layout, scope, false, None, ProgramDirs::from_env());
        if crate::wsl_key_client::wsl_engine_detected() {
            vault.install_wsl_socket_master_key(crate::wsl_key_client::vault_key_socket_path(layout.home()));
        }
        Ok(vault)
    }

    /// Where this data directory was copied (or restored) from: then its
    /// secret store items are the original's too.
    pub fn copied_from(&self) -> Option<PathBuf> {
        self.scope
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .and_then(|s| s.copied_from.clone())
    }

    /// Files under `layout` for the Keychain, managers' programs looked for in
    /// `dirs` only: for tests.
    pub fn for_tests(layout: &Layout, dirs: ProgramDirs) -> Self {
        Self::with(
            layout,
            Some(Scope::own(TEST_SCOPE)),
            false,
            Some(files_of(layout)),
            dirs,
        )
    }

    #[cfg(test)]
    pub(crate) fn for_external_tests(layout: &Layout, scope: &str, dirs: ProgramDirs) -> Self {
        Self::with(layout, Some(Scope::own(scope)), false, None, dirs)
    }

    /// As the app opens it (its scope from the data directory, followed), with
    /// managers' programs looked for in `dirs` only: for tests.
    #[cfg(test)]
    pub(crate) fn following_for_tests(layout: &Layout, dirs: ProgramDirs) -> io::Result<Self> {
        Ok(Self::with(
            layout,
            Some(scope_of(layout.home())?),
            true,
            None,
            dirs,
        ))
    }

    /// As the app opens it, its local vault's master keys kept by `keys`: for tests.
    #[cfg(test)]
    pub(crate) fn local_for_tests(
        layout: &Layout,
        keys: Arc<dyn crate::vault_crypto::MasterKeyProvider>,
    ) -> io::Result<Self> {
        let vault = Self::with(
            layout,
            Some(scope_of(layout.home())?),
            true,
            None,
            ProgramDirs::only(vec![]),
        );
        *vault.opener.keys.write().unwrap_or_else(PoisonError::into_inner) =
            Some(crate::opened_store::OverrideKey { provider: keys, is_ram_key: false });
        vault.invalidate_active_store();
        Ok(vault)
    }

    #[cfg(test)]
    pub(crate) fn with_ram_key_for_tests(layout: &Layout, dirs: ProgramDirs, key: [u8; 32]) -> Self {
        let vault = Self::with(layout, Some(Scope::own(TEST_SCOPE)), false, None, dirs);
        vault.set_ram_master_key(key);
        vault
    }

    pub(crate) fn invalidate_active_store(&self) {
        let mut in_use = self.in_use.write().unwrap_or_else(PoisonError::into_inner);
        if let Some(prev) = in_use.store.as_ref() {
            prev.clear_cache();
        }
        in_use.store = None;
        in_use.chosen = None;
        in_use.seen = None;
        *self.staged_key.write().unwrap_or_else(PoisonError::into_inner) = None;
    }

    fn with(
        layout: &Layout,
        scope: impl Into<Option<Scope>>,
        follows_scope: bool,
        files: Option<PathBuf>,
        dirs: ProgramDirs,
    ) -> Self {
        let vault = Self {
            scope: RwLock::new(scope.into()),
            follows_scope,
            opener: Opener {
                home: layout.home().to_owned(),
                files,
                dirs,
                session: BwSession::default(),
                keys: RwLock::new(None),
            },
            settings: FsSettings::new(layout.clone()),
            lock: layout.home().join(LOCK_FILE),
            write_wait: WRITE_WAIT,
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
            in_use.store = chosen.as_ref().and_then(|c| self.try_open(c).map(Arc::new));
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

    /// The data directory's part of its items' names; `None` on a read-only
    /// vault opened before `vault-scope` exists.
    pub(crate) fn scope_id(&self) -> Option<String> {
        self.scope
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .map(|s| s.id.clone())
    }

    #[cfg(test)]
    pub(crate) fn scope(&self) -> String {
        self.scope_id().unwrap_or_default()
    }

    /// The folder of files that stand in for the Keychain (a test build).
    pub(crate) fn files(&self) -> Option<&std::path::Path> {
        self.opener.files.as_deref()
    }

    /// Opens `chosen` when this vault has a scope; `None` on a read-only vault
    /// opened before `vault-scope` exists.
    pub(crate) fn try_open(&self, chosen: &SecretStoreSettings) -> Option<Store> {
        let scope = self.scope.read().unwrap_or_else(PoisonError::into_inner);
        let scope = scope.as_ref()?;
        Some(self.opener.open(&scope.id, scope.copied_from.is_some(), chosen))
    }

    /// The store `chosen` names, opened (not yet in use).
    pub fn open(&self, chosen: &SecretStoreSettings) -> Store {
        let scope = self.scope.read().unwrap_or_else(PoisonError::into_inner);
        let (id, shared) = scope
            .as_ref()
            .map_or(("", true), |s| (s.id.as_str(), s.copied_from.is_some()));
        self.opener.open(id, shared, chosen)
    }

    /// The store in use now, as the settings say (another process may have
    /// moved the secrets meanwhile).
    pub fn current(&self) -> PortResult<Arc<Store>> {
        self.follow_scope();
        if self.scope_id().is_none() {
            return Err(no_scope_error());
        }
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

    /// `chosen` with what must be learnt before the secrets go there: the
    /// 1Password account signed in now, pinned.
    pub fn pinned(&self, mut chosen: SecretStoreSettings) -> PortResult<SecretStoreSettings> {
        let store = self.try_open(&chosen).ok_or_else(no_scope_error)?;
        if let (None, Store::OnePassword(op)) = (&chosen.onepassword_account, &store) {
            chosen.onepassword_account = Some(op.account_now()?);
        }
        Ok(chosen)
    }

    /// Makes `store` the one in use, `chosen` saved as the setting first.
    pub fn switch(&self, chosen: &SecretStoreSettings, store: Arc<Store>) -> PortResult<()> {
        if self.scope_id().is_none() {
            return Err(no_scope_error());
        }
        self.settings.update(|s| s.secrets = chosen.clone())?;
        let mut in_use = self.in_use.write().unwrap_or_else(PoisonError::into_inner);
        in_use.store = Some(store);
        in_use.chosen = Some(chosen.clone());
        in_use.seen = modified(&self.settings);
        *self.staged_key.write().unwrap_or_else(PoisonError::into_inner) = None;
        Ok(())
    }
}
