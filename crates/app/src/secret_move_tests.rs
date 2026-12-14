use std::cell::Cell;
use std::rc::Rc;

use anclav_domain::{
    ExitSecrets, KeyName, PrivateKey, ProfileSecrets, ProxyId, ProxyKind, ProxyNames, ProxySecrets,
    PublicProxy, SSH_PORT, SavedProxy, Server, ServerHost, ServerKey, ServerName, ServerUser, VaultId,
};
use rand::SeedableRng;

use super::*;
use crate::fakes::{FakeProxies, FakeSecrets, FakeServers, FakeStore, FakeVault};
use crate::ports::PortResult;
use crate::secret_store::{SecretStore, StoreError, StoreKind, StoreState, StoreStatus};

fn key(seed: u64) -> VaultId {
    VaultId::generate(&mut rand::rngs::StdRng::seed_from_u64(seed))
}

fn secrets(password: &str) -> ProfileSecrets {
    ProfileSecrets {
        exit: ExitSecrets {
            proxy_password: Some(password.into()),
            ..ExitSecrets::default()
        },
        ..ProfileSecrets::default()
    }
}

fn items(keys: &[&VaultId]) -> Vec<MoveItem> {
    keys.iter()
        .map(|k| MoveItem {
            key: MoveKey::Profile((*k).clone()),
            name: None,
        })
        .collect()
}

/// A store of both kinds of secrets, whose `set` fails for one profile, or whose
/// every call reports it locked. Its place is its own unless `place` names one;
/// a `twin` keeps its items in the same storage under another place.
#[derive(Debug, Default)]
struct Store {
    profiles: Rc<FakeVault>,
    servers: Rc<FakeSecrets>,
    fail_on: Option<VaultId>,
    locked: Cell<bool>,
    place: String,
    finished: Cell<bool>,
}

impl Store {
    fn twin(&self) -> Self {
        Self {
            profiles: Rc::clone(&self.profiles),
            servers: Rc::clone(&self.servers),
            ..Self::default()
        }
    }
    fn get(&self, key: &VaultId) -> ProfileSecrets {
        SecretVault::get(self, key).unwrap()
    }
    fn put(&self, key: &VaultId, secrets: &ProfileSecrets) {
        SecretVault::set(&*self.profiles, key, secrets).unwrap();
    }
}

impl SecretVault for Store {
    fn get(&self, key: &VaultId) -> PortResult<ProfileSecrets> {
        if self.locked.get() {
            return Err(Box::new(StoreError::Locked(StoreKind::Bitwarden)));
        }
        SecretVault::get(&*self.profiles, key)
    }
    fn set(&self, key: &VaultId, secrets: &ProfileSecrets) -> PortResult<()> {
        if self.fail_on.as_ref() == Some(key) && !secrets.is_empty() {
            return Err("full".into());
        }
        SecretVault::set(&*self.profiles, key, secrets)
    }
    fn keys(&self) -> PortResult<Vec<VaultId>> {
        self.profiles.keys()
    }
}

impl ServerVault for Store {
    fn get(&self, id: &ServerId) -> PortResult<ServerSecrets> {
        self.servers.get(id)
    }
    fn set(&self, id: &ServerId, secrets: &ServerSecrets) -> PortResult<()> {
        self.servers.set(id, secrets)
    }
}

impl ProxyVault for Store {
    fn get(&self, id: &ProxyId) -> PortResult<ProxySecrets> {
        ProxyVault::get(&*self.profiles, id)
    }
    fn set(&self, id: &ProxyId, secrets: &ProxySecrets) -> PortResult<()> {
        ProxyVault::set(&*self.profiles, id, secrets)
    }
}

impl SecretStore for Store {
    fn kind(&self) -> StoreKind {
        StoreKind::Keychain
    }
    fn status(&self) -> StoreStatus {
        StoreStatus {
            kind: StoreKind::Keychain,
            version: None,
            state: StoreState::Ready,
        }
    }
    fn unlock(&self, _: Option<&str>) -> PortResult<()> {
        Ok(())
    }
    fn place(&self) -> PortResult<String> {
        Ok(if self.place.is_empty() {
            format!("{:p}", std::ptr::from_ref(self))
        } else {
            self.place.clone()
        })
    }
    fn finish_move_out(&self) -> PortResult<()> {
        self.finished.set(true);
        Ok(())
    }
}

#[test]
fn one_place_under_another_name_is_refused() {
    let from = Store {
        place: "vault-1".into(),
        ..Store::default()
    };
    let to = Store {
        place: "vault-1".into(),
        ..Store::default()
    };
    from.put(&key(1), &secrets("a"));
    let e = move_secrets(&from, &to, &items(&[&key(1)]), || Ok(()), |_, _| {}).unwrap_err();
    assert!(matches!(e, AppError::SamePlace), "{e:?}");
    assert_eq!(from.get(&key(1)), secrets("a"));
}

#[test]
fn a_second_name_for_one_place_never_loses_the_secrets() {
    // The places look different, yet both hold the same items (a collection's
    // items shown in a folder too): removing the "old" copies would remove the
    // only ones.
    let from = Store::default();
    let to = from.twin();
    let (a, b) = (key(1), key(2));
    from.put(&a, &secrets("a"));
    from.put(&b, &secrets("b"));
    let done = move_secrets(&from, &to, &items(&[&a, &b]), || Ok(()), |_, _| {}).unwrap();
    assert!(done.shared_items && done.lost.is_empty(), "{done:?}");
    assert!(!from.finished.get(), "never finish_move_out on shared items");
    assert_eq!(done.left_in_old.len(), 2);
    assert_eq!((to.get(&a), to.get(&b)), (secrets("a"), secrets("b")));
}

#[test]
fn a_move_copies_profiles_and_servers_switches_then_empties_the_old_store() {
    let (from, to) = (Store::default(), Store::default());
    let (a, b) = (key(1), key(2));
    from.put(&a, &secrets("a"));
    from.put(&b, &secrets("b"));
    let server = Server::new(
        ServerId::generate(&mut rand::rngs::StdRng::seed_from_u64(3)),
        ServerName::try_from("box").unwrap(),
        ServerHost::try_from("example.com").unwrap(),
        SSH_PORT,
        ServerUser::try_from("me").unwrap(),
        ServerKey::Own(KeyName::try_from("id_ed25519").unwrap()),
    );
    let made = ServerSecrets {
        key: Some(PrivateKey("-----BEGIN OPENSSH PRIVATE KEY-----".into())),
        ..ServerSecrets::default()
    };
    ServerVault::set(&from, &server.id, &made).unwrap();
    let servers = FakeServers::default();
    servers.0.borrow_mut().push(server.clone());
    let proxies = FakeProxies::default();
    let saved_proxy = SavedProxy {
        id: ProxyId::generate(&mut rand::rngs::StdRng::seed_from_u64(4)),
        name: Some("EU".into()),
        kind: ProxyKind::Socks5,
        proxy: PublicProxy {
            host: "1.2.3.4".into(),
            port: 1080,
            user: Some("u".into()),
            names: ProxyNames::Proxy,
        },
        last_check: None,
    };
    proxies.save(&saved_proxy).unwrap();
    let proxy_pw = ProxySecrets {
        password: Some("proxypw".into()),
    };
    ProxyVault::set(&from, &saved_proxy.id, &proxy_pw).unwrap();
    let listed = secrets_to_move(&FakeStore::default(), &servers, &proxies, &from).unwrap();
    assert_eq!(listed.len(), 4, "both profiles, the server, and the saved proxy");
    assert_eq!(listed[2].name.as_deref(), Some("box"));
    assert_eq!(listed[3].name.as_deref(), Some("EU"));

    let switched = Cell::new(false);
    let mut steps = Vec::new();
    let done = move_secrets(
        &from,
        &to,
        &listed,
        || {
            switched.set(true);
            Ok(())
        },
        |k, s| steps.push((k.clone(), s)),
    )
    .unwrap();
    assert_eq!(
        done,
        Moved {
            moved: 4,
            ..Moved::default()
        }
    );
    assert!(switched.get());
    assert_eq!((to.get(&a), to.get(&b)), (secrets("a"), secrets("b")));
    assert_eq!(ServerVault::get(&to, &server.id).unwrap(), made);
    assert_eq!(ProxyVault::get(&to, &saved_proxy.id).unwrap(), proxy_pw);
    assert!(
        SecretVault::keys(&from).unwrap().is_empty(),
        "the old store keeps nothing"
    );
    assert!(ServerVault::get(&from, &server.id).unwrap().is_empty());
    assert!(ProxyVault::get(&from, &saved_proxy.id).unwrap().is_empty());
    assert!(from.finished.get(), "finish_move_out runs after verified cleanup");
    assert_eq!(steps.iter().filter(|(_, s)| *s == MoveStep::Copied).count(), 4);
}

#[test]
fn a_failure_puts_the_new_store_back_and_leaves_the_old_one_in_use() {
    let from = Store::default();
    let (a, b) = (key(1), key(2));
    let to = Store {
        fail_on: Some(b.clone()),
        ..Store::default()
    };
    // What the new store held under `a` before (a half-done earlier move) comes back.
    to.put(&a, &secrets("older"));
    from.put(&a, &secrets("a"));
    from.put(&b, &secrets("b"));
    let switched = Cell::new(false);
    let mut steps = Vec::new();
    let e = move_secrets(
        &from,
        &to,
        &items(&[&a, &b]),
        || {
            switched.set(true);
            Ok(())
        },
        |k, s| steps.push((k.clone(), s)),
    )
    .unwrap_err();
    assert!(
        matches!(&e, AppError::NotMoved { unrestored, .. } if unrestored.is_empty()),
        "{e:?}"
    );
    assert!(!switched.get(), "the old store stays in use");
    assert!(!from.finished.get(), "never finish_move_out on failure");
    assert_eq!(to.get(&a), secrets("older"));
    assert!(to.get(&b).is_empty());
    assert_eq!((from.get(&a), from.get(&b)), (secrets("a"), secrets("b")));
    assert!(steps.contains(&(MoveKey::Profile(b), MoveStep::Failed)));
    assert!(steps.contains(&(MoveKey::Profile(a), MoveStep::Undone)));
}

#[test]
fn a_switch_that_fails_undoes_the_copies() {
    let (from, to) = (Store::default(), Store::default());
    let a = key(1);
    from.put(&a, &secrets("a"));
    let e = move_secrets(&from, &to, &items(&[&a]), || Err("disk full".into()), |_, _| {}).unwrap_err();
    assert!(matches!(e, AppError::NotMoved { .. }));
    assert!(SecretVault::keys(&to).unwrap().is_empty());
    assert_eq!(from.get(&a), secrets("a"));
}

#[test]
fn a_locked_store_is_a_typed_error_not_a_raw_one() {
    let (from, to) = (Store::default(), Store::default());
    let a = key(1);
    from.put(&a, &secrets("a"));
    to.locked.set(true);
    let e = move_secrets(&from, &to, &items(&[&a]), || Ok(()), |_, _| {}).unwrap_err();
    assert!(
        matches!(&e, AppError::NotMoved { cause, .. }
            if matches!(**cause, AppError::Store(StoreError::Locked(StoreKind::Bitwarden)))),
        "{e:?}"
    );
}

#[test]
fn store_names_read_back() {
    for kind in StoreKind::ALL {
        assert_eq!(kind.as_str().parse::<StoreKind>(), Ok(kind));
    }
    assert!("op".parse::<StoreKind>().is_err());
}
