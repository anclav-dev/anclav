use super::*;
use crate::fakes::{FakeHost, FakeRemote, FakeSecrets, FakeServers, FakeStore, FakeVault};
use crate::profiles::ProfileService;
use anclav_domain::{Kvm, ServerProblem};
use anclav_domain::{PublicExit, ServerHop};
use rand::SeedableRng;
use rand::rngs::StdRng;

const GOOD: &str = "os=Linux\nmachine=x86_64\nkernel=6.8.0\nkvm=usable\nfree_kib=209715200\n\
                    systemd_user=yes\ngocryptfs=yes\nlinger=yes\n";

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

    fn add(&self, key: KeyChoice) -> Server {
        let new = NewServer {
            name: String::new(),
            host: " box.example.com ".into(),
            port: 22,
            user: "deploy".into(),
            key,
            route: Exit::System,
            via: None,
        };
        self.svc().add(new, &mut StdRng::seed_from_u64(3)).unwrap()
    }
}

#[test]
fn a_new_server_is_named_by_its_host_and_waits_for_its_check() {
    let w = World::default();
    let s = w.add(KeyChoice::Own("id_ed25519".into()));
    assert_eq!(s.name.as_str(), "box.example.com");
    assert!(s.auto_start, "auto start is on by default");
    assert_eq!(s.health, ServerHealth::Unchecked);
    assert!(matches!(w.svc().place(&s.id), Err(AppError::ServerUnusable(_))));
}

#[test]
fn a_key_made_for_a_server_is_kept_only_in_the_secret_store() {
    let w = World::default();
    let s = w.add(KeyChoice::Generate);
    let ServerKey::Keychain(public) = &s.key else {
        unreachable!("a made key is a Keychain key: {:?}", s.key)
    };
    assert!(public.as_str().starts_with("ssh-ed25519 "));
    assert!(w.secrets.0.borrow().contains_key(&s.id));
    let stored = format!("{:?}", w.servers.0.borrow());
    assert!(
        !stored.contains("PRIVATE"),
        "the private half never reaches the server list"
    );
    w.svc().remove(&s.id, &EntryRoute::Off).unwrap();
    assert!(w.secrets.0.borrow().is_empty() && w.servers.0.borrow().is_empty());
    assert_eq!(*w.remote.closed.borrow(), vec![s.id]);
}

#[test]
fn a_checked_server_with_kvm_takes_profiles() {
    let w = World::default();
    let s = w.add(KeyChoice::Own("id_ed25519".into()));
    *w.remote.probe.borrow_mut() = GOOD.into();
    let checked = w.svc().check(&s.id).unwrap();
    assert_eq!(checked.arch, Some(anclav_domain::Arch::X86_64));
    assert!(checked.usable());
    assert_eq!(w.svc().place(&s.id).unwrap(), Location::Server(s.id.clone()));
    assert_eq!(w.svc().get(&s.id).unwrap(), checked, "the result is kept");
}

#[test]
fn a_server_without_kvm_or_out_of_reach_says_why() {
    let w = World::default();
    let s = w.add(KeyChoice::Own("id_ed25519".into()));
    *w.remote.probe.borrow_mut() = GOOD.replace("kvm=usable", "kvm=missing");
    let checked = w.svc().check(&s.id).unwrap();
    let ServerHealth::Checked { facts } = &checked.health else {
        unreachable!("{:?}", checked.health)
    };
    assert_eq!(facts.kvm, Kvm::Missing);
    assert_eq!(facts.problems(), vec![ServerProblem::NoKvm]);
    assert!(matches!(
        w.svc().place_with_mode(&s.id, Some(ServerMode::MicroVm)),
        Err(AppError::ServerUnusable(_))
    ));

    *w.remote.unreached.borrow_mut() = Some((ServerHop::Server, "Permission denied (publickey)".into()));
    let out = w.svc().check(&s.id).unwrap();
    assert_eq!(
        out.health,
        ServerHealth::Unreachable {
            hop: ServerHop::Server,
            reason: "Permission denied (publickey)".into()
        }
    );
}

#[test]
fn a_server_with_profiles_is_not_removed() {
    let w = World::default();
    let s = w.add(KeyChoice::Own("id_ed25519".into()));
    let vault = FakeVault::default();
    let profiles = ProfileService::new(&w.profiles, &FakeHost, &vault);
    let device = profiles.draw(&mut StdRng::seed_from_u64(1));
    profiles
        .create_with(
            "Night",
            device,
            profiles.new_resources(),
            Location::Server(s.id.clone()),
        )
        .unwrap();
    let refused = w.svc().remove(&s.id, &EntryRoute::Off).unwrap_err();
    assert!(
        matches!(&refused, AppError::ServerInUse { profiles, .. } if profiles == &["Night".to_owned()]),
        "{refused:?}"
    );
    assert!(w.svc().set_auto_start(&s.id, false).is_ok_and(|s| !s.auto_start));
}

#[test]
fn a_server_that_is_an_entry_hop_is_neither_removed_nor_moved() {
    let w = World::default();
    let s = w.add(KeyChoice::Own("id_ed25519".into()));
    let hop = EntryRoute::SshServer {
        server_id: s.id.clone(),
    };
    let refused = w.svc().remove(&s.id, &hop).unwrap_err();
    assert!(
        matches!(&refused, AppError::ServerIsEntry { profiles, default: true, .. } if profiles.is_empty()),
        "{refused:?}"
    );
    let vault = FakeVault::default();
    let profiles = ProfileService::new(&w.profiles, &FakeHost, &vault);
    let mut p = profiles.create("Hopper", &mut StdRng::seed_from_u64(2)).unwrap();
    p.entry = anclav_domain::EntryOverride::Custom(hop);
    w.profiles.save(&p).unwrap();
    let refused = w.svc().remove(&s.id, &EntryRoute::Off).unwrap_err();
    assert!(
        matches!(&refused, AppError::ServerIsEntry { profiles, default: false, .. } if profiles == &["Hopper".to_owned()]),
        "{refused:?}"
    );
    let moved = crate::servers_edit::UpdateServer {
        name: String::new(),
        host: "elsewhere.example.com".into(),
        port: 22,
        user: "deploy".into(),
        key: None,
    };
    assert!(matches!(
        w.svc().update(&s.id, moved, &EntryRoute::Off),
        Err(AppError::ServerIsEntry { .. })
    ));
    assert!(w.svc().get(&s.id).is_ok(), "still there");
}

#[test]
fn what_reaches_ssh_is_checked_before_anything_is_kept() {
    let w = World::default();
    let new = NewServer {
        name: String::new(),
        host: "-oProxyCommand=evil".into(),
        port: 22,
        user: "me".into(),
        key: KeyChoice::Generate,
        route: Exit::System,
        via: None,
    };
    assert!(matches!(
        w.svc().add(new, &mut StdRng::seed_from_u64(1)),
        Err(AppError::Server(ServerError::Host))
    ));
    assert!(w.secrets.0.borrow().is_empty() && w.servers.0.borrow().is_empty());
}

#[test]
fn a_route_keeps_its_password_in_the_vault_and_never_none() {
    let w = World::default();
    let s = w.add(KeyChoice::Own("id_ed25519".into()));
    let via: Exit = "socks5://alice:s3cret@10.0.0.9:1080".parse().unwrap();
    let routed = w.svc().set_route(&s.id, &via).unwrap();
    assert!(matches!(routed.route, PublicExit::Socks5(_)));
    assert_eq!(
        routed.health,
        ServerHealth::Unchecked,
        "checked again through the route"
    );
    assert!(
        !format!("{routed:?}").contains("s3cret"),
        "the password is not in the record"
    );
    let kept = w.secrets.0.borrow().get(&s.id).cloned().unwrap();
    assert_eq!(kept.route.proxy_password.as_deref(), Some("s3cret"));
    assert!(
        w.remote.closed.borrow().contains(&s.id),
        "the old connection closes"
    );
    assert!(matches!(
        w.svc().set_route(&s.id, &Exit::None),
        Err(AppError::Server(ServerError::Route))
    ));
}

#[test]
fn a_wireguard_route_keeps_its_keys_in_the_vault_and_never_in_the_record() {
    const PRIVATE: &str = "yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBmk=";
    const PUBLIC: &str = "xTIBA5rboUvnH4htodjb6e697QjLERt1NAB4mZqp8Dg=";
    const PSK: &str = "FpCyhws9cxwWoV4xELtfJvjJN+zQVRPISllRWgeopVE=";
    let conf = format!(
        "[Interface]\nPrivateKey = {PRIVATE}\nAddress = 10.66.0.2/32\nDNS = 10.66.0.1\n\
         [Peer]\nPublicKey = {PUBLIC}\nPresharedKey = {PSK}\nEndpoint = vpn.example.com:51820\n\
         AllowedIPs = 0.0.0.0/0\n"
    );
    let wg = Exit::WireGuard(Box::new(anclav_domain::WireGuard::from_conf(&conf).unwrap()));

    let w = World::default();
    let s = w.add(KeyChoice::Own("id_ed25519".into()));
    let routed = w.svc().set_route(&s.id, &wg).unwrap();
    assert!(matches!(routed.route, PublicExit::WireGuard(_)));
    assert_eq!(routed.health, ServerHealth::Unchecked);
    let shown = format!("{routed:?}");
    assert!(!shown.contains(PRIVATE) && !shown.contains(PSK), "{shown}");
    let kept = w.secrets.0.borrow().get(&s.id).cloned().unwrap();
    let priv_key = kept.route.wg_private_key.as_ref().map(ToString::to_string);
    let psk_key = kept.route.wg_preshared_key.as_ref().map(ToString::to_string);
    assert_eq!(priv_key.as_deref(), Some(PRIVATE));
    assert_eq!(psk_key.as_deref(), Some(PSK));
    assert_eq!(w.svc().route(&s.id).unwrap(), wg);
    assert!(w.remote.closed.borrow().contains(&s.id));

    let added = w
        .svc()
        .add(
            NewServer {
                name: "wg-box".into(),
                host: "server.internal".into(),
                port: 22,
                user: "deploy".into(),
                key: KeyChoice::Own("id_ed25519".into()),
                route: wg.clone(),
                via: None,
            },
            &mut StdRng::seed_from_u64(9),
        )
        .unwrap();
    assert!(matches!(added.route, PublicExit::WireGuard(_)));
    assert_eq!(w.svc().route(&added.id).unwrap(), wg);
}

#[test]
fn non_kvm_vps_uses_direct_host_enforces_single_profile_limit_and_forbids_encryption() {
    let w = World::default();
    let s = w.add(KeyChoice::Own("id_ed25519".into()));
    *w.remote.probe.borrow_mut() = GOOD.replace("kvm=usable", "kvm=missing");
    let checked = w.svc().check(&s.id).unwrap();
    assert!(checked.usable());
    assert_eq!(checked.default_mode(), Some(ServerMode::DirectHost));
    assert!(!checked.supports(ServerMode::MicroVm));

    // Requesting MicroVm on a non-KVM VPS is refused; default picks DirectHost.
    assert!(matches!(
        w.svc().place_with_mode(&s.id, Some(ServerMode::MicroVm)),
        Err(AppError::ServerUnusable(_))
    ));
    let (loc, mode) = w.svc().place_with_mode(&s.id, None).unwrap();
    assert_eq!(mode, ServerMode::DirectHost);

    // Encryption is refused on non-KVM DirectHost servers.
    assert!(matches!(
        w.svc().place_encrypted(&s.id),
        Err(AppError::DirectHostUnsupported { .. })
    ));

    // Placing the first DirectHost profile succeeds; placing a second is refused (1 VPS = 1 profile).
    let vault = FakeVault::default();
    let ps = ProfileService::new(&w.profiles, &FakeHost, &vault);
    let mut rng = StdRng::seed_from_u64(11);
    let p1 = ps
        .create_in_folder_with_options(
            "VPS One",
            ps.draw(&mut rng),
            ps.new_resources(),
            loc,
            None,
            NewProfileOptions {
                runtime_mode: mode,
                persona_enabled: true,
                ..NewProfileOptions::default()
            },
        )
        .unwrap();
    assert!(p1.is_direct_host());
    assert!(!p1.persona_enabled, "persona must stay off in DirectHost");
    assert!(
        p1.browser.is_some(),
        "userspace Camoufox browser is available in DirectHost"
    );

    assert!(matches!(
        w.svc().place_with_mode(&s.id, None),
        Err(AppError::ServerDirectHostLimit { .. })
    ));
}

#[path = "servers_crypt_tests.rs"]
mod crypt_tests;
