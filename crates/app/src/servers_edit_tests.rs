//! Unit tests for `ServersService::update` (`servers_edit.rs`).

use anclav_domain::{Arch, Exit, Location, ServerHealth, ServerKey};
use rand::SeedableRng;
use rand::rngs::StdRng;

use super::*;
use crate::fakes::{FakeHost, FakeRemote, FakeSecrets, FakeServers, FakeStore, FakeVault};
use crate::ports::PortResult;
use crate::profiles::ProfileService;
use crate::servers::NewServer;
use anclav_domain::EntryRoute;

const GOOD: &str = "os=Linux\nmachine=x86_64\nkernel=6.8.0\nkvm=usable\nfree_kib=209715200\n\
                    systemd_user=yes\ngocryptfs=yes\nlinger=yes\n";

fn req(name: &str, host: &str, port: u16, user: &str, key: Option<KeyChoice>) -> UpdateServer {
    UpdateServer {
        name: name.into(),
        host: host.into(),
        port,
        user: user.into(),
        key,
    }
}

#[derive(Default)]
struct World {
    profiles: FakeStore,
    servers: FakeServers,
    remote: FakeRemote,
    secrets: FakeSecrets,
}

impl World {
    fn svc(&self) -> ServersService<'_, FakeStore, FakeServers, FakeRemote, FakeSecrets> {
        ServersService {
            profiles: &self.profiles,
            servers: &self.servers,
            remote: &self.remote,
            vault: &self.secrets,
        }
    }

    fn add_checked(&self, key: KeyChoice, route: Exit) -> Server {
        let new = NewServer {
            name: "prod".into(),
            host: "box.example.com".into(),
            port: 22,
            user: "deploy".into(),
            key,
            route,
            via: None,
        };
        let added = self.svc().add(new, &mut StdRng::seed_from_u64(7)).unwrap();
        *self.remote.probe.borrow_mut() = GOOD.into();
        self.svc().check(&added.id).unwrap()
    }

    fn add_profile(&self, server_id: &ServerId, name: &str) {
        let vault = FakeVault::default();
        let profiles = ProfileService::new(&self.profiles, &FakeHost, &vault);
        let device = profiles.draw(&mut StdRng::seed_from_u64(1));
        profiles
            .create_with(
                name,
                device,
                profiles.new_resources(),
                Location::Server(server_id.clone()),
            )
            .unwrap();
    }
}

#[test]
fn rename_only_and_same_own_key_preserve_health_arch_connection_and_host_key() {
    let w = World::default();
    let checked = w.add_checked(KeyChoice::Own("id_ed25519".into()), Exit::System);
    assert!(checked.usable());
    assert_eq!(checked.arch, Some(Arch::X86_64));

    let renamed = w
        .svc()
        .update(
            &checked.id,
            req("  eu-west-1  ", "box.example.com", 22, "deploy", None),
            &EntryRoute::Off,
        )
        .unwrap();
    assert_eq!(renamed.name.as_str(), "eu-west-1");
    assert_eq!(renamed.health, checked.health);
    assert_eq!(renamed.arch, Some(Arch::X86_64));
    assert_eq!(renamed.key, checked.key);
    assert!(w.remote.closed.borrow().is_empty());
    assert!(w.remote.forgotten_host_keys.borrow().is_empty());

    // Re-saving the exact same Own key is a no-op on connection and health; blank name falls back to host.
    let same_key = w
        .svc()
        .update(
            &checked.id,
            req(
                "   ",
                "box.example.com",
                22,
                "deploy",
                Some(KeyChoice::Own("id_ed25519".into())),
            ),
            &EntryRoute::Off,
        )
        .unwrap();
    assert_eq!(same_key.name.as_str(), "box.example.com");
    assert_eq!(same_key.health, checked.health);
    assert_eq!(same_key.arch, Some(Arch::X86_64));
    assert!(w.remote.closed.borrow().is_empty());
    assert!(w.remote.forgotten_host_keys.borrow().is_empty());
}

#[test]
fn host_or_port_change_disconnects_forgets_host_key_and_resets_arch_and_health() {
    let w = World::default();
    let checked = w.add_checked(KeyChoice::Own("id_ed25519".into()), Exit::System);
    let confirmed = Some("SHA256:pinned".to_owned());
    w.svc()
        .change(&checked.id, |s| s.host_key_confirmed.clone_from(&confirmed))
        .unwrap();

    let moved_host = w
        .svc()
        .update(
            &checked.id,
            req("prod", "new.example.com", 22, "deploy", None),
            &EntryRoute::Off,
        )
        .unwrap();
    assert_eq!(moved_host.host.as_str(), "new.example.com");
    assert_eq!(moved_host.health, ServerHealth::Unchecked);
    assert_eq!(moved_host.arch, None);
    assert_eq!(
        moved_host.host_key_confirmed, None,
        "a new address is confirmed anew"
    );
    assert_eq!(*w.remote.closed.borrow(), vec![checked.id.clone()]);
    assert_eq!(*w.remote.forgotten_host_keys.borrow(), vec![checked.id.clone()]);

    let rechecked = w.svc().check(&checked.id).unwrap();
    assert_eq!(rechecked.arch, Some(Arch::X86_64));
    let moved_port = w
        .svc()
        .update(
            &checked.id,
            req("prod", "new.example.com", 2222, "deploy", None),
            &EntryRoute::Off,
        )
        .unwrap();
    assert_eq!(moved_port.port.get(), 2222);
    assert_eq!(moved_port.health, ServerHealth::Unchecked);
    assert_eq!(moved_port.arch, None);
    assert_eq!(w.remote.closed.borrow().len(), 2);
    assert_eq!(w.remote.forgotten_host_keys.borrow().len(), 2);
}

#[test]
fn user_change_disconnects_and_resets_health_without_forgetting_host_key() {
    let w = World::default();
    let checked = w.add_checked(KeyChoice::Own("id_ed25519".into()), Exit::System);

    let updated = w
        .svc()
        .update(
            &checked.id,
            req("prod", "box.example.com", 22, "anclav", None),
            &EntryRoute::Off,
        )
        .unwrap();
    assert_eq!(updated.user.as_str(), "anclav");
    assert_eq!(updated.health, ServerHealth::Unchecked);
    assert_eq!(updated.arch, Some(Arch::X86_64));
    assert_eq!(*w.remote.closed.borrow(), vec![checked.id]);
    assert!(w.remote.forgotten_host_keys.borrow().is_empty());
}

#[test]
fn endpoint_or_user_change_is_refused_while_profiles_live_there_but_rename_and_key_rotation_work() {
    let w = World::default();
    let checked = w.add_checked(KeyChoice::Own("id_ed25519".into()), Exit::System);
    w.add_profile(&checked.id, "Night");

    for attempt in [
        req("prod", "other.example.com", 22, "deploy", None),
        req("prod", "box.example.com", 2222, "deploy", None),
        req("prod", "box.example.com", 22, "anclav", None),
    ] {
        let err = w
            .svc()
            .update(&checked.id, attempt, &EntryRoute::Off)
            .unwrap_err();
        assert!(
            matches!(&err, AppError::ServerInUse { profiles, .. } if profiles == &["Night".to_owned()]),
            "{err:?}"
        );
    }
    assert!(w.remote.closed.borrow().is_empty());
    assert!(w.remote.forgotten_host_keys.borrow().is_empty());

    let renamed = w
        .svc()
        .update(
            &checked.id,
            req("prod-renamed", "box.example.com", 22, "deploy", None),
            &EntryRoute::Off,
        )
        .unwrap();
    assert_eq!(renamed.name.as_str(), "prod-renamed");

    let rotated = w
        .svc()
        .update(
            &checked.id,
            req(
                "prod-renamed",
                "box.example.com",
                22,
                "deploy",
                Some(KeyChoice::Generate),
            ),
            &EntryRoute::Off,
        )
        .unwrap();
    assert!(matches!(rotated.key, ServerKey::Keychain(_)));
    assert_eq!(rotated.health, ServerHealth::Unchecked);
}

#[test]
fn key_switch_updates_vault_while_preserving_route_secrets() {
    let w = World::default();
    let route: Exit = "socks5://alice:s3cret@10.0.0.9:1080".parse().unwrap();
    let checked = w.add_checked(KeyChoice::Own("id_ed25519".into()), route.clone());

    let generated = w
        .svc()
        .update(
            &checked.id,
            req("prod", "box.example.com", 22, "deploy", Some(KeyChoice::Generate)),
            &EntryRoute::Off,
        )
        .unwrap();
    assert!(matches!(generated.key, ServerKey::Keychain(_)));
    assert_eq!(generated.health, ServerHealth::Unchecked);
    assert_eq!(*w.remote.closed.borrow(), vec![checked.id.clone()]);
    assert!(w.remote.forgotten_host_keys.borrow().is_empty());
    let kept = w.secrets.0.borrow().get(&checked.id).cloned().unwrap();
    assert!(kept.key.is_some());
    assert_eq!(kept.route.proxy_password.as_deref(), Some("s3cret"));
    assert_eq!(w.svc().route(&checked.id).unwrap(), route);

    let switched_own = w
        .svc()
        .update(
            &checked.id,
            req(
                "prod",
                "box.example.com",
                22,
                "deploy",
                Some(KeyChoice::Own("id_rsa".into())),
            ),
            &EntryRoute::Off,
        )
        .unwrap();
    assert_eq!(
        switched_own.key,
        ServerKey::Own(KeyName::try_from("id_rsa").unwrap())
    );
    let kept = w.secrets.0.borrow().get(&checked.id).cloned().unwrap();
    assert!(kept.key.is_none());
    assert_eq!(kept.route.proxy_password.as_deref(), Some("s3cret"));
    assert_eq!(w.svc().route(&checked.id).unwrap(), route);
}

#[test]
fn save_failure_rolls_back_vault_and_preserves_connection_and_host_key() {
    struct FailingSave(FakeServers);
    impl ServerStore for FailingSave {
        fn list(&self) -> PortResult<Vec<Server>> {
            self.0.list()
        }
        fn save(&self, _: &Server) -> PortResult<()> {
            Err("simulated disk full".into())
        }
        fn update(&self, _: &ServerId, _: &mut dyn FnMut(&mut Server)) -> PortResult<Option<Server>> {
            Err("simulated disk full".into())
        }
        fn delete(&self, id: &ServerId) -> PortResult<()> {
            self.0.delete(id)
        }
    }

    let w = World::default();
    let route: Exit = "socks5://alice:s3cret@10.0.0.9:1080".parse().unwrap();
    let checked = w.add_checked(KeyChoice::Own("id_ed25519".into()), route);
    let before_secrets = w.secrets.0.borrow().get(&checked.id).cloned().unwrap();

    let failing_store = FailingSave(w.servers);
    let svc = ServersService {
        profiles: &w.profiles,
        servers: &failing_store,
        remote: &w.remote,
        vault: &w.secrets,
    };
    let err = svc
        .update(
            &checked.id,
            req(
                "prod",
                "moved.example.com",
                2222,
                "deploy",
                Some(KeyChoice::Generate),
            ),
            &EntryRoute::Off,
        )
        .unwrap_err();
    assert!(
        matches!(
            err,
            AppError::Adapter {
                step: "save the server",
                ..
            }
        ),
        "{err:?}"
    );
    let after_secrets = w.secrets.0.borrow().get(&checked.id).cloned().unwrap();
    assert_eq!(after_secrets.key.is_some(), before_secrets.key.is_some());
    assert_eq!(
        after_secrets.route.proxy_password,
        before_secrets.route.proxy_password
    );
    assert!(w.remote.closed.borrow().is_empty());
    assert!(w.remote.forgotten_host_keys.borrow().is_empty());
    assert_eq!(svc.get(&checked.id).unwrap(), checked);
}

#[test]
fn invalid_inputs_fail_before_disconnecting_or_mutating() {
    let w = World::default();
    let checked = w.add_checked(KeyChoice::Own("id_ed25519".into()), Exit::System);

    assert!(matches!(
        w.svc().update(
            &checked.id,
            req("prod", "-oProxyCommand=evil", 22, "deploy", None),
            &EntryRoute::Off
        ),
        Err(AppError::Server(ServerError::Host))
    ));
    assert!(matches!(
        w.svc().update(
            &checked.id,
            req("prod", "box.example.com", 0, "deploy", None),
            &EntryRoute::Off
        ),
        Err(AppError::Server(ServerError::Port))
    ));
    assert!(matches!(
        w.svc().update(
            &checked.id,
            req(
                "prod",
                "box.example.com",
                22,
                "deploy",
                Some(KeyChoice::Own("../bad".into()))
            ),
            &EntryRoute::Off
        ),
        Err(AppError::Server(ServerError::KeyName))
    ));
    assert!(w.remote.closed.borrow().is_empty());
    assert!(w.remote.forgotten_host_keys.borrow().is_empty());
    assert_eq!(w.svc().get(&checked.id).unwrap(), checked);
}
