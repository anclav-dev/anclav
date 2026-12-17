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
    Unscoped(String),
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

impl Vault {
    /// This data directory's items in the Keychain, whatever store is chosen
    /// now: its master key (`anclav.vault`), any legacy per-profile or
    /// per-server items under its scope, and those an earlier version kept
    /// under the id of one of `profiles` alone.
    pub fn keychain_items(&self, profiles: &[ProfileId]) -> PortResult<Vec<KeychainItem>> {
        if let Some(dir) = self.files() {
            return file_items(dir);
        }
        let scope = format!("{}.", self.scope());
        let master = master_account(&self.scope());
        let mut items = Vec::new();
        for account in platform_accounts(VAULT_KEY_SERVICE)? {
            if account == master {
                items.push(item(VAULT_KEY_SERVICE, account, Of::Master));
            }
        }
        for account in platform_accounts(KEYCHAIN_SERVICE)? {
            let of = match account.strip_prefix(&scope) {
                Some(id) => VaultId::try_from(id.to_owned()).ok().map(Of::Profile),
                None => profiles
                    .iter()
                    .any(|p| p.as_str() == account)
                    .then(|| Of::Unscoped(account.clone())),
            };
            if let Some(of) = of {
                items.push(item(KEYCHAIN_SERVICE, account, of));
            }
        }
        for account in platform_accounts(SERVER_SERVICE)? {
            let id = account
                .strip_prefix(&scope)
                .and_then(|id| ServerId::try_from(id.to_owned()).ok());
            if let Some(id) = id {
                items.push(item(SERVER_SERVICE, account, Of::Server(id)));
            }
        }
        for account in platform_accounts(PROXY_SERVICE)? {
            let id = account
                .strip_prefix(&scope)
                .and_then(|id| ProxyId::try_from(id.to_owned()).ok());
            if let Some(id) = id {
                items.push(item(PROXY_SERVICE, account, Of::Proxy(id)));
            }
        }
        Ok(items)
    }

    /// Removes `item` from the Keychain (or its file).
    pub fn forget_keychain_item(&self, item: &KeychainItem) -> PortResult<()> {
        if let Some(dir) = self.files() {
            let files = FileVault::new(dir);
            return match &item.of {
                Of::Profile(key) => SecretVault::set(&files, key, &ProfileSecrets::default()),
                Of::Server(id) => ServerVault::set(&files, id, &ServerSecrets::default()),
                Of::Proxy(id) => ProxyVault::set(&files, id, &ProxySecrets::default()),
                Of::Master | Of::Unscoped(_) => Ok(()),
            };
        }
        match &item.of {
            Of::Master | Of::Profile(_) | Of::Server(_) | Of::Proxy(_) => {
                platform_forget(item.service, &item.account)
            }
            Of::Unscoped(profile) => self.forget_unscoped(profile),
        }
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
}
