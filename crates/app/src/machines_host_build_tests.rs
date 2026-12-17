//! A changed host build mode reaches a running machine, or says the machine
//! cannot take it (so the caller restarts it).

use super::*;
use crate::fakes::{FakeDisks, FakeHost, FakeImages, FakeKeys, FakeRuntime, FakeStore, FakeVault};
use crate::profiles::ProfileService;
use anclav_domain::HostBuildMode;
use rand::SeedableRng;
use rand::rngs::StdRng;

/// A running local profile set to Safe mode, and its machine's runtime.
fn running_in_safe_mode(store: &FakeStore, disks: &FakeDisks, vault: &FakeVault) -> (ProfileId, FakeRuntime) {
    let runtime = FakeRuntime::on(disks);
    let profiles = ProfileService::new(store, &FakeHost, vault);
    let p = profiles.create("Work", &mut StdRng::seed_from_u64(31)).unwrap();
    profiles
        .set_host_build_mode(&p.id, HostBuildMode::Restricted)
        .unwrap();
    runtime.set_ready(&p.id);
    (p.id, runtime)
}

fn service<'a>(
    store: &'a FakeStore,
    disks: &'a FakeDisks,
    runtime: &'a FakeRuntime,
    vault: &'a FakeVault,
) -> MachineService<'a, FakeStore, FakeImages, FakeDisks, FakeKeys, FakeRuntime, FakeVault, crate::NoProxies>
{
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

#[test]
fn a_running_machine_on_a_current_vmm_is_told_the_mode() {
    let (store, disks, vault) = (FakeStore::default(), FakeDisks::default(), FakeVault::default());
    let (id, runtime) = running_in_safe_mode(&store, &disks, &vault);
    service(&store, &disks, &runtime, &vault)
        .apply_host_build_mode(&id)
        .unwrap();
    assert!(
        runtime
            .calls
            .borrow()
            .iter()
            .any(|c| c == "host build mode restricted")
    );
}

#[test]
fn a_machine_started_by_an_older_vmm_is_outdated_and_is_asked_nothing() {
    let (store, disks, vault) = (FakeStore::default(), FakeDisks::default(), FakeVault::default());
    let (id, runtime) = running_in_safe_mode(&store, &disks, &vault);
    *runtime.outdated.borrow_mut() = true;
    let err = service(&store, &disks, &runtime, &vault)
        .apply_host_build_mode(&id)
        .unwrap_err();
    assert!(matches!(&err, AppError::MachineOutdated(p) if *p == id), "{err}");
    assert!(
        runtime
            .calls
            .borrow()
            .iter()
            .all(|c| !c.starts_with("host build mode"))
    );
}

#[test]
fn a_vmm_that_closes_the_request_unanswered_is_outdated_never_not_running() {
    let (store, disks, vault) = (FakeStore::default(), FakeDisks::default(), FakeVault::default());
    let (id, runtime) = running_in_safe_mode(&store, &disks, &vault);
    *runtime.host_build_mode_unknown.borrow_mut() = true;
    let err = service(&store, &disks, &runtime, &vault)
        .apply_host_build_mode(&id)
        .unwrap_err();
    assert!(matches!(&err, AppError::MachineOutdated(p) if *p == id), "{err}");
}

#[test]
fn off_and_the_mode_it_started_with_are_taken_live_any_other_needs_a_restart() {
    let (store, disks, vault) = (FakeStore::default(), FakeDisks::default(), FakeVault::default());
    let (id, runtime) = running_in_safe_mode(&store, &disks, &vault);
    let booted = crate::ports::MachineState {
        host_build_mode: Some(HostBuildMode::Restricted),
        ..store.state(&id).unwrap()
    };
    store.set_state(&id, &booted).unwrap();
    let svc = service(&store, &disks, &runtime, &vault);
    let take = |mode| svc.host_build_mode_take(&id, mode).unwrap();
    assert_eq!(take(HostBuildMode::Off), ModeTake::Now, "off only ends its runs");
    assert_eq!(
        take(HostBuildMode::Restricted),
        ModeTake::Now,
        "its bridge resumes"
    );
    assert_eq!(take(HostBuildMode::Full), ModeTake::Restart);
    *runtime.outdated.borrow_mut() = true;
    assert_eq!(
        take(HostBuildMode::Off),
        ModeTake::Restart,
        "an older VMM takes nothing live"
    );
}

#[test]
fn a_stopped_machine_takes_any_mode_now() {
    let (store, disks, vault) = (FakeStore::default(), FakeDisks::default(), FakeVault::default());
    let (id, _) = running_in_safe_mode(&store, &disks, &vault);
    let stopped = FakeRuntime::on(&disks);
    let svc = service(&store, &disks, &stopped, &vault);
    assert_eq!(
        svc.host_build_mode_take(&id, HostBuildMode::Full).unwrap(),
        ModeTake::Now
    );
}
