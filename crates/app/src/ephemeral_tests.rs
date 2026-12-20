use anclav_domain::{EPHEMERAL_ID_PREFIX, Exit, Location, PublicExit};
use rand::SeedableRng;
use rand::rngs::StdRng;

use super::*;
use crate::fakes::{FakeDisks, FakeHost, FakeKeys, FakeStore, FakeVault, MultiRuntime};
use crate::ports::NoopLocalCrypt;

#[test]
fn create_ephemeral_uses_clean_offline_local_defaults() {
    let (store, host, vault) = (FakeStore::default(), FakeHost, FakeVault::default());
    let svc = ProfileService::new(&store, &host, &vault);
    let mut rng = StdRng::seed_from_u64(11);

    let (p, _lease) = svc.create_ephemeral(Some(1_800_000_000), &mut rng).unwrap();
    assert!(p.id.as_str().starts_with(EPHEMERAL_ID_PREFIX));
    assert_eq!(p.name, p.id.as_str());
    assert!(p.ephemeral);
    assert_eq!(p.ephemeral_expires_at, Some(1_800_000_000));
    assert_eq!(p.location, Location::Local);
    assert_eq!(p.exit, PublicExit::None);
    assert!(!p.has_browser());
    assert!(p.browser.is_none());
    assert!(!p.persona_enabled);
    assert!(!p.agents_enabled);
    assert!(!p.vault_enabled);
    assert!(!p.encrypted);
    assert!(p.vault_id.is_none(), "offline ephemeral starts with no vault_id");
}

#[test]
fn prune_expired_ephemeral_stops_running_expired_and_cleans_stopped_orphans() {
    let (store, host, vault) = (FakeStore::default(), FakeHost, FakeVault::default());
    let svc = ProfileService::new(&store, &host, &vault);
    let runtime = MultiRuntime::new(&store, &vault);
    let disks = FakeDisks::default();
    let keys = FakeKeys;
    let mut rng = StdRng::seed_from_u64(22);

    let now = 1_700_001_000;
    let permanent = svc.create("Permanent", &mut rng).unwrap();
    let (expired_running, _) = svc.create_ephemeral(Some(now - 60), &mut rng).unwrap();
    let (expired_stopped, _) = svc.create_ephemeral(Some(now), &mut rng).unwrap();
    let (stopped_no_ttl, _) = svc.create_ephemeral(None, &mut rng).unwrap();
    let (active_future, _) = svc.create_ephemeral(Some(now + 600), &mut rng).unwrap();
    let (active_no_ttl, _) = svc.create_ephemeral(None, &mut rng).unwrap();

    let _ = svc.set_exit(&expired_running.id, &Exit::System).unwrap();
    runtime.running.borrow_mut().insert(expired_running.id.clone());
    runtime.running.borrow_mut().insert(permanent.id.clone());
    runtime.running.borrow_mut().insert(active_future.id.clone());
    runtime.running.borrow_mut().insert(active_no_ttl.id.clone());

    let report = svc
        .prune_expired_ephemeral(now, &runtime, &disks, &keys, &NoopLocalCrypt)
        .unwrap();
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert_eq!(report.pruned.len(), 3);
    assert!(report.pruned.contains(&expired_running.id));
    assert!(report.pruned.contains(&expired_stopped.id));
    assert!(report.pruned.contains(&stopped_no_ttl.id));

    // Running expired VM and stopped orphans (including no-TTL) were deleted.
    assert!(!runtime.running.borrow().contains(&expired_running.id));
    assert!(svc.get(&expired_running.id).is_err());
    assert!(svc.get(&expired_stopped.id).is_err());
    assert!(svc.get(&stopped_no_ttl.id).is_err());

    // Permanent and active running non-expired ephemerals remain intact.
    assert!(svc.get(&permanent.id).is_ok());
    assert!(runtime.running.borrow().contains(&permanent.id));
    assert!(svc.get(&active_future.id).is_ok());
    assert!(svc.get(&active_no_ttl.id).is_ok());
}

#[test]
fn a_disposable_whose_session_holds_its_lease_is_never_pruned() {
    let (store, host, vault) = (FakeStore::default(), FakeHost, FakeVault::default());
    let svc = ProfileService::new(&store, &host, &vault);
    let runtime = MultiRuntime::new(&store, &vault);
    let (disks, keys) = (FakeDisks::default(), FakeKeys);
    let mut rng = StdRng::seed_from_u64(23);
    let now = 1_700_001_000;

    // Stopped while its session still sets it up, even past its expiry.
    let (being_set_up, lease) = svc.create_ephemeral(Some(now - 1), &mut rng).unwrap();
    let (orphan, _) = svc.create_ephemeral(None, &mut rng).unwrap();
    let report = svc
        .prune_expired_ephemeral(now, &runtime, &disks, &keys, &NoopLocalCrypt)
        .unwrap();
    assert_eq!(report.pruned, vec![orphan.id.clone()]);
    assert!(svc.get(&being_set_up.id).is_ok(), "its session's to end");
    assert!(
        store.leased.held(&being_set_up.id),
        "the prune let go only its own try"
    );

    // Past its time, a running one its stuck session holds is stopped, not deleted.
    runtime.running.borrow_mut().insert(being_set_up.id.clone());
    let report = svc
        .prune_expired_ephemeral(now, &runtime, &disks, &keys, &NoopLocalCrypt)
        .unwrap();
    assert_eq!(report.stopped, vec![being_set_up.id.clone()]);
    assert!(report.pruned.is_empty());
    assert!(!runtime.running.borrow().contains(&being_set_up.id));
    assert!(svc.get(&being_set_up.id).is_ok(), "its session deletes it");
    // One that has not expired is left running.
    let (fresh, _fresh_lease) = svc.create_ephemeral(Some(now + 600), &mut rng).unwrap();
    runtime.running.borrow_mut().insert(fresh.id.clone());
    let report = svc
        .prune_expired_ephemeral(now, &runtime, &disks, &keys, &NoopLocalCrypt)
        .unwrap();
    assert!(report.stopped.is_empty());
    assert!(runtime.running.borrow().contains(&fresh.id));

    drop(lease);
    let report = svc
        .prune_expired_ephemeral(now, &runtime, &disks, &keys, &NoopLocalCrypt)
        .unwrap();
    assert_eq!(
        report.pruned,
        vec![being_set_up.id.clone()],
        "a dead session's is an orphan"
    );
}

#[test]
fn keep_ephemeral_protects_profile_from_future_pruning() {
    let (store, host, vault) = (FakeStore::default(), FakeHost, FakeVault::default());
    let svc = ProfileService::new(&store, &host, &vault);
    let runtime = MultiRuntime::new(&store, &vault);
    let disks = FakeDisks::default();
    let keys = FakeKeys;
    let mut rng = StdRng::seed_from_u64(33);

    let (disp, _) = svc.create_ephemeral(Some(1_700_000_100), &mut rng).unwrap();
    let kept = svc.keep_ephemeral(&disp.id).unwrap();
    assert!(!kept.ephemeral);
    assert_eq!(kept.ephemeral_expires_at, None);

    let report = svc
        .prune_expired_ephemeral(u64::MAX, &runtime, &disks, &keys, &NoopLocalCrypt)
        .unwrap();
    assert!(report.pruned.is_empty());
    assert!(report.failed.is_empty());
    assert!(svc.get(&disp.id).is_ok());
}

#[test]
fn offline_ephemeral_prunes_cleanly_even_when_vault_is_locked() {
    use crate::ports::PortResult;
    use anclav_domain::{ProfileSecrets, VaultId};

    struct LockedVault;
    impl SecretVault for LockedVault {
        fn get(&self, _: &VaultId) -> PortResult<ProfileSecrets> {
            Err("vault is locked".into())
        }
        fn set(&self, _: &VaultId, _: &ProfileSecrets) -> PortResult<()> {
            Err("vault is locked".into())
        }
        fn keys(&self) -> PortResult<Vec<VaultId>> {
            Err("vault is locked".into())
        }
    }

    let (store, host, vault) = (FakeStore::default(), FakeHost, LockedVault);
    let runtime_vault = FakeVault::default();
    let svc = ProfileService::new(&store, &host, &vault);
    let runtime = MultiRuntime::new(&store, &runtime_vault);
    let disks = FakeDisks::default();
    let keys = FakeKeys;
    let mut rng = StdRng::seed_from_u64(44);

    let (disp, _) = svc.create_ephemeral(None, &mut rng).unwrap();
    assert!(disp.vault_id.is_none());
    let report = svc
        .prune_expired_ephemeral(1_700_000_000, &runtime, &disks, &keys, &NoopLocalCrypt)
        .unwrap();
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert_eq!(report.pruned, vec![disp.id.clone()]);
    assert!(svc.get(&disp.id).is_err());
}

#[test]
fn prune_skips_unleased_ephemeral_kept_between_listing_and_lock() {
    let (store, host, vault) = (FakeStore::default(), FakeHost, FakeVault::default());
    let svc = ProfileService::new(&store, &host, &vault);
    let runtime = MultiRuntime::new(&store, &vault);
    let (disks, keys) = (FakeDisks::default(), FakeKeys);
    let mut rng = StdRng::seed_from_u64(55);
    let now = 1_700_002_000;

    // Running expired unleased ephemeral kept concurrently after `self.list()`.
    let (disp, _) = svc.create_ephemeral(Some(now - 60), &mut rng).unwrap();
    runtime.running.borrow_mut().insert(disp.id.clone());
    let mut kept = disp.clone();
    kept.ephemeral = false;
    kept.ephemeral_expires_at = None;
    *store.saved_meanwhile.borrow_mut() = Some(kept);

    let report = svc
        .prune_expired_ephemeral(now, &runtime, &disks, &keys, &NoopLocalCrypt)
        .unwrap();
    assert!(report.pruned.is_empty(), "{:?}", report.pruned);
    assert!(report.stopped.is_empty(), "{:?}", report.stopped);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert!(
        runtime.running.borrow().contains(&disp.id),
        "kept machine must not be stopped"
    );
    let stored = svc.get(&disp.id).expect("kept profile must not be deleted");
    assert!(!stored.ephemeral);
    assert_eq!(stored.ephemeral_expires_at, None);

    // Stopped orphan kept concurrently after `self.list()` is also preserved.
    let (orphan, _) = svc.create_ephemeral(None, &mut rng).unwrap();
    let mut kept_orphan = orphan.clone();
    kept_orphan.ephemeral = false;
    kept_orphan.ephemeral_expires_at = None;
    *store.saved_meanwhile.borrow_mut() = Some(kept_orphan);

    let report = svc
        .prune_expired_ephemeral(now, &runtime, &disks, &keys, &NoopLocalCrypt)
        .unwrap();
    assert!(report.pruned.is_empty(), "{:?}", report.pruned);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert!(!svc.get(&orphan.id).unwrap().ephemeral);
}

#[test]
fn prune_skips_leased_ephemeral_kept_between_listing_and_stop() {
    let (store, host, vault) = (FakeStore::default(), FakeHost, FakeVault::default());
    let svc = ProfileService::new(&store, &host, &vault);
    let runtime = MultiRuntime::new(&store, &vault);
    let (disks, keys) = (FakeDisks::default(), FakeKeys);
    let mut rng = StdRng::seed_from_u64(56);
    let now = 1_700_002_000;

    // Session holds the lease while expired, and `--keep` converts the profile after `self.list()`.
    let (disp, _lease) = svc.create_ephemeral(Some(now - 60), &mut rng).unwrap();
    runtime.running.borrow_mut().insert(disp.id.clone());
    let mut kept = disp.clone();
    kept.ephemeral = false;
    kept.ephemeral_expires_at = None;
    *store.saved_meanwhile.borrow_mut() = Some(kept);

    let report = svc
        .prune_expired_ephemeral(now, &runtime, &disks, &keys, &NoopLocalCrypt)
        .unwrap();
    assert!(report.pruned.is_empty(), "{:?}", report.pruned);
    assert!(report.stopped.is_empty(), "{:?}", report.stopped);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert!(
        runtime.running.borrow().contains(&disp.id),
        "kept leased machine must not be stopped"
    );
    assert!(!svc.get(&disp.id).unwrap().ephemeral);
}

#[test]
fn prune_skips_ephemeral_when_profile_lock_is_busy() {
    let (store, host, vault) = (FakeStore::default(), FakeHost, FakeVault::default());
    let svc = ProfileService::new(&store, &host, &vault);
    let runtime = MultiRuntime::new(&store, &vault);
    let (disks, keys) = (FakeDisks::default(), FakeKeys);
    let mut rng = StdRng::seed_from_u64(57);
    let now = 1_700_002_000;

    let (disp, _) = svc.create_ephemeral(Some(now - 60), &mut rng).unwrap();
    runtime.running.borrow_mut().insert(disp.id.clone());
    store.busy.borrow_mut().insert(disp.id.clone());

    let report = svc
        .prune_expired_ephemeral(now, &runtime, &disks, &keys, &NoopLocalCrypt)
        .unwrap();
    assert!(report.pruned.is_empty());
    assert!(report.stopped.is_empty());
    assert!(report.failed.is_empty());
    assert!(runtime.running.borrow().contains(&disp.id));
    assert!(svc.get(&disp.id).is_ok());
}
