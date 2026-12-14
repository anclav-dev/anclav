//! Whether a running machine runs the current image.

use super::*;
use crate::fakes::{FakeDisks, FakeHost, FakeImages, FakeKeys, FakeRuntime, FakeStore, FakeVault, OldImages};
use crate::profiles::ProfileService;
use rand::SeedableRng;
use rand::rngs::StdRng;

#[test]
fn a_running_machine_on_another_image_than_the_current_one_is_older() {
    let (store, disks, vault) = (FakeStore::default(), FakeDisks::default(), FakeVault::default());
    let runtime = FakeRuntime::on(&disks);
    let p = ProfileService::new(&store, &FakeHost, &vault)
        .create("Work", &mut StdRng::seed_from_u64(8))
        .unwrap();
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
    let stopped = svc.status(&p.id).unwrap();
    assert!(
        !svc.image_older(&p.id, &stopped).unwrap(),
        "stopped: nothing runs"
    );
    svc.start(&p.id).unwrap();
    let running = svc.status(&p.id).unwrap();
    assert!(!svc.image_older(&p.id, &running).unwrap(), "on the current image");
    // A newer image came in meanwhile: the current one is another now.
    let newer = MachineService {
        images: &OldImages,
        store: &store,
        disks: &disks,
        keys: &FakeKeys,
        runtime: &runtime,
        vault: &vault,
        proxies: &crate::NoProxies,
        crypt: &crate::NoopLocalCrypt,
        idle: IdlePolicy::default(),
    };
    assert!(newer.image_older(&p.id, &running).unwrap());
}

#[test]
fn mid_start_failure_after_disk_ensure_stops_runtime_to_lock_containers() {
    let (store, disks, vault) = (FakeStore::default(), FakeDisks::default(), FakeVault::default());
    let runtime = FakeRuntime::on(&disks);
    let profiles = ProfileService::new(&store, &FakeHost, &vault);
    let p = profiles.create("Work", &mut StdRng::seed_from_u64(14)).unwrap();
    // Configure an exit that needs a vault secret, then clear the vault so
    // start fails right after disks.ensure() (before provision boots).
    let exit: anclav_domain::Exit = "http://user:pw@proxy.example:3128".parse().unwrap();
    let p = profiles.set_exit(&p.id, &exit).unwrap();
    let vid = p.vault_id.clone().unwrap();
    SecretVault::set(&vault, &vid, &anclav_domain::ProfileSecrets::default()).unwrap();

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
    assert!(svc.start(&p.id).is_err());
    assert_eq!(
        runtime.stops(),
        1,
        "mid-start failure after disks.ensure() stops runtime once to lock encrypted containers"
    );
}
