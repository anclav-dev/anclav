//! Unit tests verifying post-commit plaintext snapshot purging and cleanup warning surfacing
//! during in-place local disk encryption (`encrypt_local_profile`).

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use anclav_domain::{DiskKey, ProfileId, SnapshotId, SnapshotMeta};
use rand::SeedableRng;
use rand::rngs::StdRng;

use crate::error::AppError;
use crate::fakes::{FakeDisks, FakeHost, FakeRuntime, FakeStore, FakeVault};
use crate::ports::{LocalCrypt, PortResult, ProfileStore, SnapshotStore};
use crate::profiles::ProfileService;

#[derive(Debug, Default)]
struct SimpleCrypt {
    created: Cell<bool>,
    mounted: RefCell<HashSet<ProfileId>>,
}

impl LocalCrypt for SimpleCrypt {
    fn available(&self) -> Result<(), AppError> {
        Ok(())
    }
    fn create(&self, _: &ProfileId, _: &DiskKey, _: u32) -> Result<(), AppError> {
        self.created.set(true);
        Ok(())
    }
    fn mount(&self, id: &ProfileId, _: &DiskKey) -> Result<PathBuf, AppError> {
        self.mounted.borrow_mut().insert(id.clone());
        Ok(PathBuf::from(format!("/crypt/{id}/mnt")))
    }
    fn detach(&self, id: &ProfileId) -> Result<(), AppError> {
        self.mounted.borrow_mut().remove(id);
        Ok(())
    }
    fn is_mounted(&self, id: &ProfileId) -> bool {
        self.mounted.borrow().contains(id)
    }
    fn disk_usage_bytes(&self, _: &ProfileId) -> u64 {
        0
    }
    fn has_container(&self, _: &ProfileId) -> bool {
        false
    }
    fn remove_container(&self, _: &ProfileId) -> Result<(), AppError> {
        Ok(())
    }
}

#[derive(Debug, Default)]
struct TrackingSnapshots {
    fail_recovery: bool,
    items: RefCell<HashMap<ProfileId, Vec<SnapshotMeta>>>,
    stale_temp_dirs: RefCell<HashMap<ProfileId, Vec<String>>>,
    fail_delete: RefCell<Option<String>>,
    fail_purge_stale: RefCell<Option<String>>,
}

impl TrackingSnapshots {
    fn seed(&self, id: &ProfileId, snap: SnapshotMeta) {
        self.items.borrow_mut().entry(id.clone()).or_default().push(snap);
    }

    fn seed_stale(&self, id: &ProfileId, name: &str) {
        self.stale_temp_dirs
            .borrow_mut()
            .entry(id.clone())
            .or_default()
            .push(name.to_owned());
    }
}

impl SnapshotStore for TrackingSnapshots {
    fn list(&self, id: &ProfileId) -> PortResult<Vec<SnapshotMeta>> {
        Ok(self.items.borrow().get(id).cloned().unwrap_or_default())
    }

    fn get(&self, id: &ProfileId, snapshot_id: &SnapshotId) -> PortResult<Option<SnapshotMeta>> {
        Ok(self
            .items
            .borrow()
            .get(id)
            .and_then(|v| v.iter().find(|s| &s.id == snapshot_id))
            .cloned())
    }

    fn has_disk(&self, _: &ProfileId, _: bool) -> PortResult<bool> {
        Ok(true)
    }

    fn create(&self, _: &ProfileId, _: &SnapshotId, _: &str, _: u64, _: bool) -> PortResult<SnapshotMeta> {
        Err("unused".into())
    }

    fn restore(&self, _: &ProfileId, _: &SnapshotId, _: bool, _: Option<&SnapshotMeta>) -> PortResult<()> {
        Ok(())
    }

    fn delete(&self, id: &ProfileId, snapshot_id: &SnapshotId) -> PortResult<bool> {
        if let Some(msg) = self.fail_delete.borrow().clone() {
            return Err(msg.into());
        }
        let mut map = self.items.borrow_mut();
        let Some(list) = map.get_mut(id) else {
            return Ok(false);
        };
        let before = list.len();
        list.retain(|s| &s.id != snapshot_id);
        Ok(list.len() < before)
    }

    fn recover_before_encryption(&self, _: &ProfileId) -> PortResult<()> {
        if self.fail_recovery {
            return Err("ambiguous disk backup".into());
        }
        Ok(())
    }

    fn purge_stale_temp_dirs(&self, id: &ProfileId) -> PortResult<()> {
        if let Some(msg) = self.fail_purge_stale.borrow().clone() {
            return Err(msg.into());
        }
        self.stale_temp_dirs.borrow_mut().remove(id);
        Ok(())
    }
}

fn snap_meta(id: &str, encrypted: bool) -> SnapshotMeta {
    SnapshotMeta {
        id: SnapshotId::try_from(id).unwrap(),
        name: format!("Snap {id}"),
        created_at_secs: 1_000,
        encrypted,
        size_bytes: 4096,
        logical_bytes: None,
    }
}

#[test]
fn encrypt_purges_plaintext_snapshots_and_stale_temp_dirs_after_commit() {
    let store = FakeStore::default();
    let vault = FakeVault::default();
    let disks = FakeDisks::default();
    let runtime = FakeRuntime::on(&disks);
    let crypt = SimpleCrypt::default();
    let snapshots = TrackingSnapshots::default();
    let profiles = ProfileService::new(&store, &FakeHost, &vault);
    let mut rng = StdRng::seed_from_u64(31);
    let p = profiles.create("WithSnaps", &mut rng).unwrap();

    disks
        .raw_disks
        .borrow_mut()
        .insert(p.id.clone(), vec![0x55; 1024]);
    let plain1 = snap_meta("s-1000-aaaaaaaa", false);
    let plain2 = snap_meta("s-2000-bbbbbbbb", false);
    let enc = snap_meta("s-3000-cccccccc", true);
    snapshots.seed(&p.id, plain1);
    snapshots.seed(&p.id, plain2);
    snapshots.seed(&p.id, enc.clone());
    snapshots.seed_stale(&p.id, ".creating-interrupted");
    snapshots.seed_stale(&p.id, ".deleting-interrupted");

    let outcome = profiles
        .encrypt_local_profile(&p.id, &runtime, &disks, &crypt, &snapshots)
        .unwrap();
    assert!(outcome.profile.encrypted);
    assert!(outcome.warnings.is_empty(), "{:?}", outcome.warnings);
    assert_eq!(snapshots.list(&p.id).unwrap(), vec![enc]);
    assert!(snapshots.stale_temp_dirs.borrow().get(&p.id).is_none());
}

#[test]
fn encrypt_preserves_plaintext_snapshots_when_encryption_fails() {
    let store = FakeStore::default();
    let vault = FakeVault::default();
    let disks = FakeDisks::default();
    let runtime = FakeRuntime::on(&disks);
    let crypt = SimpleCrypt::default();
    let snapshots = TrackingSnapshots::default();
    let profiles = ProfileService::new(&store, &FakeHost, &vault);
    let mut rng = StdRng::seed_from_u64(32);
    let p = profiles.create("FailKeepSnaps", &mut rng).unwrap();

    disks.raw_disks.borrow_mut().insert(p.id.clone(), vec![0x11; 512]);
    let plain = snap_meta("s-1000-dddddddd", false);
    snapshots.seed(&p.id, plain.clone());
    snapshots.seed_stale(&p.id, ".creating-stale");
    *disks.fail_copy.borrow_mut() = Some("simulated ENOSPC".into());

    assert!(
        profiles
            .encrypt_local_profile(&p.id, &runtime, &disks, &crypt, &snapshots)
            .is_err()
    );
    assert!(!store.load(&p.id).unwrap().unwrap().encrypted);
    assert_eq!(snapshots.list(&p.id).unwrap(), vec![plain]);
    assert_eq!(
        snapshots.stale_temp_dirs.borrow().get(&p.id).map(Vec::len),
        Some(1)
    );
}

#[test]
fn encrypt_surfaces_disk_snapshot_and_temp_cleanup_failures_as_warnings() {
    let store = FakeStore::default();
    let vault = FakeVault::default();
    let disks = FakeDisks::default();
    let runtime = FakeRuntime::on(&disks);
    let crypt = SimpleCrypt::default();
    let snapshots = TrackingSnapshots::default();
    let profiles = ProfileService::new(&store, &FakeHost, &vault);
    let mut rng = StdRng::seed_from_u64(33);
    let p = profiles.create("WarnClean", &mut rng).unwrap();

    disks.raw_disks.borrow_mut().insert(p.id.clone(), vec![0x22; 512]);
    *disks.fail_remove_unencrypted.borrow_mut() = Some("permission denied on disk.raw".into());
    snapshots.seed(&p.id, snap_meta("s-1000-eeeeeeee", false));
    *snapshots.fail_delete.borrow_mut() = Some("permission denied on snapshot".into());
    *snapshots.fail_purge_stale.borrow_mut() = Some("permission denied on temp dir".into());

    let outcome = profiles
        .encrypt_local_profile(&p.id, &runtime, &disks, &crypt, &snapshots)
        .unwrap();
    assert!(outcome.profile.encrypted);
    assert_eq!(outcome.warnings.len(), 3, "{:?}", outcome.warnings);
    assert!(outcome.warnings[0].contains("unencrypted disk"));
    assert!(outcome.warnings[1].contains("unencrypted snapshot"));
    assert!(outcome.warnings[2].contains("stale snapshot directories"));
}

#[test]
fn failed_restore_recovery_stops_encryption_before_container_creation() {
    let store = FakeStore::default();
    let vault = FakeVault::default();
    let disks = FakeDisks::default();
    let runtime = FakeRuntime::on(&disks);
    let crypt = SimpleCrypt::default();
    let snapshots = TrackingSnapshots {
        fail_recovery: true,
        ..Default::default()
    };
    let profiles = ProfileService::new(&store, &FakeHost, &vault);
    let p = profiles
        .create("Interrupted", &mut StdRng::seed_from_u64(34))
        .unwrap();
    let plain = snap_meta("s-1000-aaaaaaaa", false);
    snapshots.seed(&p.id, plain.clone());
    snapshots.seed_stale(&p.id, ".pre-restore-backup-1");
    crypt.mounted.borrow_mut().insert(p.id.clone());

    let err = profiles
        .encrypt_local_profile(&p.id, &runtime, &disks, &crypt, &snapshots)
        .unwrap_err();
    assert!(err.to_string().contains("ambiguous disk backup"), "{err}");
    assert!(!crypt.created.get());
    assert!(crypt.is_mounted(&p.id));
    assert_eq!(store.load(&p.id).unwrap().as_ref(), Some(&p));
    assert_eq!(snapshots.list(&p.id).unwrap(), vec![plain]);
    assert!(snapshots.stale_temp_dirs.borrow().contains_key(&p.id));
}
