//! The exits' secrets (a proxy's password, a tunnel's keys): one item per profile in
//! the macOS Keychain, or, for tests only, one file per profile.
//!
//! An item is named by the data directory's scope and the profile's vault id
//! (`<scope>.<vault id>`), so two data directories never share or remove each
//! other's items, and the orphans of one can be found.

use std::fs;
use std::io;
use std::path::PathBuf;

use anclav_app::SecretVault;
use anclav_domain::{ProfileSecrets, VaultId};
use thiserror::Error;

use crate::json;

type Result<T> = std::result::Result<T, anclav_app::AdapterError>;

/// Keychain items of the profiles: this service, `<scope>.<vault id>` as the account.
/// It names the kind of item and nothing about what it opens.
pub const KEYCHAIN_SERVICE: &str = "anclav.exit";

/// The macOS Keychain refused an operation because interactive user dialogs are
/// disabled for this process (`errSecInteractionNotAllowed`, `-25308`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error(
    "the Keychain requires permission (interaction is not allowed; start the machine in anclav.app or run \
     'anclav start <profile>')"
)]
pub struct KeychainInteractionNotAllowed;

/// Disables interactive macOS Keychain GUI dialogs for the rest of this process.
///
/// Keychain operations that require user authorization fail immediately with
/// [`KeychainInteractionNotAllowed`] (`errSecInteractionNotAllowed`, `-25308`)
/// instead of blocking on a `SecurityAgent` password prompt. No-op on non-macOS.
pub fn disable_keychain_interaction() {
    #[cfg(target_os = "macos")]
    keychain::disable_interaction();
}
/// The macOS Keychain: the item is encrypted by the system and survives the data
/// directory being copied or backed up without it.
#[cfg(target_os = "macos")]
#[derive(Debug, Clone)]
pub struct KeychainVault {
    scope: String,
}

#[cfg(target_os = "macos")]
pub(crate) mod keychain {
    use std::sync::{Mutex, PoisonError};

    use security_framework::item::{ItemClass, ItemSearchOptions, Limit};
    use security_framework::os::macos::keychain::{KeychainUserInteractionLock, SecKeychain};
    use security_framework::passwords::{
        PasswordOptions, delete_generic_password, generic_password, set_generic_password,
    };
    use zeroize::Zeroizing;

    use super::{
        KEYCHAIN_SERVICE, KeychainInteractionNotAllowed, KeychainVault, ProfileSecrets, Result, SecretVault,
        VaultId,
    };

    /// `errSecItemNotFound`.
    const NOT_FOUND: i32 = -25300;
    /// `errSecInteractionNotAllowed`.
    pub(crate) const INTERACTION_NOT_ALLOWED: i32 = -25308;

    /// Holds the `security-framework` RAII guard for the process lifetime so its
    /// `Drop` impl never re-enables interactive Keychain dialogs.
    static INTERACTION_LOCK: Mutex<Option<KeychainUserInteractionLock>> = Mutex::new(None);

    pub(crate) fn disable_interaction() {
        let mut guard = INTERACTION_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
        if guard.is_none()
            && let Ok(lock) = SecKeychain::disable_user_interaction()
        {
            *guard = Some(lock);
        }
    }

    /// The system's words for a failure; never anything of the item itself.
    pub(crate) fn keychain_error(e: security_framework::base::Error) -> anclav_app::AdapterError {
        if e.code() == INTERACTION_NOT_ALLOWED {
            return Box::new(KeychainInteractionNotAllowed);
        }
        let why = e.message().unwrap_or_else(|| format!("status {}", e.code()));
        format!("the Keychain: {why}").into()
    }

    /// Raw bytes of `service` and `account`; `None` when absent.
    pub(crate) fn read_bytes(service: &str, account: &str) -> Result<Option<Zeroizing<Vec<u8>>>> {
        match generic_password(PasswordOptions::new_generic_password(service, account)) {
            Ok(bytes) => Ok(Some(Zeroizing::new(bytes))),
            Err(e) if e.code() == NOT_FOUND => Ok(None),
            Err(e) => Err(keychain_error(e)),
        }
    }

    /// Stores raw `bytes` under `service` and `account`.
    pub(crate) fn write_bytes(service: &str, account: &str, bytes: &[u8]) -> Result<()> {
        set_generic_password(service, account, bytes).map_err(keychain_error)
    }

    /// The item of `service` and `account` as Anclav wrote it (JSON); the
    /// default when there is none.
    pub(crate) fn read_item<T: serde::de::DeserializeOwned + Default>(
        service: &str,
        account: &str,
    ) -> Result<T> {
        match read_bytes(service, account)? {
            Some(bytes) => Ok(serde_json::from_slice(&bytes)
                .map_err(|_| "a Keychain item of anclav is not one it wrote")?),
            None => Ok(T::default()),
        }
    }

    pub(crate) fn write_item(service: &str, account: &str, value: &impl serde::Serialize) -> Result<()> {
        let bytes = Zeroizing::new(serde_json::to_vec(value)?);
        write_bytes(service, account, &bytes)
    }

    pub(crate) fn forget_item(service: &str, account: &str) -> Result<()> {
        match delete_generic_password(service, account) {
            Err(e) if e.code() != NOT_FOUND => Err(keychain_error(e)),
            _ => Ok(()),
        }
    }

    /// The accounts of the items of exactly `service`: their names only, no
    /// secret is read (so the system asks nothing).
    pub(crate) fn accounts(service: &str) -> Result<Vec<String>> {
        let found = ItemSearchOptions::new()
            .class(ItemClass::generic_password())
            .service(service)
            .load_attributes(true)
            .limit(Limit::All)
            .search();
        let items = match found {
            Ok(items) => items,
            Err(e) if e.code() == NOT_FOUND => return Ok(Vec::new()),
            Err(e) => return Err(keychain_error(e)),
        };
        Ok(items
            .iter()
            .filter_map(security_framework::item::SearchResult::simplify_dict)
            // The search matches the service; only an exact one is ours.
            .filter(|attrs| attrs.get("svce").is_some_and(|s| s == service))
            .filter_map(|attrs| attrs.get("acct").cloned())
            .collect())
    }

    fn read(account: &str) -> Result<ProfileSecrets> {
        read_item(KEYCHAIN_SERVICE, account)
    }

    fn forget(account: &str) -> Result<()> {
        forget_item(KEYCHAIN_SERVICE, account)
    }

    impl KeychainVault {
        pub fn new(scope: String) -> Self {
            Self { scope }
        }

        /// `<scope>.<name>`: the data directory's part, then the item's own.
        pub(crate) fn scoped(&self, name: &str) -> String {
            format!("{}.{name}", self.scope)
        }

        fn account(&self, key: &VaultId) -> String {
            self.scoped(key.as_str())
        }

        /// The item an earlier version kept under the profile's id alone.
        pub fn unscoped(&self, profile_id: &str) -> Result<ProfileSecrets> {
            read(profile_id)
        }

        pub fn forget_unscoped(&self, profile_id: &str) -> Result<()> {
            forget(profile_id)
        }
    }

    impl SecretVault for KeychainVault {
        fn get(&self, key: &VaultId) -> Result<ProfileSecrets> {
            read(&self.account(key))
        }

        fn set(&self, key: &VaultId, secrets: &ProfileSecrets) -> Result<()> {
            if secrets.is_empty() {
                return forget(&self.account(key));
            }
            write_item(KEYCHAIN_SERVICE, &self.account(key), secrets)
        }

        fn keys(&self) -> Result<Vec<VaultId>> {
            let prefix = format!("{}.", self.scope);
            Ok(accounts(KEYCHAIN_SERVICE)?
                .iter()
                .filter_map(|acct| acct.strip_prefix(&prefix).map(str::to_owned))
                .filter_map(|id| VaultId::try_from(id).ok())
                .collect())
        }
    }
}

/// Secrets in files (0600, in a 0700 directory): for tests, which must not touch the
/// person's Keychain. Only test builds can choose it (`vault_choice`).
#[derive(Debug, Clone)]
pub struct FileVault {
    dir: PathBuf,
}

impl FileVault {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    pub(crate) fn dir(&self) -> &std::path::Path {
        &self.dir
    }

    fn path(&self, key: &VaultId) -> PathBuf {
        self.file(key.as_str())
    }

    /// The file of item `name`.
    pub(crate) fn file(&self, name: &str) -> PathBuf {
        self.dir.join(format!("{name}.json"))
    }
}

impl SecretVault for FileVault {
    fn get(&self, key: &VaultId) -> Result<ProfileSecrets> {
        Ok(json::read(&self.path(key))
            .map_err(|_| "kept secrets are unreadable")?
            .unwrap_or_default())
    }

    fn set(&self, key: &VaultId, secrets: &ProfileSecrets) -> Result<()> {
        if secrets.is_empty() {
            return match fs::remove_file(self.path(key)) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e.into()),
                _ => Ok(()),
            };
        }
        Ok(json::write(&self.path(key), secrets)?)
    }

    fn keys(&self) -> Result<Vec<VaultId>> {
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return Ok(Vec::new());
        };
        Ok(entries
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                VaultId::try_from(name.strip_suffix(".json")?.to_owned()).ok()
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anclav_domain::Exit;
    use rand::SeedableRng;

    fn secrets() -> ProfileSecrets {
        let exit = "socks5://alice:s3cret@127.0.0.1:1080"
            .parse::<Exit>()
            .unwrap()
            .split()
            .1;
        ProfileSecrets {
            exit,
            ..ProfileSecrets::default()
        }
    }

    fn key(seed: u64) -> VaultId {
        VaultId::generate(&mut rand::rngs::StdRng::seed_from_u64(seed))
    }

    #[test]
    fn the_file_vault_keeps_lists_and_forgets() {
        let dir = tempfile::tempdir().unwrap();
        let vault = FileVault::new(dir.path().join("vault"));
        let k = key(1);
        assert!(vault.get(&k).unwrap().is_empty());
        vault.set(&k, &secrets()).unwrap();
        assert_eq!(vault.get(&k).unwrap(), secrets());
        assert_eq!(vault.keys().unwrap(), std::slice::from_ref(&k));
        vault.set(&k, &ProfileSecrets::default()).unwrap();
        assert!(vault.get(&k).unwrap().is_empty() && vault.keys().unwrap().is_empty());
        vault.set(&k, &ProfileSecrets::default()).unwrap();
    }

    /// Writes to the person's login Keychain; run by hand:
    /// `cargo test -p anclav-store-fs -- --ignored keychain`.
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "uses the login Keychain"]
    fn the_keychain_vault_keeps_its_scope_apart() {
        let (a, b) = (
            KeychainVault::new("aaaa000011112222".into()),
            KeychainVault::new("bbbb000011112222".into()),
        );
        let k = key(2);
        a.set(&k, &secrets()).unwrap();
        assert!(b.get(&k).unwrap().is_empty(), "another data directory's item");
        assert!(a.keys().unwrap().contains(&k) && !b.keys().unwrap().contains(&k));
        assert_eq!(a.get(&k).unwrap(), secrets());
        a.set(&k, &ProfileSecrets::default()).unwrap();
        assert!(a.get(&k).unwrap().is_empty() && !a.keys().unwrap().contains(&k));
    }

    #[test]
    fn disable_keychain_interaction_is_safe_and_idempotent() {
        disable_keychain_interaction();
        disable_keychain_interaction();
        #[cfg(target_os = "macos")]
        assert!(
            !security_framework::os::macos::keychain::SecKeychain::user_interaction_allowed().unwrap(),
            "user interaction must remain disabled after repeated calls"
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn keychain_error_maps_interaction_not_allowed() {
        const ERR_SEC_AUTH_FAILED: i32 = -25293;

        let err = security_framework::base::Error::from_code(keychain::INTERACTION_NOT_ALLOWED);
        let mapped = keychain::keychain_error(err);
        assert!(mapped.is::<KeychainInteractionNotAllowed>(), "{mapped}");
        let msg = mapped.to_string();
        assert!(msg.contains("interaction is not allowed"), "{msg}");
        assert!(msg.contains("anclav.app"), "{msg}");
        assert!(msg.contains("anclav start"), "{msg}");

        let other = keychain::keychain_error(security_framework::base::Error::from_code(ERR_SEC_AUTH_FAILED));
        assert!(!other.is::<KeychainInteractionNotAllowed>());
        assert!(other.to_string().starts_with("the Keychain: "), "{other}");
    }
}
