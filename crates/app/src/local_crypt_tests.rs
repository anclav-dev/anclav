//! Unit tests for local encrypted profile lifecycle using a fake [`LocalCrypt`].

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use anclav_domain::{DiskKey, EncryptionError, Location, ProfileId, ProfileSecrets, Resources};
use rand::SeedableRng;
use rand::rngs::StdRng;

use crate::error::AppError;
use crate::fakes::{FakeDisks, FakeHost, FakeImages, FakeKeys, FakeRuntime, FakeStore, FakeVault};
use crate::machines::MachineService;
use crate::ports::{LocalCrypt, ProfileStore, SecretVault};
use crate::profiles::ProfileService;
use crate::{IdlePolicy, NoProxies};

#[derive(Debug, Default)]
struct FakeLocalCrypt {
    unavailable: RefCell<bool>,
    fail_create: RefCell<bool>,
    fail_detach: RefCell<bool>,
    created: RefCell<HashMap<ProfileId, (DiskKey, u32)>>,
    mounted: RefCell<HashSet<ProfileId>>,
    usage: RefCell<HashMap<ProfileId, u64>>,
    events: RefCell<Vec<String>>,
}

impl FakeLocalCrypt {
    fn events(&self) -> Vec<String> {
        self.events.borrow().clone()
    }
}

impl LocalCrypt for FakeLocalCrypt {
    fn available(&self) -> Result<(), AppError> {
        if *self.unavailable.borrow() {
            return Err(AppError::Encryption(EncryptionError::LocalUnsupported));
        }
        Ok(())
    }

    fn create(&self, id: &ProfileId, key: &DiskKey, max_size_gib: u32) -> Result<(), AppError> {
        self.events
            .borrow_mut()
            .push(format!("create:{id}:{max_size_gib}"));
        if *self.fail_create.borrow() {
            return Err(AppError::Encryption(EncryptionError::Container(
                "simulated create failure".into(),
            )));
        }
        self.created
            .borrow_mut()
            .insert(id.clone(), (key.clone(), max_size_gib));
        self.usage.borrow_mut().insert(id.clone(), 16 * 1024 * 1024);
        Ok(())
    }

    fn mount(&self, id: &ProfileId, key: &DiskKey) -> Result<PathBuf, AppError> {
        self.events.borrow_mut().push(format!("mount:{id}"));
        let created = self.created.borrow();
        let Some((expected, _)) = created.get(id) else {
            return Err(AppError::Encryption(EncryptionError::Container(
                "missing container".into(),
            )));
        };
        if expected != key {
            return Err(AppError::Encryption(EncryptionError::Container(
                "wrong key".into(),
            )));
        }
        self.mounted.borrow_mut().insert(id.clone());
        Ok(PathBuf::from(format!("/crypt/{id}/mnt")))
    }

    fn detach(&self, id: &ProfileId) -> Result<(), AppError> {
        self.events.borrow_mut().push(format!("detach:{id}"));
        if *self.fail_detach.borrow() {
            return Err(AppError::Encryption(EncryptionError::Container(
                "busy container".into(),
            )));
        }
        self.mounted.borrow_mut().remove(id);
        Ok(())
    }

    fn is_mounted(&self, id: &ProfileId) -> bool {
        self.mounted.borrow().contains(id)
    }

    fn disk_usage_bytes(&self, id: &ProfileId) -> u64 {
        self.usage.borrow().get(id).copied().unwrap_or(0)
    }
    fn has_container(&self, id: &ProfileId) -> bool {
        self.disk_usage_bytes(id) > 0
    }

    fn remove_container(&self, id: &ProfileId) -> Result<(), AppError> {
        self.events.borrow_mut().push(format!("remove:{id}"));
        self.created.borrow_mut().remove(id);
        self.usage.borrow_mut().remove(id);
        Ok(())
    }
}

#[test]
fn create_local_encrypted_stores_key_and_creates_container_with_sparse_ceiling() {
    let store = FakeStore::default();
    let vault = FakeVault::default();
    let crypt = FakeLocalCrypt::default();
    let profiles = ProfileService::new(&store, &FakeHost, &vault);
    let device = profiles.draw(&mut StdRng::seed_from_u64(1));
    let res = Resources {
        cores: 4,
        memory_mib: 4096,
        disk_mib: 64 * 1024,
    };

    let p = profiles
        .create_local_encrypted("VaultLocal", device, res, None, &crypt)
        .unwrap();
    assert!(p.encrypted);
    assert_eq!(p.location, Location::Local);
    let vid = p.vault_id.as_ref().unwrap();
    let key = vault.get(vid).unwrap().disk_key.unwrap();
    assert_eq!(key.as_str().len(), anclav_domain::DISK_KEY_BYTES * 2);

    let (stored_key, ceiling_gib) = crypt.created.borrow().get(&p.id).unwrap().clone();
    assert_eq!(stored_key, key);
    // Matches FakeHost's 2048 GiB max_disk_mib ceiling so future disk growth fits cleanly.
    assert_eq!(ceiling_gib, 2048);
    assert!(!crypt.is_mounted(&p.id));
}

#[test]
fn sparse_ceiling_respects_host_max_disk_headroom_and_floor() {
    use super::sparse_ceiling_gib;
    // Small host: floor of 64 GiB applies.
    assert_eq!(sparse_ceiling_gib(16 * 1024, 32 * 1024), 64);
    // Typical host: matches host max_disk_mib so Resources -> Disk can grow all the way.
    assert_eq!(sparse_ceiling_gib(64 * 1024, 1024 * 1024), 1024);
    // Disk near host max: preserves 16 GiB APFS metadata headroom.
    assert_eq!(sparse_ceiling_gib(1020 * 1024, 1024 * 1024), 1036);
}

#[test]
fn create_local_encrypted_refuses_when_unavailable_and_rolls_back_on_container_failure() {
    let store = FakeStore::default();
    let vault = FakeVault::default();
    let crypt = FakeLocalCrypt::default();
    *crypt.unavailable.borrow_mut() = true;
    let profiles = ProfileService::new(&store, &FakeHost, &vault);
    let device = profiles.draw(&mut StdRng::seed_from_u64(2));
    let res = profiles.new_resources();

    let err = profiles
        .create_local_encrypted("Nope", device.clone(), res, None, &crypt)
        .unwrap_err();
    assert!(matches!(
        err,
        AppError::Encryption(EncryptionError::LocalUnsupported)
    ));
    assert!(store.list().unwrap().is_empty());
    assert!(vault.keys().unwrap().is_empty());

    *crypt.unavailable.borrow_mut() = false;
    *crypt.fail_create.borrow_mut() = true;
    let err = profiles
        .create_local_encrypted("Broken", device, res, None, &crypt)
        .unwrap_err();
    assert!(matches!(err, AppError::Encryption(EncryptionError::Container(_))));
    assert!(store.list().unwrap().is_empty(), "profile rolled back");
    assert!(vault.keys().unwrap().is_empty(), "vault key rolled back");
}

#[test]
fn start_mounts_container_uses_data_img_and_stop_detaches() {
    let store = FakeStore::default();
    let vault = FakeVault::default();
    let disks = FakeDisks::default();
    let runtime = FakeRuntime::on(&disks);
    let crypt = FakeLocalCrypt::default();
    let profiles = ProfileService::new(&store, &FakeHost, &vault);
    let device = profiles.draw(&mut StdRng::seed_from_u64(3));
    let p = profiles
        .create_local_encrypted("WorkEnc", device, profiles.new_resources(), None, &crypt)
        .unwrap();

    let machines = MachineService {
        store: &store,
        images: &FakeImages,
        disks: &disks,
        keys: &FakeKeys,
        runtime: &runtime,
        vault: &vault,
        proxies: &NoProxies,
        crypt: &crypt,
        idle: IdlePolicy::default(),
    };

    // Disk usage is reported even while stopped.
    assert_eq!(machines.disk_bytes(&p.id).unwrap(), Some(16 * 1024 * 1024));

    machines.start(&p.id).unwrap();
    assert!(crypt.is_mounted(&p.id));
    let plans = runtime.plans();
    assert_eq!(plans.len(), 2, "provision + run boots");
    let expected_disk = PathBuf::from(format!("/crypt/{}/mnt/data.img", p.id));
    assert_eq!(plans[0].disk, expected_disk);
    assert_eq!(plans[1].disk, expected_disk);
    // Its records (logs, journal, sync state) are kept in the container too (W21-04).
    let sealed = PathBuf::from(format!("/crypt/{}/mnt/run", p.id));
    assert_eq!(plans[0].records.as_ref(), Some(&sealed));
    assert_eq!(plans[1].records.as_ref(), Some(&sealed));

    machines.stop(&p.id).unwrap();
    assert!(!crypt.is_mounted(&p.id));
    assert_eq!(machines.disk_bytes(&p.id).unwrap(), Some(16 * 1024 * 1024));
}

#[test]
fn start_fails_closed_when_disk_key_is_missing_and_detaches_on_mid_start_failure() {
    let store = FakeStore::default();
    let vault = FakeVault::default();
    let disks = FakeDisks::default();
    let runtime = FakeRuntime::on(&disks);
    let crypt = FakeLocalCrypt::default();
    let profiles = ProfileService::new(&store, &FakeHost, &vault);
    let device = profiles.draw(&mut StdRng::seed_from_u64(4));
    let p = profiles
        .create_local_encrypted("MissingKey", device, profiles.new_resources(), None, &crypt)
        .unwrap();
    let vid = p.vault_id.clone().unwrap();
    let saved_key = vault.get(&vid).unwrap();

    let machines = MachineService {
        store: &store,
        images: &FakeImages,
        disks: &disks,
        keys: &FakeKeys,
        runtime: &runtime,
        vault: &vault,
        proxies: &NoProxies,
        crypt: &crypt,
        idle: IdlePolicy::default(),
    };

    // Remove key -> start fails closed without mounting or booting.
    vault.set(&vid, &ProfileSecrets::default()).unwrap();
    let err = machines.start(&p.id).unwrap_err();
    assert!(
        matches!(err, AppError::Encryption(EncryptionError::MissingKey(_))),
        "{err:?}"
    );
    assert!(!crypt.is_mounted(&p.id));
    assert!(runtime.plans().is_empty());

    // Restore key, fail provisioning -> start detaches container on cleanup.
    vault.set(&vid, &saved_key).unwrap();
    runtime.fail_provisioning();
    assert!(machines.start(&p.id).is_err());
    assert!(
        !crypt.is_mounted(&p.id),
        "mid-start failure must detach mounted container"
    );
}

#[test]
fn delete_detaches_container_before_removing_profile_and_vault_key() {
    let store = FakeStore::default();
    let vault = FakeVault::default();
    let disks = FakeDisks::default();
    let runtime = FakeRuntime::on(&disks);
    let crypt = FakeLocalCrypt::default();
    let profiles = ProfileService::new(&store, &FakeHost, &vault);
    let device = profiles.draw(&mut StdRng::seed_from_u64(5));
    let p = profiles
        .create_local_encrypted("Doomed", device, profiles.new_resources(), None, &crypt)
        .unwrap();
    crypt.mounted.borrow_mut().insert(p.id.clone());

    // If detach fails, profile and vault key stay intact.
    *crypt.fail_detach.borrow_mut() = true;
    let err = profiles
        .delete_with_crypt(&p.id, &runtime, &disks, &FakeKeys, &crypt, false)
        .unwrap_err();
    assert!(matches!(err, AppError::Encryption(EncryptionError::Container(_))));
    assert!(store.load(&p.id).unwrap().is_some());
    assert!(!vault.keys().unwrap().is_empty());

    // Once detach succeeds, delete detaches and removes profile + vault key.
    *crypt.fail_detach.borrow_mut() = false;
    profiles
        .delete_with_crypt(&p.id, &runtime, &disks, &FakeKeys, &crypt, false)
        .unwrap();
    assert!(!crypt.is_mounted(&p.id));
    assert!(crypt.events().iter().any(|e| e == &format!("detach:{}", p.id)));
    assert!(store.load(&p.id).unwrap().is_none());
    assert!(vault.keys().unwrap().is_empty());
}

#[test]
fn a_locked_profile_whose_sync_state_cannot_be_read_is_not_deleted_without_force() {
    let (store, vault, disks) = (FakeStore::default(), FakeVault::default(), FakeDisks::default());
    let runtime = FakeRuntime::on(&disks);
    let crypt = FakeLocalCrypt::default();
    let profiles = ProfileService::new(&store, &FakeHost, &vault);
    let device = profiles.draw(&mut StdRng::seed_from_u64(6));
    let p = profiles
        .create_local_encrypted("Sealed", device, profiles.new_resources(), None, &crypt)
        .unwrap();
    // Stopped, container closed: its sync state cannot be read.
    *runtime.sync_sealed.borrow_mut() = true;
    let err = profiles
        .delete_with_crypt(&p.id, &runtime, &disks, &FakeKeys, &crypt, false)
        .unwrap_err();
    assert!(
        matches!(&err, AppError::UnsyncedUnknown(id) if *id == p.id),
        "{err:?}"
    );
    assert!(store.load(&p.id).unwrap().is_some(), "nothing removed");
    // Forced, with a secret store that cannot be written (its key lost): the
    // profile and its disk still go together; its secrets are best effort.
    *vault.fail_set.borrow_mut() = true;
    profiles
        .delete_with_crypt(&p.id, &runtime, &disks, &FakeKeys, &crypt, true)
        .unwrap();
    assert!(store.load(&p.id).unwrap().is_none());
    assert!(crypt.events().iter().any(|e| e == &format!("detach:{}", p.id)));
}

#[test]
fn provision_holds_profile_lock_until_run_boot_and_detach_skips_running_vm() {
    use std::cell::Cell;
    use std::rc::Rc;

    let store = FakeStore::default();
    let vault = FakeVault::default();
    let disks = FakeDisks::default();
    let runtime = FakeRuntime::on(&disks);
    let crypt = FakeLocalCrypt::default();
    let profiles = ProfileService::new(&store, &FakeHost, &vault);
    let device = profiles.draw(&mut StdRng::seed_from_u64(6));
    let p = profiles
        .create_local_encrypted("LockHeld", device, profiles.new_resources(), None, &crypt)
        .unwrap();

    // `store.waiting` fires the moment `ProfileLock` is first released.
    // `while_provisioning` runs mid-provision: `lock_released` must still be false then,
    // proving the lock stays held continuously across Provision -> Run!
    let lock_released = Rc::new(Cell::new(false));
    let released_during_provision = Rc::new(Cell::new(true));
    {
        let flag = Rc::clone(&lock_released);
        store.waiting.push(move || flag.set(true));
    }
    {
        let flag = Rc::clone(&lock_released);
        let seen = Rc::clone(&released_during_provision);
        runtime.while_provisioning.push(move || seen.set(flag.get()));
    }

    let machines = MachineService {
        store: &store,
        images: &FakeImages,
        disks: &disks,
        keys: &FakeKeys,
        runtime: &runtime,
        vault: &vault,
        proxies: &NoProxies,
        crypt: &crypt,
        idle: IdlePolicy::default(),
    };
    machines.start(&p.id).unwrap();
    assert!(
        !released_during_provision.get(),
        "ProfileLock must stay held across provisioning for local encrypted profiles"
    );
    assert!(
        lock_released.get(),
        "ProfileLock is released after Run VMM starts"
    );
    assert!(crypt.is_mounted(&p.id));

    // Synchronized detach_local_if_stopped must refuse to detach while VM is Running.
    machines.detach_local_if_stopped(&p.id).unwrap();
    assert!(
        crypt.is_mounted(&p.id),
        "must never detach container while machine is running"
    );

    // Stopping detaches cleanly once status is Stopped under the lock.
    machines.stop(&p.id).unwrap();
    assert!(!crypt.is_mounted(&p.id));
}
