//! The person's servers (ADR 0019): `servers.json` in the data directory, and
//! each one's pinned host key in `servers/<id>.known_hosts` next to it. Their
//! secrets (a key the app made, the route's password or keys) are in the chosen
//! secret store (ADR 0021), one item per server (service `anclav.server`).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use anclav_app::{AdapterError, ServerStore, ServerVault};
use anclav_domain::{Server, ServerId, ServerSecrets};

use crate::json;
use crate::layout::Layout;
use crate::locked;
use crate::vault::FileVault;
#[cfg(target_os = "macos")]
use crate::vault::KeychainVault;

type Result<T> = std::result::Result<T, AdapterError>;

/// Keychain items of the servers: this service, `<scope>.<server id>` as the account.
pub const SERVER_SERVICE: &str = "anclav.server";
const SERVERS_FILE: &str = "servers.json";
const SERVERS_LOCK: &str = "servers.lock";
const SERVERS_DIR: &str = "servers";

#[derive(Debug, Clone)]
pub struct FsServers {
    layout: Layout,
}

/// The folder of a machine's run folder where its server links keep Tor's state.
const LINK_TOR: &str = "link-tor";

impl FsServers {
    pub fn new(layout: Layout) -> Self {
        Self { layout }
    }

    fn file(&self) -> PathBuf {
        self.layout.home().join(SERVERS_FILE)
    }

    fn lock_file(&self) -> PathBuf {
        self.layout.home().join(SERVERS_LOCK)
    }

    /// The server's pinned host key, in the app's data, never `~/.ssh`.
    /// Where a server's Tor route keeps Tor's state; removed with the server.
    pub fn tor_state(&self, id: &ServerId) -> PathBuf {
        self.known_hosts(id).with_extension("tor")
    }

    /// Where machine `run_dir`'s server link keeps Tor's state for server `id`
    /// (ADR 0034 §4): in the machine's run folder, so it goes with the machine,
    /// and with the server ([`ServerStore::delete`]).
    pub fn link_tor_state(run_dir: &Path, id: &ServerId) -> PathBuf {
        run_dir.join(LINK_TOR).join(id.as_str())
    }

    pub fn known_hosts(&self, id: &ServerId) -> PathBuf {
        self.layout
            .home()
            .join(SERVERS_DIR)
            .join(format!("{id}.known_hosts"))
    }
}

impl ServerStore for FsServers {
    fn list(&self) -> Result<Vec<Server>> {
        Ok(json::read(&self.file())?.unwrap_or_default())
    }

    fn save(&self, server: &Server) -> Result<()> {
        json::private_dir(&self.layout.home().join(SERVERS_DIR))?;
        locked::update(
            self.layout.home(),
            &self.lock_file(),
            &self.file(),
            |all: &mut Vec<Server>| {
                match all.iter_mut().find(|s| s.id == server.id) {
                    Some(kept) => *kept = server.clone(),
                    None => all.push(server.clone()),
                }
                ((), true)
            },
        )?;
        Ok(())
    }

    fn update(&self, id: &ServerId, change: &mut dyn FnMut(&mut Server)) -> Result<Option<Server>> {
        Ok(locked::update(
            self.layout.home(),
            &self.lock_file(),
            &self.file(),
            |all: &mut Vec<Server>| match all.iter_mut().find(|s| &s.id == id) {
                Some(kept) => {
                    change(kept);
                    (Some(kept.clone()), true)
                }
                None => (None, false),
            },
        )?)
    }

    fn update_all(&self, change: &mut dyn FnMut(&mut Vec<Server>) -> bool) -> Result<()> {
        locked::update(
            self.layout.home(),
            &self.lock_file(),
            &self.file(),
            |all: &mut Vec<Server>| ((), change(all)),
        )?;
        Ok(())
    }

    fn delete(&self, id: &ServerId) -> Result<()> {
        locked::update(
            self.layout.home(),
            &self.lock_file(),
            &self.file(),
            |all: &mut Vec<Server>| {
                all.retain(|s| &s.id != id);
                ((), true)
            },
        )?;
        match fs::remove_file(self.known_hosts(id)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
        // The machines' links' Tor state for it.
        if let Ok(runs) = fs::read_dir(self.layout.runs()) {
            for run in runs.flatten() {
                let _ = fs::remove_dir_all(Self::link_tor_state(&run.path(), id));
            }
        }
        // The Tor state of its route, when it had one.
        match fs::remove_dir_all(self.tor_state(id)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        }
    }
}

#[cfg(target_os = "macos")]
impl ServerVault for KeychainVault {
    fn get(&self, id: &ServerId) -> Result<ServerSecrets> {
        crate::vault::keychain::read_item(SERVER_SERVICE, &self.scoped(id.as_str()))
    }

    fn set(&self, id: &ServerId, secrets: &ServerSecrets) -> Result<()> {
        let account = self.scoped(id.as_str());
        if secrets.is_empty() {
            return crate::vault::keychain::forget_item(SERVER_SERVICE, &account);
        }
        crate::vault::keychain::write_item(SERVER_SERVICE, &account, secrets)
    }
}

/// `server-<id>.json` beside the exits' files: tests only.
impl ServerVault for FileVault {
    fn get(&self, id: &ServerId) -> Result<ServerSecrets> {
        Ok(json::read(&self.file(&format!("server-{id}")))
            .map_err(|_| "kept secrets are unreadable")?
            .unwrap_or_default())
    }

    fn set(&self, id: &ServerId, secrets: &ServerSecrets) -> Result<()> {
        let path = self.file(&format!("server-{id}"));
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
    use anclav_domain::{KeyName, PrivateKey, SSH_PORT, ServerHost, ServerKey, ServerName, ServerUser};
    use rand::SeedableRng;

    fn server(seed: u64) -> Server {
        Server::new(
            ServerId::generate(&mut rand::rngs::StdRng::seed_from_u64(seed)),
            ServerName::try_from("box").unwrap(),
            ServerHost::try_from("example.com").unwrap(),
            SSH_PORT,
            ServerUser::try_from("me").unwrap(),
            ServerKey::Own(KeyName::try_from("id_ed25519").unwrap()),
        )
    }

    #[test]
    fn servers_are_kept_changed_and_forgotten() {
        let dir = tempfile::tempdir().unwrap();
        let store = FsServers::new(Layout::new(dir.path()));
        assert!(store.list().unwrap().is_empty());
        let (a, mut b) = (server(1), server(2));
        store.save(&a).unwrap();
        store.save(&b).unwrap();
        assert!(dir.path().join(SERVERS_LOCK).exists());
        b.auto_start = false;
        store.save(&b).unwrap();
        assert_eq!(store.list().unwrap(), vec![a.clone(), b.clone()]);
        fs::write(store.known_hosts(&a.id), "host key").unwrap();
        fs::create_dir_all(store.tor_state(&a.id).join("state")).unwrap();
        let machine = dir.path().join("run").join("0123456789ab");
        let link_tor = FsServers::link_tor_state(&machine, &a.id);
        fs::create_dir_all(&link_tor).unwrap();
        store.delete(&a.id).unwrap();
        assert_eq!(store.list().unwrap(), vec![b]);
        assert!(!store.known_hosts(&a.id).exists());
        assert!(!store.tor_state(&a.id).exists(), "its Tor state goes too");
        assert!(!link_tor.exists(), "and its machines' links' Tor state for it");
    }

    #[test]
    fn a_servers_secrets_go_to_the_vault_not_the_list() {
        let dir = tempfile::tempdir().unwrap();
        let vault = FileVault::new(dir.path().join("vault"));
        let id = server(3).id;
        let kept = ServerSecrets {
            key: Some(PrivateKey("private".into())),
            ..ServerSecrets::default()
        };
        vault.set(&id, &kept).unwrap();
        assert_eq!(ServerVault::get(&vault, &id).unwrap(), kept);
        vault.set(&id, &ServerSecrets::default()).unwrap();
        assert!(ServerVault::get(&vault, &id).unwrap().is_empty());
    }
}
