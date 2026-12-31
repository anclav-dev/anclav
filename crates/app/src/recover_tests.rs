//! A clone, an encryption or a machine cut short by a crash, and what the
//! next run and the recovery make of it.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;

use anclav_domain::{DiskKey, Profile, ProfileId, ProfileSecrets, SnapshotId, SnapshotMeta, VaultId};
use rand::SeedableRng;
use rand::rngs::StdRng;

use super::*;
use crate::IdlePolicy;
use crate::fakes::{FakeDisks, FakeHost, FakeImages, FakeKeys, FakeRuntime, FakeStore, FakeVault};
use crate::machines::MachineService;
use crate::ports::PortResult;

/// Encrypted containers as the real ones behave: one per profile, made once.
#[derive(Debug, Default)]
struct Containers {
    made: RefCell<HashSet<ProfileId>>,
    /// Made, but cut short before it took any space.
    empty: RefCell<HashSet<ProfileId>>,
    mounted: RefCell<HashSet<ProfileId>>,
    removed: Cell<usize>,
}

impl LocalCrypt for Containers {
    fn available(&self) -> Result<(), AppError> {
        Ok(())
    }
    fn create(&self, id: &ProfileId, _: &DiskKey, _: u32) -> Result<(), AppError> {
        if !self.made.borrow_mut().insert(id.clone()) {
            return Err(AppError::Encryption(anclav_domain::EncryptionError::Container(
                "encrypted container already exists".into(),
            )));
        }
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
    fn disk_usage_bytes(&self, id: &ProfileId) -> u64 {
        u64::from(self.has_container(id) && !self.empty.borrow().contains(id)) * 4096
    }
    fn has_container(&self, id: &ProfileId) -> bool {
        self.made.borrow().contains(id)
    }
    fn remove_container(&self, id: &ProfileId) -> Result<(), AppError> {
        if self.made.borrow_mut().remove(id) {
            self.removed.set(self.removed.get() + 1);
        }
        Ok(())
    }
}

struct NoSnapshots;
impl SnapshotStore for NoSnapshots {
    fn list(&self, _: &ProfileId) -> PortResult<Vec<SnapshotMeta>> {
        Ok(Vec::new())
    }
    fn get(&self, _: &ProfileId, _: &SnapshotId) -> PortResult<Option<SnapshotMeta>> {
        Ok(None)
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
    fn delete(&self, _: &ProfileId, _: &SnapshotId) -> PortResult<bool> {
        Ok(false)
    }
}

struct World {
    store: FakeStore,
    vault: FakeVault,
    disks: FakeDisks,
    runtime: FakeRuntime,
    crypt: Containers,
}

impl World {
    fn new() -> Self {
        let disks = FakeDisks::default();
        let runtime = FakeRuntime::on(&disks);
        Self {
            store: FakeStore::default(),
            vault: FakeVault::default(),
            disks,
            runtime,
            crypt: Containers::default(),
        }
    }
    fn svc(&self) -> ProfileService<'_, FakeStore, FakeHost, FakeVault> {
        ProfileService::new(&self.store, &FakeHost, &self.vault)
    }
    fn recover(&self) -> Recovered {
        self.svc().recover_interrupted(&RecoverWith {
            runtime: &self.runtime,
            disks: &self.disks,
            keys: &FakeKeys,
            crypt: &self.crypt,
            snapshots: &NoSnapshots,
        })
    }
    fn work(&self) -> Profile {
        let p = self.svc().create("Work", &mut StdRng::seed_from_u64(1)).unwrap();
        self.disks
            .raw_disks
            .borrow_mut()
            .insert(p.id.clone(), b"the person's disk".to_vec());
        p
    }
    /// What `encrypt` left when its process died copying the disk.
    fn encryption_cut_short(&self, p: &Profile) -> VaultId {
        let vid = VaultId::generate(&mut StdRng::seed_from_u64(9));
        let mut kept = self.store.load(&p.id).unwrap().unwrap();
        kept.vault_id = Some(vid.clone());
        self.store.save(&kept).unwrap();
        let stale = ProfileSecrets {
            disk_key: Some(DiskKey::generate(&mut StdRng::seed_from_u64(3))),
            ..ProfileSecrets::default()
        };
        self.vault.set(&vid, &stale).unwrap();
        self.crypt.made.borrow_mut().insert(p.id.clone());
        self.crypt.mounted.borrow_mut().insert(p.id.clone());
        vid
    }
}

#[test]
fn an_encryption_cut_short_does_not_stand_in_the_way_of_the_next() {
    let w = World::new();
    let p = w.work();
    w.encryption_cut_short(&p);
    let done = w
        .svc()
        .encrypt_local_profile(&p.id, &w.runtime, &w.disks, &w.crypt, &NoSnapshots)
        .unwrap();
    assert!(done.profile.encrypted);
    assert_eq!(w.crypt.removed.get(), 1, "the half-made container goes first");
    assert!(!w.crypt.is_mounted(&p.id));
}

#[test]
fn an_encryptions_leftovers_are_let_go_and_its_key_forgotten() {
    let w = World::new();
    let p = w.work();
    let vid = w.encryption_cut_short(&p);
    let recovered = w.recover();
    assert_eq!(recovered.detached, vec![p.id.clone()], "{recovered:?}");
    assert!(!w.crypt.is_mounted(&p.id), "its plaintext stays readable");
    assert_eq!(w.crypt.removed.get(), 1);
    assert!(w.vault.get(&vid).unwrap().disk_key.is_none());
    assert!(!w.store.load(&p.id).unwrap().unwrap().encrypted);
}

#[test]
fn a_clone_cut_short_never_boots_a_fresh_disk_and_is_removed() {
    let w = World::new();
    let p = w.work();
    *w.disks.die_copying.borrow_mut() = true;
    let died = catch_unwind(AssertUnwindSafe(|| {
        w.svc()
            .clone_local_profile(&p.id, Some("Copy"), &w.runtime, &w.disks, &w.crypt)
    }));
    assert!(died.is_err());
    *w.disks.die_copying.borrow_mut() = false;
    let half = w
        .svc()
        .list()
        .unwrap()
        .into_iter()
        .find(|c| c.id != p.id)
        .unwrap();
    let machines = MachineService {
        store: &w.store,
        images: &FakeImages,
        disks: &w.disks,
        keys: &FakeKeys,
        runtime: &w.runtime,
        vault: &w.vault,
        proxies: &crate::NoProxies,
        crypt: &crate::NoopLocalCrypt,
        idle: IdlePolicy::default(),
    };
    assert!(
        machines.start(&half.id).is_err(),
        "it booted an empty disk as the copy"
    );
    let recovered = w.recover();
    assert_eq!(recovered.removed, vec![half.id.clone()], "{recovered:?}");
    assert!(w.store.load(&half.id).unwrap().is_none());
    assert!(w.store.unfinished().unwrap().is_empty());
    assert!(w.store.load(&p.id).unwrap().is_some(), "the source stays");
}

#[test]
fn a_whole_clone_is_not_marked_and_a_running_machines_container_stays() {
    let w = World::new();
    let p = w.work();
    let clone = w
        .svc()
        .clone_local_profile(&p.id, Some("Copy"), &w.runtime, &w.disks, &w.crypt)
        .unwrap();
    assert!(
        w.store.unfinished().unwrap().is_empty(),
        "a whole clone is not marked"
    );
    let mut enc = w.store.load(&p.id).unwrap().unwrap();
    enc.encrypted = true;
    w.store.save(&enc).unwrap();
    w.crypt.mounted.borrow_mut().insert(p.id.clone());
    // The fake runs one machine for every profile: running, none is touched.
    w.runtime.set_phase(crate::ports::MachinePhase::Ready);
    assert_eq!(w.recover(), Recovered::default());
    assert!(
        w.crypt.is_mounted(&p.id),
        "a running machine's container was let go"
    );
    assert!(w.store.load(&clone.id).unwrap().is_some());
}

#[test]
fn a_container_cut_short_before_it_took_any_space_is_removed_too() {
    let w = World::new();
    let p = w.work();
    let vid = w.encryption_cut_short(&p);
    w.crypt.mounted.borrow_mut().remove(&p.id);
    w.crypt.empty.borrow_mut().insert(p.id.clone());
    w.recover();
    assert_eq!(
        w.crypt.removed.get(),
        1,
        "it stood in the way of the next encryption"
    );
    assert!(w.vault.get(&vid).unwrap().disk_key.is_none());
    // And the next encryption is not refused for it.
    w.encryption_cut_short(&p);
    w.crypt.mounted.borrow_mut().remove(&p.id);
    w.crypt.empty.borrow_mut().insert(p.id.clone());
    let done = w
        .svc()
        .encrypt_local_profile(&p.id, &w.runtime, &w.disks, &w.crypt, &NoSnapshots)
        .unwrap();
    assert!(done.profile.encrypted);
}

#[test]
fn a_stopped_machines_container_is_not_waited_for_while_another_step_holds_the_profile() {
    let w = World::new();
    let p = w.work();
    w.crypt.mounted.borrow_mut().insert(p.id.clone());
    // An encryption in another process holds the profile's lock for minutes.
    w.store.busy.borrow_mut().insert(p.id.clone());
    let let_go = w
        .svc()
        .lock_stopped_container(&p.id, &w.runtime, &w.crypt)
        .unwrap();
    assert!(!let_go);
    assert!(w.crypt.is_mounted(&p.id), "the step holding the lock uses it");
    w.store.busy.borrow_mut().clear();
    assert!(
        w.svc()
            .lock_stopped_container(&p.id, &w.runtime, &w.crypt)
            .unwrap()
    );
}

#[test]
fn plain_recovery_drops_stale_container_before_purging_pre_restore_backup() {
    /// Models `FsSnapshots::purge_stale_temp_dirs` + `has_any_live_disk`: if a stale
    /// container still exists when cleanup runs, it looks like a live disk and causes
    /// `.pre-restore-backup-*` to be deleted instead of restored to `disk.raw`.
    struct ContainerAwareSnapshots<'a> {
        crypt: &'a Containers,
        disk_raw: RefCell<Option<Vec<u8>>>,
        backup: RefCell<Option<Vec<u8>>>,
        staged: RefCell<Option<Vec<u8>>>,
    }
    impl SnapshotStore for ContainerAwareSnapshots<'_> {
        fn list(&self, _: &ProfileId) -> PortResult<Vec<SnapshotMeta>> {
            Ok(Vec::new())
        }
        fn get(&self, _: &ProfileId, _: &SnapshotId) -> PortResult<Option<SnapshotMeta>> {
            Ok(None)
        }
        fn has_disk(&self, _: &ProfileId, _: bool) -> PortResult<bool> {
            Ok(self.disk_raw.borrow().is_some())
        }
        fn create(&self, _: &ProfileId, _: &SnapshotId, _: &str, _: u64, _: bool) -> PortResult<SnapshotMeta> {
            Err("unused".into())
        }
        fn restore(&self, _: &ProfileId, _: &SnapshotId, _: bool, _: Option<&SnapshotMeta>) -> PortResult<()> {
            Ok(())
        }
        fn delete(&self, _: &ProfileId, _: &SnapshotId) -> PortResult<bool> {
            Ok(false)
        }
        fn purge_stale_temp_dirs(&self, id: &ProfileId) -> PortResult<()> {
            let has_live = self.disk_raw.borrow().is_some() || self.crypt.has_container(id);
            if !has_live && let Some(saved) = self.backup.borrow_mut().take() {
                *self.disk_raw.borrow_mut() = Some(saved);
            }
            if self.disk_raw.borrow().is_some() || self.crypt.has_container(id) {
                self.backup.borrow_mut().take();
                self.staged.borrow_mut().take();
            }
            Ok(())
        }
    }

    let w = World::new();
    let p = w.svc().create("BothInterrupted", &mut StdRng::seed_from_u64(7)).unwrap();
    let vid = w.encryption_cut_short(&p);
    let snaps = ContainerAwareSnapshots {
        crypt: &w.crypt,
        disk_raw: RefCell::new(None),
        backup: RefCell::new(Some(b"precious disk".to_vec())),
        staged: RefCell::new(Some(b"older snapshot".to_vec())),
    };

    let recovered = w.svc().recover_interrupted(&RecoverWith {
        runtime: &w.runtime,
        disks: &w.disks,
        keys: &FakeKeys,
        crypt: &w.crypt,
        snapshots: &snaps,
    });

    assert!(recovered.failed.is_empty(), "{recovered:?}");
    assert_eq!(recovered.detached, vec![p.id.clone()]);
    assert!(!w.crypt.has_container(&p.id));
    assert!(!w.crypt.is_mounted(&p.id));
    assert_eq!(snaps.disk_raw.borrow().as_deref(), Some(&b"precious disk"[..]));
    assert!(snaps.backup.borrow().is_none());
    assert!(snaps.staged.borrow().is_none());
    assert!(w.vault.get(&vid).unwrap().disk_key.is_none());
}
