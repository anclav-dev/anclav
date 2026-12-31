use std::cell::RefCell;
use std::path::Path;

use anclav_domain::{
    Credentials, EntryConfig, EntryRoute, Exit, Harness, HostOutcome, NeededBy, Profile, Proxy, ProxyNames,
    Reached, ServerId,
};
use rand::SeedableRng;
use rand::rngs::StdRng;

use super::*;
use crate::entry::{BootEntry, ProfileEntryChoice, save_default_entry, set_profile_entry};
use crate::fakes::{FakeHost, FakeStore, FakeVault};
use crate::ports::PortResult;
use crate::profiles::ProfileService;

/// One ask: the entry, the exit, and the hosts with their ports.
type Asked = (BootEntry, Exit, Vec<(String, u16)>);

/// An exit that refuses one host and remembers what it was asked with.
#[derive(Default)]
struct FakeExit {
    asked: RefCell<Vec<Asked>>,
}

impl ExitReachability for FakeExit {
    fn reach(&self, entry: &BootEntry, exit: &Exit, hosts: &[(String, u16)]) -> PortResult<Vec<Reached>> {
        self.asked
            .borrow_mut()
            .push((entry.clone(), exit.clone(), hosts.to_vec()));
        Ok(hosts
            .iter()
            .map(|(h, _)| Reached {
                outcome: if h == "api.anthropic.com" {
                    HostOutcome::Refused
                } else {
                    HostOutcome::Open
                },
                why: None,
                detail: None,
            })
            .collect())
    }
}

fn made(store: &FakeStore, vault: &FakeVault, exit: &str) -> Profile {
    let profiles = ProfileService::new(store, &FakeHost, vault);
    let p = profiles.create("Work", &mut StdRng::seed_from_u64(1)).unwrap();
    let p = profiles.set_exit(&p.id, &exit.parse().unwrap()).unwrap();
    let mut p = p;
    p.harnesses.insert(Harness::ClaudeCode, "1".into());
    store.save(&p).unwrap();
    p
}

#[test]
fn every_needed_host_is_asked_of_the_saved_exit_with_its_secrets() {
    let (store, vault, exits) = (FakeStore::default(), FakeVault::default(), FakeExit::default());
    let p = made(&store, &vault, "socks5://u:pw@proxy.example:1080");
    let svc = ReachService {
        servers: &crate::fakes::FakeServers::default(),
        store: &store,
        vault: &vault,
        exits: &exits,
        proxies: &crate::NoProxies,
    };
    let found = svc.check(&p.id).unwrap();
    let hosts = match &found {
        ExitReach::Checked(hosts) => hosts.as_slice(),
        _ => &[],
    };
    assert!(!hosts.is_empty(), "{found:?}");
    let asked = exits.asked.borrow();
    assert_eq!(asked[0].0, BootEntry::Direct);
    assert_eq!(
        asked[0].1,
        "socks5://u:pw@proxy.example:1080".parse::<Exit>().unwrap()
    );
    assert_eq!(asked[0].2[0], ("api.anthropic.com".to_owned(), 443));
    let refused: Vec<&str> = hosts
        .iter()
        .filter(|h| h.reached.outcome == HostOutcome::Refused)
        .map(|h| h.needed.host.as_str())
        .collect();
    assert_eq!(refused, ["api.anthropic.com"]);
    assert_eq!(hosts[0].needed.by, [NeededBy::Harness(Harness::ClaudeCode)]);
}

#[test]
fn no_exit_is_not_asked() {
    let (store, vault, exits) = (FakeStore::default(), FakeVault::default(), FakeExit::default());
    let p = made(&store, &vault, "none");
    let svc = ReachService {
        servers: &crate::fakes::FakeServers::default(),
        store: &store,
        vault: &vault,
        exits: &exits,
        proxies: &crate::NoProxies,
    };
    assert_eq!(svc.check(&p.id).unwrap(), ExitReach::NoExit);
    assert!(exits.asked.borrow().is_empty());
}

#[test]
fn nothing_installed_asks_nothing() {
    let (store, vault, exits) = (FakeStore::default(), FakeVault::default(), FakeExit::default());
    let mut p = made(&store, &vault, "system");
    p.harnesses.clear();
    store.save(&p).unwrap();
    let svc = ReachService {
        servers: &crate::fakes::FakeServers::default(),
        store: &store,
        vault: &vault,
        exits: &exits,
        proxies: &crate::NoProxies,
    };
    assert_eq!(svc.check(&p.id).unwrap(), ExitReach::Checked(Vec::new()));
    assert!(exits.asked.borrow().is_empty());
}

#[test]
fn reach_with_entry_resolves_default_custom_and_never_bypasses_ssh_entry() {
    let (store, vault, exits) = (FakeStore::default(), FakeVault::default(), FakeExit::default());
    let p = made(&store, &vault, "socks5://u:pw@exit.example:1080");
    let svc = ReachService {
        servers: &crate::fakes::FakeServers::default(),
        store: &store,
        vault: &vault,
        exits: &exits,
        proxies: &crate::NoProxies,
    };

    // Global default SOCKS5 entry with secret stored under VaultId::default_entry().
    let default_proxy = Proxy::new(
        "hop.example",
        9050,
        Some(Credentials {
            user: "entry-u".into(),
            password: "entry-pw".into(),
        }),
    )
    .unwrap()
    .with_names(ProxyNames::Proxy);
    let default_route = save_default_entry(&EntryConfig::Socks5(default_proxy.clone()), &vault).unwrap();
    svc.check_with_entry(&p.id, &default_route, None).unwrap();
    assert_eq!(exits.asked.borrow()[0].0, BootEntry::Socks5(default_proxy));

    // SSH server entry without a running socket MUST NOT call exits.reach (no direct fallback).
    let sid = ServerId::try_from("0123456789abcdef").unwrap();
    let ssh_default = EntryRoute::SshServer { server_id: sid };
    let before = exits.asked.borrow().len();
    let out = svc.check_with_entry(&p.id, &ssh_default, None).unwrap();
    assert_eq!(exits.asked.borrow().len(), before);
    let hosts = match &out {
        ExitReach::Checked(hosts) => hosts.as_slice(),
        _ => &[],
    };
    assert!(!hosts.is_empty(), "expected Checked, got {out:?}");
    assert!(
        hosts.iter().all(|h| h.reached.outcome == HostOutcome::ExitDown
            && h.reached.why.as_deref() == Some("entrySshDown"))
    );

    // SSH server entry WITH a socket path passes UnixSocks5 (never Direct).
    let sock = Path::new("/tmp/anclav-test/entry-ssh.sock");
    svc.check_with_entry(&p.id, &ssh_default, Some(sock)).unwrap();
    assert_eq!(
        exits.asked.borrow().last().unwrap().0,
        BootEntry::ssh_socket(sock.to_owned())
    );

    // Profile custom Tor override wins over global default.
    set_profile_entry(
        &store,
        &vault,
        &crate::NoProxies,
        &p.id,
        ProfileEntryChoice::Custom(EntryConfig::Tor { port: 9150 }),
    )
    .unwrap();
    svc.check_with_entry(&p.id, &ssh_default, None).unwrap();
    assert_eq!(
        exits.asked.borrow().last().unwrap().0,
        BootEntry::Tor {
            port: 9150,
            isolation: Some(p.id.as_str().to_owned()),
        }
    );
}

#[test]
fn reach_checks_ssh_exit_and_rejects_incompatible_entry() {
    let (store, vault, exits) = (FakeStore::default(), FakeVault::default(), FakeExit::default());
    let profiles = ProfileService::new(&store, &FakeHost, &vault);
    let mut p = profiles.create("SshWork", &mut StdRng::seed_from_u64(7)).unwrap();
    let host_key = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl";
    let private_key = "-----BEGIN OPENSSH PRIVATE KEY-----\n\
        b3BlbnNzaC1rZXktdjEAAAAABG5vbmUAAAAEbm9uZQAAAAAAAAABAAAAMwAAAAtzc2gtZW\n\
        QyNTUxOQAAACBfakeSecretKeyMaterialDoNotLeak0123456789ABCDEF=\n\
        -----END OPENSSH PRIVATE KEY-----\n";
    let ssh_exit = Exit::Ssh(Box::new(
        anclav_domain::SshExit::new(
            "jump.example.com",
            22,
            "deploy",
            host_key,
            ProxyNames::Proxy,
            private_key.into(),
            None,
        )
        .unwrap(),
    ));
    p = profiles.set_exit(&p.id, &ssh_exit).unwrap();
    p.harnesses.insert(Harness::ClaudeCode, "1".into());
    store.save(&p).unwrap();

    let svc = ReachService {
        servers: &crate::fakes::FakeServers::default(),
        store: &store,
        vault: &vault,
        exits: &exits,
        proxies: &crate::NoProxies,
    };
    let found = svc.check(&p.id).unwrap();
    assert!(
        matches!(found, ExitReach::Checked(ref h) if !h.is_empty()),
        "{found:?}"
    );
    assert_eq!(exits.asked.borrow()[0].1, ssh_exit);

    let err = svc
        .check_with_entry(&p.id, &EntryRoute::Tor { port: 9050 }, None)
        .unwrap_err();
    assert!(
        matches!(
            err,
            AppError::Entry {
                source: anclav_domain::EntryError::IncompatibleWithSshExit,
                ..
            }
        ),
        "{err:?}"
    );
}

#[test]
fn adding_a_route_to_the_jump_host_blocks_both_host_side_checks() {
    use crate::{ServerStore, fakes::FakeServers, resolve_profile_ip_quality_route};
    use anclav_domain::{
        KeyName, PublicExit, SSH_PORT, Server, ServerHost, ServerKey, ServerName, ServerUser, SshExit,
        SshJumpHost, TorConfig,
    };
    let (store, vault, exits, servers) = (
        FakeStore::default(),
        FakeVault::default(),
        FakeExit::default(),
        FakeServers::default(),
    );
    let p = made(&store, &vault, "socks5://proxy.example:1080");
    let pin = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl";
    let key = "-----BEGIN OPENSSH PRIVATE KEY-----\nb3BlbnNzaC1rZXktdjEAAAAABG5vbmU=\n-----END OPENSSH PRIVATE KEY-----\n";
    let mut target = SshExit::new(
        "target.internal",
        22,
        "alice",
        pin,
        ProxyNames::Proxy,
        key.into(),
        None,
    )
    .unwrap();
    target.jump = Some(Box::new(
        SshJumpHost::new("jump.example", 22, "bob", pin, key.into(), None).unwrap(),
    ));
    ProfileService::new(&store, &FakeHost, &vault)
        .set_exit(&p.id, &Exit::Ssh(Box::new(target)))
        .unwrap();
    let reach = ReachService {
        servers: &servers,
        store: &store,
        vault: &vault,
        exits: &exits,
        proxies: &crate::NoProxies,
    };
    let quality = || {
        resolve_profile_ip_quality_route(
            &p.id,
            &EntryRoute::Off,
            None,
            &servers,
            &store,
            &crate::NoProxies,
            &vault,
        )
    };
    assert!(quality().is_ok());
    assert!(matches!(reach.check(&p.id).unwrap(), ExitReach::Checked(_)));
    exits.asked.borrow_mut().clear();
    let mut server = Server::new(
        ServerId::try_from("00000000000000aa").unwrap(),
        ServerName::try_from("jump").unwrap(),
        ServerHost::try_from("jump.example").unwrap(),
        SSH_PORT,
        ServerUser::try_from("bob").unwrap(),
        ServerKey::Own(KeyName::try_from("id_ed25519").unwrap()),
    );
    server.route = PublicExit::Tor(TorConfig::default());
    servers.save(&server).unwrap();
    assert!(matches!(reach.check(&p.id).unwrap(), ExitReach::Tunnel));
    assert!(exits.asked.borrow().is_empty());
    assert!(quality().unwrap_err().to_string().contains("kept server"));
}
