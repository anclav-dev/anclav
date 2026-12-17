//! Rollback, locking, and ephemeral-isolation regression tests for local profile `clone`.

use std::cell::RefCell;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use anclav_domain::{FontSystem, HarnessPermissions, Profile, ProfileId};
use rand::SeedableRng;
use rand::rngs::StdRng;

use super::CloneFakeCrypt;
use crate::fakes::{FakeDisks, FakeHost, FakeRuntime, FakeStore, FakeVault};
use crate::ports::{
    BaseImage, FontDisk, LocalCrypt, MachineDisks, MachineState, PortResult, ProfileLock, ProfileStore,
    SecretVault, UnreadableProfile,
};
use crate::profiles::ProfileService;

struct LockGuard {
    id: ProfileId,
    held: Rc<RefCell<HashSet<ProfileId>>>,
    _inner: ProfileLock,
}

impl Drop for LockGuard {
    fn drop(&mut self) {
        self.held.borrow_mut().remove(&self.id);
    }
}

#[derive(Default)]
struct SpyStore {
    inner: FakeStore,
    fail_create: RefCell<bool>,
    locked_ids: RefCell<Vec<ProfileId>>,
    deleted_ids: RefCell<Vec<ProfileId>>,
    held_locks: Rc<RefCell<HashSet<ProfileId>>>,
}

impl ProfileStore for SpyStore {
    fn list(&self) -> PortResult<Vec<Profile>> {
        self.inner.list()
    }
    fn unreadable(&self) -> PortResult<Vec<UnreadableProfile>> {
        self.inner.unreadable()
    }
    fn load(&self, id: &ProfileId) -> PortResult<Option<Profile>> {
        self.inner.load(id)
    }
    fn save(&self, profile: &Profile) -> PortResult<()> {
        self.inner.save(profile)
    }
    fn create(&self, profile: &Profile) -> PortResult<bool> {
        if *self.fail_create.borrow() {
            return Err("store create failed".into());
        }
        self.inner.create(profile)
    }
    fn try_lock(&self, id: &ProfileId) -> PortResult<Option<ProfileLock>> {
        self.lock(id).map(Some)
    }
    fn lock(&self, id: &ProfileId) -> PortResult<ProfileLock> {
        let inner = self.inner.lock(id)?;
        self.locked_ids.borrow_mut().push(id.clone());
        self.held_locks.borrow_mut().insert(id.clone());
        Ok(ProfileLock::new(LockGuard {
            id: id.clone(),
            held: Rc::clone(&self.held_locks),
            _inner: inner,
        }))
    }
    fn machine_lock(&self, id: &ProfileId) -> PortResult<ProfileLock> {
        self.inner.machine_lock(id)
    }
    fn claims_lock(&self) -> PortResult<ProfileLock> {
        self.inner.claims_lock()
    }
    fn try_lease(&self, id: &ProfileId) -> PortResult<Option<ProfileLock>> {
        self.inner.try_lease(id)
    }
    fn delete(&self, id: &ProfileId) -> PortResult<()> {
        self.deleted_ids.borrow_mut().push(id.clone());
        self.inner.delete(id)
    }
    fn state(&self, id: &ProfileId) -> PortResult<MachineState> {
        self.inner.state(id)
    }
    fn set_state(&self, id: &ProfileId, state: &MachineState) -> PortResult<()> {
        self.inner.set_state(id, state)
    }
    fn harness_permissions(&self, id: &ProfileId) -> PortResult<HarnessPermissions> {
        self.inner.harness_permissions(id)
    }
    fn set_harness_permissions(&self, id: &ProfileId, permissions: &HarnessPermissions) -> PortResult<()> {
        self.inner.set_harness_permissions(id, permissions)
    }
}

struct SpyDisks {
    inner: FakeDisks,
    held_locks: Rc<RefCell<HashSet<ProfileId>>>,
    deleted: RefCell<Vec<ProfileId>>,
    dst_locked_on_copy: RefCell<Vec<bool>>,
    dst_locked_on_delete: RefCell<Vec<bool>>,
}

impl SpyDisks {
    fn new(held_locks: Rc<RefCell<HashSet<ProfileId>>>) -> Self {
        Self {
            inner: FakeDisks::default(),
            held_locks,
            deleted: RefCell::new(Vec::new()),
            dst_locked_on_copy: RefCell::new(Vec::new()),
            dst_locked_on_delete: RefCell::new(Vec::new()),
        }
    }
}

impl MachineDisks for SpyDisks {
    fn ensure(&self, id: &ProfileId, base: &BaseImage, mib: u32) -> PortResult<PathBuf> {
        self.inner.ensure(id, base, mib)
    }
    fn ensure_in(&self, mount_dir: &Path, base: &BaseImage, mib: u32) -> PortResult<PathBuf> {
        self.inner.ensure_in(mount_dir, base, mib)
    }
    fn copy_to_encrypted_dir(&self, id: &ProfileId, mount_dir: &Path) -> PortResult<bool> {
        self.inner.copy_to_encrypted_dir(id, mount_dir)
    }
    fn remove_unencrypted_disk(&self, id: &ProfileId) -> PortResult<()> {
        self.inner.remove_unencrypted_disk(id)
    }
    fn clone_disk(&self, src: &ProfileId, dst: &ProfileId) -> PortResult<bool> {
        self.dst_locked_on_copy
            .borrow_mut()
            .push(self.held_locks.borrow().contains(dst));
        self.inner.clone_disk(src, dst)
    }
    fn copy_encrypted_disk(
        &self,
        src_mount_dir: &Path,
        dst_id: &ProfileId,
        dst_mount_dir: &Path,
    ) -> PortResult<bool> {
        self.dst_locked_on_copy
            .borrow_mut()
            .push(self.held_locks.borrow().contains(dst_id));
        self.inner
            .copy_encrypted_disk(src_mount_dir, dst_id, dst_mount_dir)
    }
    fn root_fs_uuid(&self, id: &ProfileId) -> PortResult<Option<String>> {
        self.inner.root_fs_uuid(id)
    }
    fn root_fs_uuid_at(&self, path: &Path) -> PortResult<Option<String>> {
        self.inner.root_fs_uuid_at(path)
    }
    fn used_bytes(&self, id: &ProfileId) -> PortResult<Option<u64>> {
        self.inner.used_bytes(id)
    }
    fn delete(&self, id: &ProfileId) -> PortResult<()> {
        self.deleted.borrow_mut().push(id.clone());
        self.dst_locked_on_delete
            .borrow_mut()
            .push(self.held_locks.borrow().contains(id));
        self.inner.delete(id)
    }
    fn fonts(&self, system: FontSystem) -> PortResult<Option<FontDisk>> {
        self.inner.fonts(system)
    }
    fn take_fonts(
        &self,
        system: FontSystem,
        dirs: &[PathBuf],
        keep: &dyn Fn(&str) -> bool,
    ) -> PortResult<Option<FontDisk>> {
        self.inner.take_fonts(system, dirs, keep)
    }
}

#[test]
fn failed_store_create_does_not_delete_existing_disk() {
    let store = SpyStore::default();
    let vault = FakeVault::default();
    let disks = SpyDisks::new(Rc::clone(&store.held_locks));
    let runtime = FakeRuntime::on(&disks.inner);
    let crypt = CloneFakeCrypt::default();
    let svc = ProfileService::new(&store, &FakeHost, &vault);
    let mut rng = StdRng::seed_from_u64(51);

    let src = svc.create("Work", &mut rng).unwrap();
    let colliding_id = ProfileId::try_from("work-copy").unwrap();
    disks
        .inner
        .raw_disks
        .borrow_mut()
        .insert(colliding_id.clone(), b"other-profiles-disk".to_vec());

    *store.fail_create.borrow_mut() = true;
    assert!(
        svc.clone_local_profile(&src.id, Some("Work copy"), &runtime, &disks, &crypt)
            .is_err()
    );

    assert!(
        disks.deleted.borrow().is_empty(),
        "must not delete uncreated disk"
    );
    assert!(
        store.deleted_ids.borrow().is_empty(),
        "must not delete uncreated profile"
    );
    assert_eq!(
        disks
            .inner
            .raw_disks
            .borrow()
            .get(&colliding_id)
            .map(Vec::as_slice),
        Some(b"other-profiles-disk".as_slice()),
    );
    assert!(store.locked_ids.borrow().contains(&colliding_id));
    assert!(store.held_locks.borrow().is_empty());
}

#[test]
fn failed_detach_leaves_mounted_container_disk_store_and_vault_untouched() {
    let store = SpyStore::default();
    let vault = FakeVault::default();
    let disks = SpyDisks::new(Rc::clone(&store.held_locks));
    let runtime = FakeRuntime::on(&disks.inner);
    let crypt = CloneFakeCrypt::default();
    let svc = ProfileService::new(&store, &FakeHost, &vault);
    let mut rng = StdRng::seed_from_u64(52);

    let src = svc
        .create_local_encrypted("Vault", svc.draw(&mut rng), svc.new_resources(), None, &crypt)
        .unwrap();
    let clone_id = ProfileId::try_from("vault-copy").unwrap();
    crypt.fail_detach_ids.borrow_mut().insert(clone_id.clone());

    assert!(
        svc.clone_local_profile(&src.id, Some("Vault copy"), &runtime, &disks, &crypt)
            .is_err()
    );

    assert!(
        crypt.is_mounted(&clone_id),
        "destination stays mounted after failed detach"
    );
    assert!(!crypt.is_mounted(&src.id), "source container is still detached");
    assert!(
        crypt.removed_containers.borrow().is_empty(),
        "must not remove container while mounted"
    );
    assert!(
        disks.deleted.borrow().is_empty(),
        "must not delete disk while mounted"
    );
    assert!(
        store.deleted_ids.borrow().is_empty(),
        "must not delete profile record while mounted"
    );
    let kept_profile = store.load(&clone_id).unwrap().expect("profile preserved");
    assert!(
        vault
            .get(kept_profile.vault_id.as_ref().unwrap())
            .unwrap()
            .disk_key
            .is_some(),
        "disk key must remain in vault while container is still mounted"
    );
    assert!(store.held_locks.borrow().is_empty());
}

#[test]
fn clone_holds_destination_lock_across_copy_and_rollback_and_clears_ephemeral() {
    let store = SpyStore::default();
    let vault = FakeVault::default();
    let disks = SpyDisks::new(Rc::clone(&store.held_locks));
    let runtime = FakeRuntime::on(&disks.inner);
    let crypt = CloneFakeCrypt::default();
    let svc = ProfileService::new(&store, &FakeHost, &vault);
    let mut rng = StdRng::seed_from_u64(53);

    let mut src = svc.create("TempBox", &mut rng).unwrap();
    src.ephemeral = true;
    src.ephemeral_expires_at = Some(9_999_999_999);
    store.save(&src).unwrap();
    disks
        .inner
        .raw_disks
        .borrow_mut()
        .insert(src.id.clone(), b"temp-disk".to_vec());

    // Happy path: destination lock held during disk copy, ephemeral cleared.
    let cloned = svc
        .clone_local_profile(&src.id, Some("KeptCopy"), &runtime, &disks, &crypt)
        .unwrap();
    assert!(!cloned.ephemeral);
    assert_eq!(cloned.ephemeral_expires_at, None);
    assert_eq!(*disks.dst_locked_on_copy.borrow(), vec![true]);
    assert!(store.held_locks.borrow().is_empty());

    // Rollback path: destination lock held during rollback disk deletion, then released.
    *disks.inner.fail_copy.borrow_mut() = Some("copy failed".into());
    assert!(
        svc.clone_local_profile(&src.id, Some("BrokenCopy"), &runtime, &disks, &crypt)
            .is_err()
    );
    assert_eq!(*disks.dst_locked_on_delete.borrow(), vec![true]);
    assert!(store.held_locks.borrow().is_empty());
}
