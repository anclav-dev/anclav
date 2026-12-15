//! What a machine does when nobody uses it, as the use cases hand it on.

use super::*;
use crate::fakes::{FakeDisks, FakeHost, FakeImages, FakeKeys, FakeRuntime, FakeStore, FakeVault};
use crate::profiles::ProfileService;
use rand::SeedableRng;
use rand::rngs::StdRng;

#[test]
fn a_start_takes_the_idle_policy_and_a_new_one_reaches_running_machines() {
    let (store, disks, vault) = (FakeStore::default(), FakeDisks::default(), FakeVault::default());
    let runtime = FakeRuntime::on(&disks);
    let p = ProfileService::new(&store, &FakeHost, &vault)
        .create("Work", &mut StdRng::seed_from_u64(11))
        .unwrap();
    let idle = IdlePolicy {
        give_back_after: Some(Duration::from_secs(180)),
        stop_after: Some(Duration::from_secs(1800)),
    };
    let svc = MachineService {
        store: &store,
        images: &FakeImages,
        disks: &disks,
        keys: &FakeKeys,
        runtime: &runtime,
        vault: &vault,
        proxies: &crate::NoProxies,
        crypt: &crate::NoopLocalCrypt,
        idle,
    };
    svc.start(&p.id).unwrap();
    assert_eq!(runtime.plans().last().unwrap().idle, idle);
    svc.apply_idle().unwrap();
    assert!(runtime.calls.borrow().iter().any(|c| c == "idle Some(1800s)"));
}

#[test]
fn provision_boot_uses_exit_none_and_never_probes_exit_directly() {
    let (store, disks, vault) = (FakeStore::default(), FakeDisks::default(), FakeVault::default());
    let runtime = FakeRuntime::on(&disks);
    let profiles = ProfileService::new(&store, &FakeHost, &vault);
    let p = profiles.create("Work", &mut StdRng::seed_from_u64(12)).unwrap();
    let exit: anclav_domain::Exit = "socks5://u:pw@exit.example:1080".parse().unwrap();
    let p = profiles.set_exit(&p.id, &exit).unwrap();
    let svc = MachineService {
        store: &store,
        images: &FakeImages,
        disks: &disks,
        keys: &FakeKeys,
        runtime: &runtime,
        vault: &vault,
        proxies: &crate::NoProxies,
        crypt: &crate::NoopLocalCrypt,
        idle: IdlePolicy::default(),
    };
    let tor = EntryRoute::Tor { port: 9050 };
    svc.start_with_entry(&p.id, &tor, &NoEntryTunnel).unwrap();
    let plans = runtime.plans();
    assert_eq!(plans.len(), 2);
    assert_eq!(plans[0].mode, BootMode::Provision);
    assert_eq!(plans[0].network.exit, anclav_domain::Exit::None);
    assert_eq!(plans[0].network.entry, crate::entry::BootEntry::Direct);
    assert_eq!(plans[1].mode, BootMode::Run);
    assert_eq!(plans[1].network.exit, exit);
    assert_eq!(
        plans[1].network.entry,
        crate::entry::BootEntry::Tor {
            port: 9050,
            isolation: Some(p.id.as_str().to_owned()),
        }
    );
}

#[derive(Debug)]
struct EmptyImages;

impl ImageCatalog for EmptyImages {
    fn get(&self, _: &str) -> crate::ports::PortResult<crate::ports::BaseImage> {
        Err("no local guest image".into())
    }
    fn current(&self) -> crate::ports::PortResult<Option<crate::ports::BaseImage>> {
        Ok(None)
    }
}

#[test]
fn direct_host_restart_succeeds_without_local_guest_image() {
    let (store, disks, vault) = (FakeStore::default(), FakeDisks::default(), FakeVault::default());
    let runtime = FakeRuntime::on(&disks);
    let profiles = ProfileService::new(&store, &FakeHost, &vault);
    let mut rng = StdRng::seed_from_u64(13);
    let p = profiles
        .create_in_folder_with_options(
            "DirectBox",
            profiles.draw(&mut rng),
            profiles.new_resources(),
            anclav_domain::Location::Server(anclav_domain::ServerId::try_from("0123456789abcdef").unwrap()),
            None,
            crate::profiles::NewProfileOptions {
                runtime_mode: anclav_domain::ServerMode::DirectHost,
                ..crate::profiles::NewProfileOptions::default()
            },
        )
        .unwrap();
    let svc = MachineService {
        store: &store,
        images: &EmptyImages,
        disks: &disks,
        keys: &FakeKeys,
        runtime: &runtime,
        vault: &vault,
        proxies: &crate::NoProxies,
        crypt: &crate::NoopLocalCrypt,
        idle: IdlePolicy::default(),
    };
    let started = svc
        .start_with_host_build(&p.id, &EntryRoute::Off, &NoEntryTunnel, None)
        .unwrap();
    assert!(matches!(
        started,
        StartOutcome::Started {
            provisioned: false,
            ..
        }
    ));
    let restarted = svc
        .restart_with_host_build(&p.id, &EntryRoute::Off, &NoEntryTunnel, None)
        .unwrap();
    assert!(matches!(
        restarted,
        StartOutcome::Started {
            provisioned: false,
            ..
        }
    ));
    assert_eq!(runtime.modes(), vec![BootMode::Run, BootMode::Run]);
}

#[test]
fn apply_idle_skips_direct_host_profiles() {
    let (store, disks, vault) = (FakeStore::default(), FakeDisks::default(), FakeVault::default());
    let runtime = FakeRuntime::on(&disks);
    let profiles = ProfileService::new(&store, &FakeHost, &vault);
    let mut rng = StdRng::seed_from_u64(14);
    let _direct = profiles
        .create_in_folder_with_options(
            "DirectBox",
            profiles.draw(&mut rng),
            profiles.new_resources(),
            anclav_domain::Location::Server(anclav_domain::ServerId::try_from("0123456789abcdef").unwrap()),
            None,
            crate::profiles::NewProfileOptions {
                runtime_mode: anclav_domain::ServerMode::DirectHost,
                ..crate::profiles::NewProfileOptions::default()
            },
        )
        .unwrap();
    let idle = IdlePolicy {
        give_back_after: Some(Duration::from_secs(120)),
        stop_after: Some(Duration::from_secs(600)),
    };
    let svc = MachineService {
        store: &store,
        images: &EmptyImages,
        disks: &disks,
        keys: &FakeKeys,
        runtime: &runtime,
        vault: &vault,
        proxies: &crate::NoProxies,
        crypt: &crate::NoopLocalCrypt,
        idle,
    };
    svc.apply_idle().unwrap();
    assert!(
        runtime.calls.borrow().is_empty(),
        "DirectHost profiles must be skipped by apply_idle"
    );
    let _local = profiles.create("LocalBox", &mut rng).unwrap();
    svc.apply_idle().unwrap();
    assert_eq!(*runtime.calls.borrow(), ["idle Some(600s)"]);
}
