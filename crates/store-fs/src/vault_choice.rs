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
use std::time::{Duration, SystemTime};

use anclav_app::AdapterError;
use anclav_domain::ProfileSecrets;

use crate::bitwarden::BwSession;
use crate::json;
use crate::layout::Layout;
use crate::manager_program::ProgramDirs;
use crate::opened_store::{Opener, Store};
use crate::scope::{Scope, scope_of};
use crate::settings::FsSettings;
use crate::staged_transfers_crypto::StagedTransferKey;
#[cfg(target_os = "macos")]
use crate::store_settings::MasterKeyBackend;
use crate::store_settings::SecretStoreSettings;
#[cfg(target_os = "macos")]
use crate::vault::KeychainVault;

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
    /// from (its items are shared then).
    scope: RwLock<Scope>,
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
            let vault = Self::with(layout, scope, false, Some(dir), ProgramDirs::from_env());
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
        let vault = Self::with(layout, scope, true, None, ProgramDirs::from_env());
        Ok((vault, warning))
    }

    /// Where this data directory was copied (or restored) from: then its
    /// secret store items are the original's too.
    pub fn copied_from(&self) -> Option<PathBuf> {
        self.scope
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .copied_from
            .clone()
    }

    /// Files under `layout` for the Keychain, managers' programs looked for in
    /// `dirs` only: for tests.
    pub fn for_tests(layout: &Layout, dirs: ProgramDirs) -> Self {
        Self::with(
            layout,
            Scope::own(TEST_SCOPE),
            false,
            Some(files_of(layout)),
            dirs,
        )
    }

    #[cfg(test)]
    pub(crate) fn for_external_tests(layout: &Layout, scope: &str, dirs: ProgramDirs) -> Self {
        Self::with(layout, Scope::own(scope), false, None, dirs)
    }

    /// As the app opens it (its scope from the data directory, followed), with
    /// managers' programs looked for in `dirs` only: for tests.
    #[cfg(test)]
    pub(crate) fn following_for_tests(layout: &Layout, dirs: ProgramDirs) -> io::Result<Self> {
        Ok(Self::with(layout, scope_of(layout.home())?, true, None, dirs))
    }

    /// As the app opens it, its local vault's master keys kept by `keys`: for tests.
    #[cfg(test)]
    pub(crate) fn local_for_tests(
        layout: &Layout,
        keys: Arc<dyn crate::vault_crypto::MasterKeyProvider>,
    ) -> io::Result<Self> {
        let mut vault = Self::with(
            layout,
            scope_of(layout.home())?,
            true,
            None,
            ProgramDirs::only(vec![]),
        );
        vault.opener.keys = Some(keys);
        {
            let mut in_use = vault.in_use.write().unwrap_or_else(PoisonError::into_inner);
            in_use.store = None;
            in_use.chosen = None;
        }
        Ok(vault)
    }

    fn with(
        layout: &Layout,
        scope: Scope,
        follows_scope: bool,
        files: Option<PathBuf>,
        dirs: ProgramDirs,
    ) -> Self {
        let vault = Self {
            scope: RwLock::new(scope),
            follows_scope,
            opener: Opener {
                home: layout.home().to_owned(),
                files,
                dirs,
                session: BwSession::default(),
                #[cfg(test)]
                keys: None,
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
    pub(crate) fn scope(&self) -> String {
        self.scope
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .id
            .clone()
    }

    /// The folder of files that stand in for the Keychain (a test build).
    pub(crate) fn files(&self) -> Option<&std::path::Path> {
        self.opener.files.as_deref()
    }

    /// The store `chosen` names, opened (not yet in use).
    pub fn open(&self, chosen: &SecretStoreSettings) -> Store {
        let scope = self.scope.read().unwrap_or_else(PoisonError::into_inner);
        self.opener.open(&scope.id, scope.copied_from.is_some(), chosen)
    }

    /// The store in use now, as the settings say (another process may have
    /// moved the secrets meanwhile).
    pub fn current(&self) -> PortResult<Arc<Store>> {
        self.follow_scope();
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
    /// Refused when a newer anclav changed the data (a move or a re-keying
    /// would rewrite every secret in this version's types).
    pub fn hold_writes(&self) -> io::Result<File> {
        let held = json::hold(&self.lock, false)?;
        crate::data_format::admit(&self.opener.home).map_err(io::Error::other)?;
        Ok(held)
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

    /// Secrets an earlier version kept in the Keychain under the profile's id alone.
    pub fn unscoped(&self, profile_id: &str) -> Result<ProfileSecrets, AdapterError> {
        #[cfg(target_os = "macos")]
        {
            if self.opener.files.is_some() || self.active_master_key_backend() == MasterKeyBackend::Keyfile {
                return Ok(ProfileSecrets::default());
            }
            KeychainVault::new(self.scope()).unscoped(profile_id)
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
            KeychainVault::new(self.scope()).forget_unscoped(profile_id)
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

    /// A write, while no move runs (in any process), to the store in use after
    /// it; [`SecretsBusy`] when a move outlasts [`WRITE_WAIT`].
    fn writing<T>(&self, write: impl Fn(&Store) -> PortResult<T>) -> PortResult<T> {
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
}
