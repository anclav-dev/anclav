use super::*;
use crate::fakes::{FakeHost, FakeStore, FakeVault};
use crate::profiles::ProfileService;
use anclav_domain::{EntryError, Exit, Location, Proxy, WireGuard};
use rand::SeedableRng;

#[test]
fn inherit_off_and_custom_entry_resolve_and_fail_closed_on_wireguard_exit() {
    let store = FakeStore::default();
    let vault = FakeVault::default();
    let profiles = ProfileService::new(&store, &FakeHost, &vault);
    let p = profiles
        .create("Work", &mut rand::rngs::StdRng::seed_from_u64(1))
        .unwrap();
    let p = profiles
        .set_exit(&p.id, &"socks5://exit.example:1080".parse::<Exit>().unwrap())
        .unwrap();

    // Default Off -> Direct.
    assert_eq!(
        resolve_boot_entry(&p, &EntryRoute::Off, &vault, &NoEntryTunnel).unwrap(),
        BootEntry::Direct
    );

    // Global Tor default -> inherited with per-profile isolation token.
    let global = EntryRoute::Tor { port: 9050 };
    let resolved = resolve_boot_entry(&p, &global, &vault, &NoEntryTunnel).unwrap();
    assert_eq!(
        resolved,
        BootEntry::Tor {
            port: 9050,
            isolation: Some(p.id.as_str().to_owned()),
        }
    );

    // Per-profile Off overrides global default.
    let p = set_profile_entry(&store, &vault, &p.id, ProfileEntryChoice::Off).unwrap();
    assert_eq!(
        resolve_boot_entry(&p, &global, &vault, &NoEntryTunnel).unwrap(),
        BootEntry::Direct
    );

    // Custom entry proxy with password stored in vault.
    let entry_proxy = Proxy::new(
        "hop.example",
        8080,
        Some(anclav_domain::Credentials {
            user: "u".into(),
            password: "secret".into(),
        }),
    )
    .unwrap();
    let p = set_profile_entry(
        &store,
        &vault,
        &p.id,
        ProfileEntryChoice::Custom(EntryConfig::Http(entry_proxy.clone())),
    )
    .unwrap();
    assert_eq!(
        resolve_boot_entry(&p, &EntryRoute::Off, &vault, &NoEntryTunnel).unwrap(),
        BootEntry::Http(entry_proxy)
    );
    // Existing exit password isn't lost, and entry error rejects bad port.
    let bad = set_profile_entry(
        &store,
        &vault,
        &p.id,
        ProfileEntryChoice::Custom(EntryConfig::Tor { port: 0 }),
    );
    assert!(matches!(
        bad,
        Err(AppError::Entry {
            source: EntryError::TorPort,
            ..
        })
    ));

    // Remote-server profiles must reject SSH server entry (never ship local macOS socket path).
    let mut remote = p;
    let sid = ServerId::try_from("0123456789abcdef").unwrap();
    remote.location = Location::Server(sid.clone());
    remote.entry = EntryOverride::Custom(EntryRoute::SshServer { server_id: sid });
    assert!(matches!(
        check_entry_ready(&remote, &EntryRoute::Off, &vault),
        Err(AppError::Entry {
            source: EntryError::SshEntryOnRemoteProfile,
            ..
        })
    ));
}

const WG_PRIVATE: &str = "yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBmk=";
const WG_PUBLIC: &str = "xTIBA5rboUvnH4htodjb6e697QjLERt1NAB4mZqp8Dg=";

#[test]
fn a_server_profile_never_inherits_the_entry_hop_nor_its_secrets() {
    let store = FakeStore::default();
    let vault = FakeVault::default();
    let profiles = ProfileService::new(&store, &FakeHost, &vault);
    let p = profiles
        .create("Work", &mut rand::rngs::StdRng::seed_from_u64(2))
        .unwrap();
    let local = profiles
        .set_exit(&p.id, &"socks5://exit.example:1080".parse::<Exit>().unwrap())
        .unwrap();
    let conf = format!(
        "[Interface]\nPrivateKey = {WG_PRIVATE}\nAddress = 10.66.0.2/32\n[Peer]\nPublicKey = {WG_PUBLIC}\n\
         PresharedKey = {WG_PUBLIC}\nEndpoint = vpn.example.com:51820\nAllowedIPs = 0.0.0.0/0\n"
    );
    let wg = EntryConfig::WireGuard(Box::new(WireGuard::from_conf(&conf).unwrap()));
    let default_entry = save_default_entry(&wg, &vault).unwrap();

    // Here, the default entry hop is the machine's, secrets and all.
    let here = resolve_boot_entry(&local, &default_entry, &vault, &NoEntryTunnel).unwrap();
    assert!(here.secrets().wg_private_key.is_some());

    // On a server, `Inherit` means no entry hop: nothing of it is sent there.
    let mut remote = local.clone();
    remote.location = Location::Server(ServerId::try_from("0123456789abcdef").unwrap());
    assert_eq!(effective_entry_route(&remote, &default_entry), EntryRoute::Off);
    let boot = resolve_boot_entry(&remote, &default_entry, &vault, &NoEntryTunnel).unwrap();
    assert_eq!(boot, BootEntry::Direct);
    assert_eq!(boot.secrets(), ExitSecrets::default());
    check_entry_ready(&remote, &default_entry, &vault).unwrap();

    // A check this computer makes through the server profile's exit still hides
    // this computer behind the default entry hop.
    assert_eq!(
        resolve_entry_config_here(&remote, &default_entry, &vault).unwrap(),
        wg
    );
}

/// Another writer of the profile's vault item: it waits for the profile's lock,
/// then keeps a variable `name` of its own.
fn other_writer_after_the_lock(store: &FakeStore, vault: &std::rc::Rc<FakeVault>, key: &VaultId, name: &str) {
    let name = name.to_owned();
    let (other, key) = (std::rc::Rc::clone(vault), key.clone());
    store.waiting.push(move || {
        let mut kept = SecretVault::get(&*other, &key).unwrap();
        kept.variables.insert(
            anclav_domain::SecretName::try_from(name).unwrap(),
            anclav_domain::SecretValue::try_from("theirs".to_owned()).unwrap(),
        );
        SecretVault::set(&*other, &key, &kept).unwrap();
    });
}

#[test]
fn an_entry_that_is_not_saved_puts_the_vault_back_before_anyone_else_writes_it() {
    let store = FakeStore::default();
    let vault = std::rc::Rc::new(FakeVault::default());
    let profiles = ProfileService::new(&store, &FakeHost, &*vault);
    let p = profiles
        .create("Hop", &mut rand::rngs::StdRng::seed_from_u64(3))
        .unwrap();
    let p = profiles
        .set_exit(&p.id, &"socks5://exit.example:1080".parse::<Exit>().unwrap())
        .unwrap();
    let hop = |host: &str, password: &str| {
        let proxy = Proxy::new(
            host,
            1080,
            Some(anclav_domain::Credentials {
                user: "u".into(),
                password: password.into(),
            }),
        )
        .unwrap();
        ProfileEntryChoice::Custom(EntryConfig::Socks5(proxy))
    };
    let p = set_profile_entry(&store, &*vault, &p.id, hop("a.example", "pass-a")).unwrap();
    let key = p.vault_id.clone().unwrap();
    let before = SecretVault::get(&*vault, &key).unwrap();

    other_writer_after_the_lock(&store, &vault, &key, "FIRST");
    *store.fail_save.borrow_mut() = true;
    assert!(set_profile_entry(&store, &*vault, &p.id, hop("b.example", "pass-b")).is_err());
    *store.fail_save.borrow_mut() = false;

    let now = SecretVault::get(&*vault, &key).unwrap();
    assert_eq!(now.entry, before.entry, "entry A would get B's password");
    assert_eq!(now.variables.len(), 1, "the other writer's change is kept");
    assert_eq!(
        resolve_boot_entry(
            &profiles.get(&p.id).unwrap(),
            &EntryRoute::Off,
            &*vault,
            &NoEntryTunnel
        )
        .unwrap()
        .secrets()
        .proxy_password
        .as_deref(),
        Some("pass-a")
    );

    // The exit's setter puts the vault back under the lock too.
    other_writer_after_the_lock(&store, &vault, &key, "SECOND");
    *store.fail_save.borrow_mut() = true;
    let other_exit: Exit = "socks5://x:pass-x@x.example:1080".parse().unwrap();
    assert!(profiles.set_exit(&p.id, &other_exit).is_err());
    *store.fail_save.borrow_mut() = false;
    let now = SecretVault::get(&*vault, &key).unwrap();
    assert_eq!(now.exit, before.exit);
    assert_eq!(now.variables.len(), 2, "both other writes are kept");
}
