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
        keep_awake: false,
        browser_sleep_after: None,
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

fn make_remote(
    profiles: &ProfileService<'_, FakeStore, FakeHost, FakeVault>,
    name: &str,
    mode: anclav_domain::ServerMode,
    rng: &mut StdRng,
) -> Profile {
    // A Direct VPS server hosts its one profile only (ADR 0032): a server of its own.
    let server_id = if mode.is_direct_host() {
        "0123456789abcdef"
    } else {
        "fedcba9876543210"
    };
    let server = anclav_domain::Location::Server(anclav_domain::ServerId::try_from(server_id).unwrap());
    profiles
        .create_in_folder_with_options(
            name,
            profiles.draw(rng),
            profiles.new_resources(),
            server,
            None,
            crate::profiles::NewProfileOptions {
                runtime_mode: mode,
                ..crate::profiles::NewProfileOptions::default()
            },
        )
        .unwrap()
}

#[test]
fn direct_host_restart_succeeds_without_local_guest_image() {
    let (store, disks, vault) = (FakeStore::default(), FakeDisks::default(), FakeVault::default());
    let runtime = FakeRuntime::on(&disks);
    let profiles = ProfileService::new(&store, &FakeHost, &vault);
    let mut rng = StdRng::seed_from_u64(13);
    let p = make_remote(
        &profiles,
        "DirectBox",
        anclav_domain::ServerMode::DirectHost,
        &mut rng,
    );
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
fn apply_idle_sends_browser_sleep_only_to_direct_host_and_power_splits_local_remote() {
    let (store, disks, vault) = (FakeStore::default(), FakeDisks::default(), FakeVault::default());
    let runtime = FakeRuntime::on(&disks);
    let profiles = ProfileService::new(&store, &FakeHost, &vault);
    let mut rng = StdRng::seed_from_u64(14);
    let direct = make_remote(
        &profiles,
        "DirectBox",
        anclav_domain::ServerMode::DirectHost,
        &mut rng,
    );
    let kvm = make_remote(&profiles, "KvmBox", anclav_domain::ServerMode::MicroVm, &mut rng);
    let local = profiles.create("LocalBox", &mut rng).unwrap();
    let local_idle = IdlePolicy {
        give_back_after: Some(Duration::from_secs(120)),
        stop_after: Some(Duration::from_secs(600)),
        keep_awake: false,
        browser_sleep_after: Some(Duration::from_secs(300)),
    };
    let remote_idle = IdlePolicy {
        give_back_after: Some(Duration::from_secs(120)),
        stop_after: Some(Duration::from_secs(1800)),
        keep_awake: false,
        browser_sleep_after: Some(Duration::from_secs(900)),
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
        idle: remote_idle,
    };
    svc.apply_idle_with_power(local_idle, remote_idle).unwrap();
    let by_id = runtime.idle_policies_by_id.borrow().clone();
    assert_eq!(by_id.len(), 3);
    assert!(by_id.contains(&(local.id.clone(), local_idle)));
    assert!(by_id.contains(&(kvm.id.clone(), remote_idle)));
    assert!(by_id.contains(&(
        direct.id.clone(),
        IdlePolicy {
            give_back_after: None,
            stop_after: None,
            keep_awake: false,
            browser_sleep_after: remote_idle.browser_sleep_after,
        }
    )));

    // browser_viewer forwards to both local and DirectHost profiles.
    svc.browser_viewer(&local.id, true).unwrap();
    svc.browser_viewer(&direct.id, false).unwrap();
    assert_eq!(
        *runtime.browser_viewers.borrow(),
        vec![(local.id, true), (direct.id, false)]
    );
}

#[test]
fn set_keep_awake_persists_pushes_combined_policy_and_applies_on_start() {
    let (store, disks, vault) = (FakeStore::default(), FakeDisks::default(), FakeVault::default());
    let runtime = FakeRuntime::on(&disks);
    let profiles = ProfileService::new(&store, &FakeHost, &vault);
    let mut rng = StdRng::seed_from_u64(15);
    let p = profiles.create("Work", &mut rng).unwrap();
    let direct = make_remote(
        &profiles,
        "DirectBox",
        anclav_domain::ServerMode::DirectHost,
        &mut rng,
    );
    let idle = IdlePolicy {
        give_back_after: Some(Duration::from_secs(180)),
        stop_after: Some(Duration::from_secs(900)),
        keep_awake: false,
        browser_sleep_after: Some(Duration::from_secs(600)),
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

    // Enabling keep_awake persists and pushes combined IdlePolicy before start.
    let updated = svc.set_keep_awake(&p.id, true).unwrap();
    assert!(updated.keep_awake);
    assert!(store.load(&p.id).unwrap().unwrap().keep_awake);
    assert_eq!(*runtime.idle_policies.borrow(), vec![idle.for_profile(true)]);

    // Starting the machine combines global idle policy with profile.keep_awake.
    svc.start(&p.id).unwrap();
    assert_eq!(runtime.plans().last().unwrap().idle, idle.for_profile(true));

    // apply_idle preserves per-profile keep_awake and pushes browser_sleep_after-only to DirectHost.
    runtime.idle_policies.borrow_mut().clear();
    runtime.idle_policies_by_id.borrow_mut().clear();
    svc.apply_idle().unwrap();
    let sent = runtime.idle_policies_by_id.borrow().clone();
    assert_eq!(sent.len(), 2);
    assert!(sent.contains(&(p.id.clone(), idle.for_profile(true))));
    assert!(sent.contains(&(
        direct.id.clone(),
        IdlePolicy {
            give_back_after: None,
            stop_after: None,
            keep_awake: false,
            browser_sleep_after: idle.browser_sleep_after,
        }
    )));

    // Disabling keep_awake updates store and pushes updated policy to running machine.
    runtime.idle_policies.borrow_mut().clear();
    let cleared = svc.set_keep_awake(&p.id, false).unwrap();
    assert!(!cleared.keep_awake);
    assert!(!store.load(&p.id).unwrap().unwrap().keep_awake);
    assert_eq!(*runtime.idle_policies.borrow(), vec![idle.for_profile(false)]);

    // DirectHost persists keep_awake but never pushes set_idle.
    runtime.idle_policies.borrow_mut().clear();
    let direct_updated = svc.set_keep_awake(&direct.id, true).unwrap();
    assert!(direct_updated.keep_awake);
    assert!(runtime.idle_policies.borrow().is_empty());

    // touch_activity and snooze_idle forward for local machines and no-op for DirectHost.
    svc.touch_activity(&p.id, IdleReason::Terminal).unwrap();
    assert_eq!(*runtime.idle_touches.borrow(), vec![IdleReason::Terminal]);
    assert!(svc.snooze_idle(&p.id, Duration::from_secs(600)).unwrap());
    assert_eq!(*runtime.idle_snoozes.borrow(), vec![Duration::from_secs(600)]);

    svc.touch_activity(&direct.id, IdleReason::Ssh).unwrap();
    assert_eq!(runtime.idle_touches.borrow().len(), 1);
    assert!(!svc.snooze_idle(&direct.id, Duration::from_secs(600)).unwrap());
    assert_eq!(runtime.idle_snoozes.borrow().len(), 1);
}

#[test]
fn apply_local_idle_skips_remote_profiles_and_errors_do_not_abort_remaining_profiles() {
    let (store, disks, vault) = (FakeStore::default(), FakeDisks::default(), FakeVault::default());
    let runtime = FakeRuntime::on(&disks);
    let profiles = ProfileService::new(&store, &FakeHost, &vault);
    let mut rng = StdRng::seed_from_u64(16);
    let direct = make_remote(
        &profiles,
        "ADirectBox",
        anclav_domain::ServerMode::DirectHost,
        &mut rng,
    );
    let kvm = make_remote(&profiles, "BKvmBox", anclav_domain::ServerMode::MicroVm, &mut rng);
    let local_a = profiles.create("CLocalA", &mut rng).unwrap();
    let local_b = profiles.create("DLocalB", &mut rng).unwrap();

    let local_idle = IdlePolicy {
        give_back_after: Some(Duration::from_secs(120)),
        stop_after: Some(Duration::from_secs(600)),
        keep_awake: false,
        browser_sleep_after: Some(Duration::from_secs(300)),
    };
    let remote_idle = IdlePolicy {
        give_back_after: Some(Duration::from_secs(120)),
        stop_after: Some(Duration::from_secs(1800)),
        keep_awake: false,
        browser_sleep_after: Some(Duration::from_secs(900)),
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
        idle: remote_idle,
    };

    // 1. apply_local_idle touches ONLY local profiles (skips both remote KVM and DirectHost).
    svc.apply_local_idle(local_idle).unwrap();
    let local_sent = runtime.idle_policies_by_id.borrow().clone();
    assert_eq!(local_sent.len(), 2);
    assert!(local_sent.contains(&(local_a.id.clone(), local_idle)));
    assert!(local_sent.contains(&(local_b.id.clone(), local_idle)));
    assert!(!local_sent.iter().any(|(id, _)| id == &kvm.id || id == &direct.id));

    // 2. Error on one profile in apply_local_idle returns Err but still updates remaining local profiles.
    runtime.idle_policies_by_id.borrow_mut().clear();
    *runtime.fail_idle_for.borrow_mut() = Some(local_a.id.clone());
    assert!(svc.apply_local_idle(local_idle).is_err());
    assert_eq!(
        *runtime.idle_policies_by_id.borrow(),
        vec![(local_b.id.clone(), local_idle)]
    );

    // 3. Error on an unreachable remote server in apply_idle_with_power still updates all other profiles.
    runtime.idle_policies_by_id.borrow_mut().clear();
    *runtime.fail_idle_for.borrow_mut() = Some(kvm.id.clone());
    assert!(svc.apply_idle_with_power(local_idle, remote_idle).is_err());
    let after_err = runtime.idle_policies_by_id.borrow().clone();
    assert_eq!(after_err.len(), 3);
    assert!(after_err.contains(&(local_a.id, local_idle)));
    assert!(after_err.contains(&(local_b.id, local_idle)));
    assert!(after_err.contains(&(
        direct.id,
        IdlePolicy {
            give_back_after: None,
            stop_after: None,
            keep_awake: false,
            browser_sleep_after: remote_idle.browser_sleep_after,
        }
    )));
}
