use std::collections::HashMap;

use anclav_domain::{
    DiskKey, EntryRoute, KeyName, Location, Profile, ProfileId, ProfileSecrets, SSH_PORT, Server, ServerHost,
    ServerId, ServerKey, ServerName, ServerUser, VaultId,
};
use rand::SeedableRng;
use rand::rngs::StdRng;

use super::*;
use crate::boot::IdlePolicy;
use crate::entry::NoEntryTunnel;
use crate::fakes::{
    FakeAutoStartStore, FakeDisks, FakeHost, FakeImages, FakeKeys, FakeStore, FakeVault, MultiRuntime,
};
use crate::profiles::ProfileService;

fn make_server(seed: u64, auto_start: bool) -> Server {
    let mut s = Server::new(
        ServerId::generate(&mut StdRng::seed_from_u64(seed)),
        ServerName::try_from("box").unwrap(),
        ServerHost::try_from("example.com").unwrap(),
        SSH_PORT,
        ServerUser::try_from("me").unwrap(),
        ServerKey::Own(KeyName::try_from("id_ed25519").unwrap()),
    );
    s.auto_start = auto_start;
    s
}

fn add_profile(
    store: &FakeStore,
    vault: &FakeVault,
    name: &str,
    location: Location,
    encrypted: bool,
    seed: u64,
) -> Profile {
    let profiles = ProfileService::new(store, &FakeHost, vault);
    let mut p = profiles.create(name, &mut StdRng::seed_from_u64(seed)).unwrap();
    p.location = location;
    p.encrypted = encrypted;
    if encrypted {
        let vid = VaultId::generate(&mut StdRng::seed_from_u64(seed + 100));
        let key = DiskKey::generate(&mut StdRng::seed_from_u64(seed + 200));
        let secrets = ProfileSecrets {
            disk_key: Some(key),
            ..ProfileSecrets::default()
        };
        SecretVault::set(vault, &vid, &secrets).unwrap();
        p.vault_id = Some(vid);
    }
    store.save(&p).unwrap();
    p
}

fn svc<'a>(
    store: &'a FakeStore,
    disks: &'a FakeDisks,
    runtime: &'a MultiRuntime<'a>,
    vault: &'a FakeVault,
) -> MachineService<
    'a,
    FakeStore,
    FakeImages,
    FakeDisks,
    FakeKeys,
    MultiRuntime<'a>,
    FakeVault,
    crate::NoProxies,
> {
    MachineService {
        store,
        images: &FakeImages,
        disks,
        keys: &FakeKeys,
        runtime,
        vault,
        proxies: &crate::NoProxies,
        crypt: &crate::NoopLocalCrypt,
        idle: IdlePolicy::default(),
    }
}

fn boot<R: MachineRuntime>(
    coord: &ServerAutoStartService<'_, FakeAutoStartStore>,
    server: &Server,
    boot_id: &str,
    m: &MachineService<'_, FakeStore, FakeImages, FakeDisks, FakeKeys, R, FakeVault, crate::NoProxies>,
) -> BootIdResult {
    coord
        .handle_boot_id(server, boot_id, m, &EntryRoute::Off, &NoEntryTunnel)
        .unwrap()
}

#[test]
fn respects_auto_start_disabled_and_updates_boot_id() {
    let (store, disks, vault) = (FakeStore::default(), FakeDisks::default(), FakeVault::default());
    let runtime = MultiRuntime::new(&store, &vault);
    let mut server = make_server(1, false);
    let p = add_profile(
        &store,
        &vault,
        "alpha",
        Location::Server(server.id.clone()),
        false,
        1,
    );

    let autostart = FakeAutoStartStore::default();
    autostart.mark_running(&server.id, &p.id).unwrap();
    let coord = ServerAutoStartService::new(&autostart);
    let m = svc(&store, &disks, &runtime, &vault);

    assert_eq!(boot(&coord, &server, "boot-1", &m), BootIdResult::NoAction);
    assert_eq!(
        boot(&coord, &server, "boot-2", &m),
        BootIdResult::ManualRestartNeeded {
            wanted: vec![p.id.clone()],
        }
    );
    assert!(runtime.started.borrow().is_empty());

    // Enabling auto_start after boot-2 was already recorded must not trigger on the old reboot.
    server.auto_start = true;
    assert_eq!(boot(&coord, &server, "boot-2", &m), BootIdResult::NoAction);
    assert!(runtime.started.borrow().is_empty());
}

#[test]
fn manual_restart_filters_deleted_and_moved_profiles_and_returns_no_action_when_empty() {
    let (store, disks, vault) = (FakeStore::default(), FakeDisks::default(), FakeVault::default());
    let runtime = MultiRuntime::new(&store, &vault);
    let (server, other_server) = (make_server(5, false), make_server(6, false));

    let p_active = add_profile(
        &store,
        &vault,
        "active",
        Location::Server(server.id.clone()),
        false,
        30,
    );
    let p_local = add_profile(&store, &vault, "local", Location::Local, false, 31);
    let p_other = add_profile(
        &store,
        &vault,
        "other",
        Location::Server(other_server.id),
        false,
        32,
    );
    let p_deleted = ProfileId::try_from("deleted-manual").unwrap();

    let autostart = FakeAutoStartStore::default();
    for id in [&p_active.id, &p_local.id, &p_other.id, &p_deleted] {
        autostart.mark_running(&server.id, id).unwrap();
    }
    let coord = ServerAutoStartService::new(&autostart);
    let m = svc(&store, &disks, &runtime, &vault);

    assert_eq!(boot(&coord, &server, "boot-1", &m), BootIdResult::NoAction);
    assert_eq!(
        boot(&coord, &server, "boot-2", &m),
        BootIdResult::ManualRestartNeeded {
            wanted: vec![p_active.id.clone()],
        }
    );
    assert!(runtime.started.borrow().is_empty());

    // After marking the only valid profile stopped, another reboot yields NoAction
    // (stale deleted/local/other profiles were already cleaned up).
    autostart.mark_stopped(&server.id, &p_active.id).unwrap();
    assert_eq!(boot(&coord, &server, "boot-3", &m), BootIdResult::NoAction);
}

#[test]
fn manual_restart_excludes_already_running_profiles_without_dropping_wanted() {
    let (store, disks, vault) = (FakeStore::default(), FakeDisks::default(), FakeVault::default());
    let runtime = MultiRuntime::new(&store, &vault);
    let server = make_server(8, false);
    let loc = Location::Server(server.id.clone());
    let p_stopped = add_profile(&store, &vault, "stopped", loc.clone(), false, 50);
    let p_running = add_profile(&store, &vault, "running", loc, false, 51);
    runtime.running.borrow_mut().insert(p_running.id.clone());

    let autostart = FakeAutoStartStore::default();
    autostart.mark_running(&server.id, &p_stopped.id).unwrap();
    autostart.mark_running(&server.id, &p_running.id).unwrap();
    let coord = ServerAutoStartService::new(&autostart);
    let m = svc(&store, &disks, &runtime, &vault);

    assert_eq!(boot(&coord, &server, "boot-1", &m), BootIdResult::NoAction);
    assert_eq!(
        boot(&coord, &server, "boot-2", &m),
        BootIdResult::ManualRestartNeeded {
            wanted: vec![p_stopped.id.clone()],
        }
    );

    // Because `p_running` stayed in `wanted_running`, a subsequent reboot when it is stopped includes it.
    runtime.running.borrow_mut().remove(&p_running.id);
    assert_eq!(
        boot(&coord, &server, "boot-3", &m),
        BootIdResult::ManualRestartNeeded {
            wanted: vec![p_running.id, p_stopped.id],
        }
    );
}

#[test]
fn start_wanted_starts_and_unlocks_manual_profiles() {
    let (store, disks, vault) = (FakeStore::default(), FakeDisks::default(), FakeVault::default());
    let runtime = MultiRuntime::new(&store, &vault);
    let server = make_server(7, false);
    let p_plain = add_profile(
        &store,
        &vault,
        "plain",
        Location::Server(server.id.clone()),
        false,
        40,
    );
    let p_crypt = add_profile(
        &store,
        &vault,
        "encrypted",
        Location::Server(server.id.clone()),
        true,
        41,
    );
    let p_deleted = ProfileId::try_from("gone-before-click").unwrap();

    let autostart = FakeAutoStartStore::default();
    let coord = ServerAutoStartService::new(&autostart);
    let m = svc(&store, &disks, &runtime, &vault);

    let outcomes = coord.start_wanted(
        &server.id,
        &[p_plain.id.clone(), p_crypt.id.clone(), p_deleted.clone()],
        &m,
        &EntryRoute::Off,
        &NoEntryTunnel,
    );
    assert_eq!(
        outcomes,
        vec![
            ProfileAutoStart {
                profile: p_plain.id.clone(),
                outcome: AutoStartOutcome::Started,
            },
            ProfileAutoStart {
                profile: p_crypt.id.clone(),
                outcome: AutoStartOutcome::Started,
            },
            ProfileAutoStart {
                profile: p_deleted,
                outcome: AutoStartOutcome::Skipped,
            },
        ]
    );
    assert!(runtime.unlocked.borrow().contains(&p_crypt.id));
    assert!(runtime.running.borrow().contains(&p_plain.id));
    assert!(runtime.running.borrow().contains(&p_crypt.id));
}

#[test]
fn reboot_starts_only_wanted_profiles_skips_invalid_and_continues_after_failures() {
    let (store, disks, vault) = (FakeStore::default(), FakeDisks::default(), FakeVault::default());
    let runtime = MultiRuntime::new(&store, &vault);
    let (server, other_server) = (make_server(2, true), make_server(3, true));
    let loc = Location::Server(server.id.clone());

    let p_wanted = add_profile(&store, &vault, "wanted", loc.clone(), false, 10);
    let p_unwanted = add_profile(&store, &vault, "unwanted", loc.clone(), false, 11);
    let p_running = add_profile(&store, &vault, "running", loc.clone(), false, 12);
    let p_failing = add_profile(&store, &vault, "failing", loc, false, 13);
    let p_local = add_profile(&store, &vault, "local", Location::Local, false, 14);
    let p_other = add_profile(
        &store,
        &vault,
        "other",
        Location::Server(other_server.id),
        false,
        15,
    );
    let p_deleted = ProfileId::try_from("deleted-profile").unwrap();

    runtime.running.borrow_mut().insert(p_running.id.clone());
    runtime
        .fail_on
        .borrow_mut()
        .insert(p_failing.id.clone(), "boom".into());

    let autostart = FakeAutoStartStore::default();
    for id in [
        &p_wanted.id,
        &p_running.id,
        &p_failing.id,
        &p_local.id,
        &p_other.id,
        &p_deleted,
    ] {
        autostart.mark_running(&server.id, id).unwrap();
    }
    let coord = ServerAutoStartService::new(&autostart);
    let m = svc(&store, &disks, &runtime, &vault);

    assert_eq!(
        coord
            .handle_boot_id(&server, "boot-a", &m, &EntryRoute::Off, &NoEntryTunnel)
            .unwrap(),
        BootIdResult::NoAction
    );
    assert_eq!(
        coord
            .handle_boot_id(&server, "boot-a", &m, &EntryRoute::Off, &NoEntryTunnel)
            .unwrap(),
        BootIdResult::NoAction
    );
    assert!(runtime.started.borrow().is_empty());

    let res = coord
        .handle_boot_id(&server, "boot-b", &m, &EntryRoute::Off, &NoEntryTunnel)
        .unwrap();
    assert!(matches!(res, BootIdResult::AutoStarted(_)), "got {res:?}");
    let outcomes = match res {
        BootIdResult::AutoStarted(outcomes) => outcomes,
        _ => Vec::new(),
    };
    let by_id: HashMap<_, _> = outcomes.into_iter().map(|r| (r.profile, r.outcome)).collect();

    assert_eq!(by_id.get(&p_wanted.id), Some(&AutoStartOutcome::Started));
    assert_eq!(by_id.get(&p_running.id), Some(&AutoStartOutcome::AlreadyRunning));
    assert_eq!(by_id.get(&p_local.id), Some(&AutoStartOutcome::Skipped));
    assert_eq!(by_id.get(&p_other.id), Some(&AutoStartOutcome::Skipped));
    assert_eq!(by_id.get(&p_deleted), Some(&AutoStartOutcome::Skipped));
    assert!(matches!(by_id.get(&p_failing.id), Some(AutoStartOutcome::Failed(msg)) if msg.contains("boom")));
    assert!(!by_id.contains_key(&p_unwanted.id));
    assert_eq!(*runtime.started.borrow(), vec![p_wanted.id]);
}

#[test]
fn reboot_unlocks_and_starts_encrypted_server_profile() {
    let (store, disks, vault) = (FakeStore::default(), FakeDisks::default(), FakeVault::default());
    let runtime = MultiRuntime::new(&store, &vault);
    let server = make_server(4, true);
    let p_crypt = add_profile(
        &store,
        &vault,
        "secret-box",
        Location::Server(server.id.clone()),
        true,
        20,
    );

    let autostart = FakeAutoStartStore::default();
    autostart.mark_running(&server.id, &p_crypt.id).unwrap();
    let coord = ServerAutoStartService::new(&autostart);
    let m = svc(&store, &disks, &runtime, &vault);

    assert_eq!(
        coord
            .handle_boot_id(&server, "boot-1", &m, &EntryRoute::Off, &NoEntryTunnel)
            .unwrap(),
        BootIdResult::NoAction
    );
    let outcomes = coord
        .handle_boot_id(&server, "boot-2", &m, &EntryRoute::Off, &NoEntryTunnel)
        .unwrap();
    assert_eq!(
        outcomes,
        BootIdResult::AutoStarted(vec![ProfileAutoStart {
            profile: p_crypt.id.clone(),
            outcome: AutoStartOutcome::Started,
        }])
    );
    assert!(runtime.unlocked.borrow().contains(&p_crypt.id));
    assert!(runtime.running.borrow().contains(&p_crypt.id));
}
