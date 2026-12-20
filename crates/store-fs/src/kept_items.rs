//! A data directory's items in the Keychain, for `anclav uninstall`: found by
//! exact service names and this directory's scope, their names only (no secret
//! is read, so the system asks nothing), and removed one by one. In a test
//! build with files for the Keychain, those files.

use std::fs;
use std::path::Path;

use anclav_app::{AdapterError, ProxyVault, SecretVault, ServerVault};
use anclav_domain::{ProfileId, ProfileSecrets, ProxyId, ProxySecrets, ServerId, ServerSecrets, VaultId};

use crate::local_vault::VAULT_KEY_SERVICE;
use crate::proxies::PROXY_SERVICE;
use crate::servers::SERVER_SERVICE;
#[cfg(target_os = "macos")]
use crate::store_settings::MasterKeyBackend;
use crate::vault::{FileVault, KEYCHAIN_SERVICE};
use crate::vault_choice::Vault;
use crate::vault_crypto::master_account;

type PortResult<T> = Result<T, AdapterError>;

/// One item of this data directory in the Keychain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeychainItem {
    /// The item's service: what kind of secret it is.
    pub service: &'static str,
    /// The item's account: the data directory's scope and the item's id.
    pub account: String,
    of: Of,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Of {
    /// The single master key for `vault.enc` (`anclav.vault` / `<scope>.master`).
    Master,
    Profile(VaultId),
    Server(ServerId),
    Proxy(ProxyId),
    /// An earlier version's item, named by the profile's id alone.
    Unscoped,
}

/// A file vault's file of a server's or proxy's secrets.
const SERVER_FILE_PREFIX: &str = "server-";
const PROXY_FILE_PREFIX: &str = "proxy-";
const FILE_SUFFIX: &str = ".json";

fn platform_accounts(service: &str) -> PortResult<Vec<String>> {
    #[cfg(target_os = "macos")]
    {
        let mut found = crate::vault::keychain::accounts(service)?;
        if service == VAULT_KEY_SERVICE {
            for account in crate::keyfile::list_keyfile_accounts(service) {
                if !found.iter().any(|existing| existing == &account) {
                    found.push(account);
                }
            }
        }
        Ok(found)
    }
    #[cfg(not(target_os = "macos"))]
    {
        crate::linux_keyring::accounts(service)
    }
}

fn platform_forget(service: &str, account: &str) -> PortResult<()> {
    #[cfg(target_os = "macos")]
    {
        crate::vault::keychain::forget_item(service, account)?;
        if service == VAULT_KEY_SERVICE
            && let Some(dir) = crate::keyfile::default_key_dir()
        {
            crate::keyfile::delete_keyfile(&dir, service, account)?;
        }
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    {
        crate::linux_keyring::forget_item(service, account)
    }
}

fn collect_keychain_items(
    scope: Option<&str>,
    profiles: &[ProfileId],
    mut accounts_for: impl FnMut(&str) -> PortResult<Vec<String>>,
) -> PortResult<Vec<KeychainItem>> {
    let mut items = Vec::new();
    let prefix = scope.map(|s| format!("{s}."));
    if let Some(scope_id) = scope {
        let master = master_account(scope_id);
        for account in accounts_for(VAULT_KEY_SERVICE)? {
            if account == master {
                items.push(item(VAULT_KEY_SERVICE, account, Of::Master));
            }
        }
    }
    if prefix.is_some() || !profiles.is_empty() {
        for account in accounts_for(KEYCHAIN_SERVICE)? {
            let of = match prefix.as_deref().and_then(|p| account.strip_prefix(p)) {
                Some(id) => VaultId::try_from(id.to_owned()).ok().map(Of::Profile),
                None => profiles
                    .iter()
                    .any(|p| p.as_str() == account)
                    .then_some(Of::Unscoped),
            };
            if let Some(of) = of {
                items.push(item(KEYCHAIN_SERVICE, account, of));
            }
        }
    }
    if let Some(prefix) = prefix.as_deref() {
        for account in accounts_for(SERVER_SERVICE)? {
            let id = account
                .strip_prefix(prefix)
                .and_then(|id| ServerId::try_from(id.to_owned()).ok());
            if let Some(id) = id {
                items.push(item(SERVER_SERVICE, account, Of::Server(id)));
            }
        }
        for account in accounts_for(PROXY_SERVICE)? {
            let id = account
                .strip_prefix(prefix)
                .and_then(|id| ProxyId::try_from(id.to_owned()).ok());
            if let Some(id) = id {
                items.push(item(PROXY_SERVICE, account, Of::Proxy(id)));
            }
        }
    }
    Ok(items)
}

impl Vault {
    /// Secrets an earlier version kept in the Keychain under the profile's id alone.
    pub fn unscoped(&self, profile_id: &str) -> PortResult<ProfileSecrets> {
        #[cfg(target_os = "macos")]
        {
            if self.files().is_some() || self.active_master_key_backend() == MasterKeyBackend::Keyfile {
                return Ok(ProfileSecrets::default());
            }
            crate::vault::keychain::read_item(KEYCHAIN_SERVICE, profile_id)
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = profile_id;
            Ok(ProfileSecrets::default())
        }
    }

    pub fn forget_unscoped(&self, profile_id: &str) -> PortResult<()> {
        #[cfg(target_os = "macos")]
        {
            if self.files().is_some() || self.active_master_key_backend() == MasterKeyBackend::Keyfile {
                return Ok(());
            }
            crate::vault::keychain::forget_item(KEYCHAIN_SERVICE, profile_id)
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = profile_id;
            Ok(())
        }
    }

    /// This data directory's items in the Keychain, whatever store is chosen
    /// now: its master key (`anclav.vault`), any legacy per-profile or
    /// per-server items under its scope, and those an earlier version kept
    /// under the id of one of `profiles` alone.
    pub fn keychain_items(&self, profiles: &[ProfileId]) -> PortResult<Vec<KeychainItem>> {
        if let Some(dir) = self.files() {
            return file_items(dir);
        }
        collect_keychain_items(self.scope_id().as_deref(), profiles, platform_accounts)
    }

    /// Removes `item` from the Keychain (or its file).
    pub fn forget_keychain_item(&self, item: &KeychainItem) -> PortResult<()> {
        if let Some(dir) = self.files() {
            let files = FileVault::new(dir);
            return match &item.of {
                Of::Profile(key) => SecretVault::set(&files, key, &ProfileSecrets::default()),
                Of::Server(id) => ServerVault::set(&files, id, &ServerSecrets::default()),
                Of::Proxy(id) => ProxyVault::set(&files, id, &ProxySecrets::default()),
                Of::Master | Of::Unscoped => Ok(()),
            };
        }
        platform_forget(item.service, &item.account)
    }
}

/// The files that stand in for the Keychain in `dir`.
fn file_items(dir: &Path) -> PortResult<Vec<KeychainItem>> {
    let mut items: Vec<KeychainItem> = FileVault::new(dir)
        .keys()?
        .into_iter()
        .map(|key| item(KEYCHAIN_SERVICE, key.as_str().to_owned(), Of::Profile(key)))
        .collect();
    let names = fs::read_dir(dir).into_iter().flatten().flatten();
    for name in names.filter_map(|e| e.file_name().into_string().ok()) {
        let id = name
            .strip_prefix(SERVER_FILE_PREFIX)
            .and_then(|n| n.strip_suffix(FILE_SUFFIX))
            .and_then(|n| ServerId::try_from(n.to_owned()).ok());
        if let Some(id) = id {
            items.push(item(SERVER_SERVICE, name.clone(), Of::Server(id)));
        }
        let pid = name
            .strip_prefix(PROXY_FILE_PREFIX)
            .and_then(|n| n.strip_suffix(FILE_SUFFIX))
            .and_then(|n| ProxyId::try_from(n.to_owned()).ok());
        if let Some(id) = pid {
            items.push(item(PROXY_SERVICE, name, Of::Proxy(id)));
        }
    }
    Ok(items)
}

fn item(service: &'static str, account: String, of: Of) -> KeychainItem {
    KeychainItem { service, account, of }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::Layout;
    use crate::manager_program::ProgramDirs;
    use anclav_domain::{Exit, PrivateKey};
    use rand::SeedableRng;

    #[test]
    fn a_test_builds_file_items_are_listed_and_forgotten() {
        let d = tempfile::tempdir().unwrap();
        let vault = Vault::for_tests(&Layout::new(d.path()), ProgramDirs::only(Vec::new()));
        let mut rng = rand::rngs::StdRng::seed_from_u64(1);
        let (key, server) = (VaultId::generate(&mut rng), ServerId::generate(&mut rng));
        let exit = "socks5://a:b@127.0.0.1:1080".parse::<Exit>().unwrap().split().1;
        SecretVault::set(
            &vault,
            &key,
            &ProfileSecrets {
                exit,
                ..ProfileSecrets::default()
            },
        )
        .unwrap();
        let kept = ServerSecrets {
            key: Some(PrivateKey("private".into())),
            ..ServerSecrets::default()
        };
        ServerVault::set(&vault, &server, &kept).unwrap();
        let items = vault.keychain_items(&[]).unwrap();
        assert_eq!(items.len(), 2, "{items:?}");
        for i in &items {
            vault.forget_keychain_item(i).unwrap();
        }
        assert!(vault.keychain_items(&[]).unwrap().is_empty());
        assert!(SecretVault::get(&vault, &key).unwrap().is_empty());
        assert!(ServerVault::get(&vault, &server).unwrap().is_empty());
    }

    #[test]
    fn missing_scope_matches_legacy_unscoped_items_without_matching_other_scopes() {
        let d = tempfile::tempdir().unwrap();
        let vault = Vault::from_env_readonly(&Layout::new(d.path())).unwrap();
        assert_eq!(vault.scope_id(), None);

        let mut rng = rand::rngs::StdRng::seed_from_u64(7);
        let ours = ProfileId::try_from("legacy-one".to_owned()).unwrap();
        let other_profile = ProfileId::try_from("legacy-other".to_owned()).unwrap();
        let vid = VaultId::generate(&mut rng);
        let sid = ServerId::generate(&mut rng);
        let pid = ProxyId::generate(&mut rng);
        let foreign_scope = "1122334455667788";

        let fake_accounts = |service: &str| -> PortResult<Vec<String>> {
            Ok(match service {
                VAULT_KEY_SERVICE => vec![master_account(foreign_scope)],
                KEYCHAIN_SERVICE => vec![
                    format!("{foreign_scope}.{vid}"),
                    ours.as_str().to_owned(),
                    other_profile.as_str().to_owned(),
                ],
                SERVER_SERVICE => vec![format!("{foreign_scope}.{sid}")],
                PROXY_SERVICE => vec![format!("{foreign_scope}.{pid}")],
                _ => Vec::new(),
            })
        };

        let found = collect_keychain_items(
            vault.scope_id().as_deref(),
            std::slice::from_ref(&ours),
            fake_accounts,
        )
        .unwrap();
        assert_eq!(
            found,
            vec![item(KEYCHAIN_SERVICE, ours.as_str().to_owned(), Of::Unscoped)]
        );
        assert!(
            collect_keychain_items(vault.scope_id().as_deref(), &[], fake_accounts)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn scope_without_origin_matches_own_scoped_and_unscoped_items_only() {
        let d = tempfile::tempdir().unwrap();
        let own_scope = "aabbccddeeff0011";
        let foreign_scope = "1122334455667788";
        fs::write(d.path().join("vault-scope"), own_scope).unwrap();
        let vault = Vault::from_env_readonly(&Layout::new(d.path())).unwrap();
        assert_eq!(vault.scope_id().as_deref(), Some(own_scope));
        assert!(!d.path().join("vault-scope.origin").exists());

        let mut rng = rand::rngs::StdRng::seed_from_u64(9);
        let ours = ProfileId::try_from("legacy-one".to_owned()).unwrap();
        let vid = VaultId::generate(&mut rng);
        let sid = ServerId::generate(&mut rng);
        let pid = ProxyId::generate(&mut rng);

        let found = collect_keychain_items(
            vault.scope_id().as_deref(),
            std::slice::from_ref(&ours),
            |service| {
                Ok(match service {
                    VAULT_KEY_SERVICE => vec![master_account(own_scope), master_account(foreign_scope)],
                    KEYCHAIN_SERVICE => vec![
                        format!("{own_scope}.{vid}"),
                        format!("{foreign_scope}.{vid}"),
                        ours.as_str().to_owned(),
                    ],
                    SERVER_SERVICE => vec![format!("{own_scope}.{sid}"), format!("{foreign_scope}.{sid}")],
                    PROXY_SERVICE => vec![format!("{own_scope}.{pid}"), format!("{foreign_scope}.{pid}")],
                    _ => Vec::new(),
                })
            },
        )
        .unwrap();
        assert_eq!(
            found,
            vec![
                item(VAULT_KEY_SERVICE, master_account(own_scope), Of::Master),
                item(KEYCHAIN_SERVICE, format!("{own_scope}.{vid}"), Of::Profile(vid)),
                item(KEYCHAIN_SERVICE, ours.as_str().to_owned(), Of::Unscoped),
                item(SERVER_SERVICE, format!("{own_scope}.{sid}"), Of::Server(sid)),
                item(PROXY_SERVICE, format!("{own_scope}.{pid}"), Of::Proxy(pid)),
            ]
        );
    }
}
