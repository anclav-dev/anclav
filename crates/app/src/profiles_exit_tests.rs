use anclav_domain::{EntryError, EntryOverride, EntryRoute, Exit, PublicExit, TorConfig};
use rand::SeedableRng;
use rand::rngs::StdRng;

use super::*;
use crate::fakes::{FakeHost, FakeStore, FakeVault};

#[test]
fn set_exit_rejects_tor_when_custom_entry_hop_is_configured() {
    let (store, host, vault) = (FakeStore::default(), FakeHost, FakeVault::default());
    let svc = ProfileService::new(&store, &host, &vault);
    let mut p = svc.create("TorEntry", &mut StdRng::seed_from_u64(42)).unwrap();
    p.entry = EntryOverride::Custom(EntryRoute::Tor { port: 9050 });
    store.save(&p).unwrap();

    let err = svc.set_exit(&p.id, &Exit::Tor(TorConfig::default())).unwrap_err();
    assert!(
        matches!(
            err,
            AppError::Entry {
                source: EntryError::IncompatibleWithTorExit,
                ..
            }
        ),
        "{err:?}"
    );
    assert_eq!(svc.get(&p.id).unwrap().exit, PublicExit::None);
    assert!(vault.keys().unwrap().is_empty());
}

#[test]
fn a_new_exit_whose_profile_is_not_saved_leaves_the_old_exits_secrets() {
    let (store, host, vault) = (FakeStore::default(), FakeHost, FakeVault::default());
    let svc = ProfileService::new(&store, &host, &vault);
    let p = svc.create("Proxied", &mut StdRng::seed_from_u64(44)).unwrap();
    let a: Exit = "socks5://a:pass-a@a.example:1080".parse().unwrap();
    let p = svc.set_exit(&p.id, &a).unwrap();
    let key = p.vault_id.clone().unwrap();
    let before = SecretVault::get(&vault, &key).unwrap();

    *store.fail_save.borrow_mut() = true;
    let b: Exit = "socks5://b:pass-b@b.example:1080".parse().unwrap();
    assert!(svc.set_exit(&p.id, &b).is_err());
    *store.fail_save.borrow_mut() = false;

    assert_eq!(
        SecretVault::get(&vault, &key).unwrap(),
        before,
        "proxy A would get B's password"
    );
    assert_eq!(svc.exit(&svc.get(&p.id).unwrap()).unwrap(), a);
}

#[test]
fn direct_host_rejects_persona_user_change_exit_saved_exit_and_exit_pin() {
    let (store, host, vault) = (FakeStore::default(), FakeHost, FakeVault::default());
    let svc = ProfileService::new(&store, &host, &vault);
    let mut rng = StdRng::seed_from_u64(43);
    let p = svc
        .create_in_folder_with_options(
            "DirectGuard",
            svc.draw(&mut rng),
            svc.new_resources(),
            anclav_domain::Location::Server(anclav_domain::ServerId::try_from("0123456789abcdef").unwrap()),
            None,
            crate::profiles::NewProfileOptions {
                runtime_mode: anclav_domain::ServerMode::DirectHost,
                ..crate::profiles::NewProfileOptions::default()
            },
        )
        .unwrap();
    assert!(p.is_direct_host());

    assert!(matches!(
        svc.set_persona_enabled(&p.id, true),
        Err(AppError::DirectHostUnsupported { .. })
    ));
    assert!(!svc.set_persona_enabled(&p.id, false).unwrap().persona_enabled);

    let mut changed_user = p.device.clone();
    changed_user.user = anclav_domain::UserName::try_from("otheruser").unwrap();
    assert!(matches!(
        svc.update_device(&p.id, changed_user, &host),
        Err(AppError::DirectHostUnsupported { .. })
    ));

    let mut same_user = p.device.clone();
    same_user.hostname = anclav_domain::Hostname::try_from("vps-renamed").unwrap();
    assert_eq!(
        svc.update_device(&p.id, same_user, &host)
            .unwrap()
            .profile
            .device
            .hostname
            .as_str(),
        "vps-renamed"
    );

    assert!(matches!(
        svc.set_exit(&p.id, &Exit::None),
        Err(AppError::DirectHostUnsupported { .. })
    ));
    assert!(matches!(
        svc.set_exit_pin(&p.id, ExitPin::Country { expected: None }),
        Err(AppError::DirectHostUnsupported { .. })
    ));
    let pid = ProxyId::generate(&mut rng);
    assert!(matches!(
        svc.set_saved_exit(&p.id, &pid, &crate::NoProxies),
        Err(AppError::DirectHostUnsupported { .. })
    ));
    let ssh_exit = sample_ssh_exit();
    assert!(matches!(
        svc.set_exit(&p.id, &ssh_exit),
        Err(AppError::DirectHostUnsupported { .. })
    ));
}

fn sample_ssh_exit() -> Exit {
    let host_key = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl";
    let private_key = "-----BEGIN OPENSSH PRIVATE KEY-----\n\
        b3BlbnNzaC1rZXktdjEAAAAABG5vbmUAAAAEbm9uZQAAAAAAAAABAAAAMwAAAAtzc2gtZW\n\
        QyNTUxOQAAACBfakeSecretKeyMaterialDoNotLeak0123456789ABCDEF=\n\
        -----END OPENSSH PRIVATE KEY-----\n";
    let ssh = anclav_domain::SshExit::new(
        "jump.example.com",
        2222,
        "deploy",
        host_key,
        anclav_domain::ProxyNames::Proxy,
        private_key.into(),
        Some("pass-123".into()),
    )
    .unwrap();
    Exit::Ssh(Box::new(ssh))
}

#[test]
fn set_exit_ssh_stores_secrets_in_vault_and_rejects_custom_entry() {
    let (store, host, vault) = (FakeStore::default(), FakeHost, FakeVault::default());
    let svc = ProfileService::new(&store, &host, &vault);
    let p = svc.create("SshExit", &mut StdRng::seed_from_u64(44)).unwrap();
    let ssh_exit = sample_ssh_exit();

    let saved = svc.set_exit(&p.id, &ssh_exit).unwrap();
    assert!(matches!(saved.exit, PublicExit::Ssh(ref s) if s.has_passphrase));
    assert_eq!(svc.exit(&saved).unwrap(), ssh_exit);

    let mut with_entry = svc
        .create("SshWithEntry", &mut StdRng::seed_from_u64(45))
        .unwrap();
    with_entry.entry = EntryOverride::Custom(EntryRoute::Tor { port: 9050 });
    store.save(&with_entry).unwrap();
    let err = svc.set_exit(&with_entry.id, &ssh_exit).unwrap_err();
    assert!(
        matches!(
            err,
            AppError::Entry {
                source: EntryError::IncompatibleWithSshExit,
                ..
            }
        ),
        "{err:?}"
    );
    assert_eq!(svc.get(&with_entry.id).unwrap().exit, PublicExit::None);
}

#[test]
fn an_agent_never_makes_a_profiles_network_weaker_but_the_person_may() {
    let (store, host, vault) = (FakeStore::default(), FakeHost, FakeVault::default());
    let svc = ProfileService::new(&store, &host, &vault);
    let p = svc.create("Agent", &mut StdRng::seed_from_u64(45)).unwrap();
    let a: Exit = "socks5://a.example:1080".parse().unwrap();
    let p = svc.set_exit_as(&p.id, &a, ExitAsker::Agent).unwrap();

    let refused = svc.set_exit_as(&p.id, &Exit::System, ExitAsker::Agent);
    assert!(
        matches!(refused, Err(AppError::AgentExitSystem(_))),
        "{refused:?}"
    );

    let pin = svc
        .set_exit_pin(
            &p.id,
            ExitPin::Ip {
                expected: Some("203.0.113.7".into()),
            },
        )
        .unwrap()
        .exit_pin;
    let b: Exit = "socks5://b.example:1080".parse().unwrap();
    let refused = svc.set_exit_as(&p.id, &b, ExitAsker::Agent);
    assert!(
        matches!(refused, Err(AppError::AgentExitPinned(_))),
        "{refused:?}"
    );
    let now = svc.get(&p.id).unwrap();
    assert_eq!((now.exit, now.exit_pin), (a.public(), pin), "nothing changed");

    // Setting the exit it has is no change; the person changes it as they like.
    svc.set_exit_as(&p.id, &a, ExitAsker::Agent).unwrap();
    svc.set_exit(&p.id, &Exit::System).unwrap();
}

#[test]
fn set_saved_exit_rejects_host_dns_with_custom_entry_and_checks_auth_before_clearing_vault() {
    use anclav_domain::{ProxyKind, ProxyNames, PublicProxy, SavedProxy};

    use crate::fakes::FakeProxies;

    let (store, host, vault, proxies) = (
        FakeStore::default(),
        FakeHost,
        FakeVault::default(),
        FakeProxies::default(),
    );
    let svc = ProfileService::new(&store, &host, &vault);
    let mut rng = StdRng::seed_from_u64(46);

    let host_dns_proxy = SavedProxy {
        id: ProxyId::generate(&mut rng),
        name: Some("HostDns".into()),
        kind: ProxyKind::Socks5,
        proxy: PublicProxy {
            host: "exit.example".into(),
            port: 1080,
            user: None,
            names: ProxyNames::Host,
        },
        last_check: None,
    };
    proxies.save(&host_dns_proxy).unwrap();

    let ok_proxy = SavedProxy {
        id: ProxyId::generate(&mut rng),
        name: Some("ProxyDns".into()),
        kind: ProxyKind::Socks5,
        proxy: PublicProxy {
            host: "ok.example".into(),
            port: 1080,
            user: None,
            names: ProxyNames::Proxy,
        },
        last_check: None,
    };
    proxies.save(&ok_proxy).unwrap();

    let p = svc.create("HostDnsSaved", &mut rng).unwrap();
    let inline: Exit = "socks5://u:keep-secret@inline.example:1080".parse().unwrap();
    let mut p = svc.set_exit(&p.id, &inline).unwrap();
    p.entry = EntryOverride::Custom(EntryRoute::Tor { port: 9050 });
    store.save(&p).unwrap();
    let vault_id = p.vault_id.clone().unwrap();

    // Custom Entry + ProxyNames::Host saved proxy must be rejected without touching the vault.
    let err = svc
        .set_saved_exit_as(&p.id, &host_dns_proxy.id, &proxies, ExitAsker::Person)
        .unwrap_err();
    assert!(
        matches!(
            err,
            AppError::Entry {
                source: EntryError::IncompatibleWithHostDns,
                ..
            }
        ),
        "{err:?}"
    );
    assert_eq!(svc.exit(&svc.get(&p.id).unwrap()).unwrap(), inline);
    assert_eq!(
        SecretVault::get(&vault, &vault_id).unwrap().exit.proxy_password.as_deref(),
        Some("keep-secret")
    );

    // Pinned profile rejects agent change BEFORE clearing inline exit secrets.
    svc.set_exit_pin(
        &p.id,
        ExitPin::Ip {
            expected: Some("203.0.113.10".into()),
        },
    )
    .unwrap();
    let err = svc
        .set_saved_exit_as(&p.id, &ok_proxy.id, &proxies, ExitAsker::Agent)
        .unwrap_err();
    assert!(matches!(err, AppError::AgentExitPinned(_)), "{err:?}");
    assert_eq!(
        SecretVault::get(&vault, &vault_id).unwrap().exit.proxy_password.as_deref(),
        Some("keep-secret")
    );
}
