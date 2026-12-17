//! Shared proxy library storage: `proxies.json` in the data directory written
//! atomically under `proxies.lock` (at the data directory root beside
//! `settings.lock`, never under `locks/` where profile ids like `"proxies"` live),
//! and each proxy's password in the secret store under service `anclav.proxy` /
//! account `<scope>.<proxy_id>` (or `vault.enc` in `LocalVault`).

use std::fs;
use std::io;
use std::path::PathBuf;

use anclav_app::{AdapterError, ProxyLock, ProxyStore, ProxyVault};
use anclav_domain::{ProxyId, ProxySecrets, SavedProxy};

use crate::json;
use crate::layout::Layout;
use crate::vault::FileVault;
#[cfg(target_os = "macos")]
use crate::vault::KeychainVault;

type Result<T> = std::result::Result<T, AdapterError>;

/// Secret store service for saved proxy passwords (`<scope>.<proxy_id>`).
pub const PROXY_SERVICE: &str = "anclav.proxy";
pub(crate) const PROXIES_FILE: &str = "proxies.json";
const PROXIES_LOCK: &str = "proxies.lock";

#[derive(Debug, Clone)]
pub struct FsProxyStore {
    layout: Layout,
}

impl FsProxyStore {
    pub fn new(layout: Layout) -> Self {
        Self { layout }
    }

    fn file(&self) -> PathBuf {
        self.layout.home().join(PROXIES_FILE)
    }

    fn lock_file(&self) -> PathBuf {
        self.layout.home().join(PROXIES_LOCK)
    }

    fn read_unlocked(&self) -> Result<Vec<SavedProxy>> {
        Ok(json::read(&self.file())?.unwrap_or_default())
    }
}

impl ProxyStore for FsProxyStore {
    fn list(&self) -> Result<Vec<SavedProxy>> {
        self.read_unlocked()
    }

    fn load(&self, id: &ProxyId) -> Result<Option<SavedProxy>> {
        Ok(self.read_unlocked()?.into_iter().find(|p| &p.id == id))
    }

    fn save(&self, proxy: &SavedProxy) -> Result<()> {
        crate::data_format::admit(self.layout.home())?;
        let mut all = self.read_unlocked()?;
        match all.iter_mut().find(|p| p.id == proxy.id) {
            Some(kept) => *kept = proxy.clone(),
            None => all.push(proxy.clone()),
        }
        Ok(json::write(&self.file(), &all)?)
    }

    fn save_all(&self, proxies: &[SavedProxy]) -> Result<()> {
        crate::data_format::admit(self.layout.home())?;
        Ok(json::write(&self.file(), &proxies)?)
    }

    fn delete(&self, id: &ProxyId) -> Result<()> {
        crate::data_format::admit(self.layout.home())?;
        let mut all = self.read_unlocked()?;
        all.retain(|p| &p.id != id);
        Ok(json::write(&self.file(), &all)?)
    }

    fn lock(&self) -> Result<ProxyLock> {
        let file = json::hold(&self.lock_file(), false)?;
        Ok(ProxyLock::new(file))
    }
}

#[cfg(target_os = "macos")]
impl ProxyVault for KeychainVault {
    fn get(&self, id: &ProxyId) -> Result<ProxySecrets> {
        crate::vault::keychain::read_item(PROXY_SERVICE, &self.scoped(id.as_str()))
    }

    fn set(&self, id: &ProxyId, secrets: &ProxySecrets) -> Result<()> {
        let account = self.scoped(id.as_str());
        if secrets.is_empty() {
            return crate::vault::keychain::forget_item(PROXY_SERVICE, &account);
        }
        crate::vault::keychain::write_item(PROXY_SERVICE, &account, secrets)
    }
}

/// `proxy-<id>.json` beside the profile and server files: tests only.
impl ProxyVault for FileVault {
    fn get(&self, id: &ProxyId) -> Result<ProxySecrets> {
        Ok(json::read(&self.file(&format!("proxy-{id}")))
            .map_err(|_| "kept proxy secrets are unreadable")?
            .unwrap_or_default())
    }

    fn set(&self, id: &ProxyId, secrets: &ProxySecrets) -> Result<()> {
        let path = self.file(&format!("proxy-{id}"));
        if secrets.is_empty() {
            return match fs::remove_file(path) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e.into()),
                _ => Ok(()),
            };
        }
        Ok(json::write(&path, secrets)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anclav_domain::{ProxyKind, ProxyNames, PublicProxy};
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    fn sample(seed: u64, host: &str, port: u16) -> SavedProxy {
        SavedProxy {
            id: ProxyId::generate(&mut StdRng::seed_from_u64(seed)),
            name: Some("Test".into()),
            kind: ProxyKind::Socks5,
            proxy: PublicProxy {
                host: host.into(),
                port,
                user: Some("alice".into()),
                names: ProxyNames::Proxy,
            },
            last_check: None,
        }
    }

    #[test]
    fn proxies_are_saved_loaded_updated_and_deleted_under_lock() {
        let dir = tempfile::tempdir().unwrap();
        let store = FsProxyStore::new(Layout::new(dir.path()));
        assert!(store.list().unwrap().is_empty());

        let (a, mut b) = (sample(1, "1.2.3.4", 1080), sample(2, "5.6.7.8", 8080));
        {
            let _lock = store.lock().unwrap();
            store.save(&a).unwrap();
            store.save(&b).unwrap();
            assert_eq!(store.load(&a.id).unwrap(), Some(a.clone()));
        }
        assert!(dir.path().join(PROXIES_LOCK).exists());

        b.name = Some("Updated".into());
        store.save(&b).unwrap();
        assert_eq!(store.list().unwrap(), vec![a.clone(), b.clone()]);

        store.delete(&a.id).unwrap();
        assert_eq!(store.list().unwrap(), vec![b]);
        assert_eq!(store.load(&a.id).unwrap(), None);
    }

    #[test]
    fn proxy_passwords_live_in_vault_not_in_proxies_json() {
        let dir = tempfile::tempdir().unwrap();
        let vault = FileVault::new(dir.path().join("vault"));
        let id = sample(3, "1.2.3.4", 1080).id;
        let secrets = ProxySecrets {
            password: Some("s3cret".into()),
        };
        ProxyVault::set(&vault, &id, &secrets).unwrap();
        assert_eq!(ProxyVault::get(&vault, &id).unwrap(), secrets);
        ProxyVault::set(&vault, &id, &ProxySecrets::default()).unwrap();
        assert!(ProxyVault::get(&vault, &id).unwrap().is_empty());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn local_vault_stores_proxy_secrets_in_vault_enc() {
        use crate::local_vault::tests::{MockKeys, NoLegacy};
        use crate::local_vault::{LocalVault, VAULT_FILE};
        use std::sync::Arc;
        let dir = tempfile::tempdir().unwrap();
        let vault = LocalVault::with_backends(
            dir.path().to_path_buf(),
            "0011223344556677".into(),
            false,
            Arc::new(MockKeys::default()),
            Arc::new(NoLegacy),
        );
        let id = sample(7, "1.2.3.4", 1080).id;
        let secrets = ProxySecrets {
            password: Some("enc-pw".into()),
        };
        ProxyVault::set(&vault, &id, &secrets).unwrap();
        assert!(dir.path().join(VAULT_FILE).exists());
        assert_eq!(ProxyVault::get(&vault, &id).unwrap(), secrets);
        ProxyVault::set(&vault, &id, &ProxySecrets::default()).unwrap();
        assert!(ProxyVault::get(&vault, &id).unwrap().is_empty());
    }

    #[test]
    fn proxy_lock_never_collides_with_a_profile_named_proxies() {
        use crate::profiles::FsProfiles;
        use anclav_app::ProfileStore;
        use anclav_domain::ProfileId;

        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        let proxies = FsProxyStore::new(layout.clone());
        let profiles = FsProfiles::new(layout);
        let id = ProfileId::try_from("proxies").unwrap();

        let _proxy_lock = proxies.lock().unwrap();
        let _profile_lock = profiles.lock(&id).unwrap();
    }
}
