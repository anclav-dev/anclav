//! Unit tests for local container cleanup in `ProfileService::delete_locked`.

use std::cell::RefCell;
use std::collections::HashSet;
use std::path::PathBuf;
use std::rc::Rc;

use anclav_domain::{DiskKey, EncryptionError, FontSystem, ProfileId};
use rand::SeedableRng;
use rand::rngs::StdRng;

use crate::error::AppError;
use crate::fakes::{FakeDisks, FakeHost, FakeKeys, FakeRuntime, FakeStore, FakeVault};
use crate::ports::{BaseImage, FontDisk, LocalCrypt, MachineDisks, PortResult, ProfileStore};
use crate::profiles::ProfileService;

#[derive(Debug, Default)]
struct OrderCrypt {
    fail_detach: RefCell<bool>,
    mounted: RefCell<HashSet<ProfileId>>,
    containers: RefCell<HashSet<ProfileId>>,
    events: Rc<RefCell<Vec<String>>>,
}

impl LocalCrypt for OrderCrypt {
    fn available(&self) -> Result<(), AppError> {
        Ok(())
    }
    fn create(&self, _: &ProfileId, _: &DiskKey, _: u32) -> Result<(), AppError> {
        Ok(())
    }
    fn mount(&self, id: &ProfileId, _: &DiskKey) -> Result<PathBuf, AppError> {
        self.mounted.borrow_mut().insert(id.clone());
        Ok(PathBuf::from(format!("/crypt/{id}/mnt")))
    }
    fn detach(&self, id: &ProfileId) -> Result<(), AppError> {
        self.events.borrow_mut().push(format!("crypt.detach:{id}"));
        if *self.fail_detach.borrow() {
            return Err(AppError::Encryption(EncryptionError::Container(
                "container busy".into(),
            )));
        }
        self.mounted.borrow_mut().remove(id);
        Ok(())
    }
    fn is_mounted(&self, id: &ProfileId) -> bool {
        self.mounted.borrow().contains(id)
    }
    fn disk_usage_bytes(&self, id: &ProfileId) -> u64 {
        u64::from(self.containers.borrow().contains(id)) * 1024
    }
    fn has_container(&self, id: &ProfileId) -> bool {
        self.containers.borrow().contains(id)
    }
    fn remove_container(&self, id: &ProfileId) -> Result<(), AppError> {
        self.events
            .borrow_mut()
            .push(format!("crypt.remove_container:{id}"));
        self.containers.borrow_mut().remove(id);
        Ok(())
    }
}

#[derive(Debug, Default)]
struct OrderDisks {
    raw_disks: RefCell<HashSet<ProfileId>>,
    events: Rc<RefCell<Vec<String>>>,
}

impl MachineDisks for OrderDisks {
    fn ensure(&self, id: &ProfileId, _: &BaseImage, _: u32) -> PortResult<PathBuf> {
        Ok(PathBuf::from(format!("/disks/{id}.raw")))
    }
    fn root_fs_uuid(&self, _: &ProfileId) -> PortResult<Option<String>> {
        Ok(None)
    }
    fn used_bytes(&self, _: &ProfileId) -> PortResult<Option<u64>> {
        Ok(None)
    }
    fn delete(&self, id: &ProfileId) -> PortResult<()> {
        self.events.borrow_mut().push(format!("disks.delete:{id}"));
        self.raw_disks.borrow_mut().remove(id);
        Ok(())
    }
    fn fonts(&self, _: FontSystem) -> PortResult<Option<FontDisk>> {
        Ok(None)
    }
    fn take_fonts(
        &self,
        _: FontSystem,
        _: &[PathBuf],
        _: &dyn Fn(&str) -> bool,
    ) -> PortResult<Option<FontDisk>> {
        Ok(None)
    }
}

#[test]
fn delete_with_crypt_detaches_and_removes_interrupted_container_before_deleting_disk() {
    let store = FakeStore::default();
    let vault = FakeVault::default();
    let runtime_disks = FakeDisks::default();
    let runtime = FakeRuntime::on(&runtime_disks);
    let events = Rc::new(RefCell::new(Vec::new()));
    let crypt = OrderCrypt {
        events: Rc::clone(&events),
        ..OrderCrypt::default()
    };
    let disks = OrderDisks {
        events: Rc::clone(&events),
        ..OrderDisks::default()
    };
    let profiles = ProfileService::new(&store, &FakeHost, &vault);
    let mut rng = StdRng::seed_from_u64(61);
    let p = profiles.create("InterruptedEncrypt", &mut rng).unwrap();
    assert!(!p.encrypted);

    // Simulate an interrupted `encrypt_local_profile`: mounted container with `encrypted == false`.
    crypt.mounted.borrow_mut().insert(p.id.clone());
    crypt.containers.borrow_mut().insert(p.id.clone());
    disks.raw_disks.borrow_mut().insert(p.id.clone());

    // If detach fails, neither container removal nor disk deletion may run.
    *crypt.fail_detach.borrow_mut() = true;
    let err = profiles
        .delete_with_crypt(&p.id, &runtime, &disks, &FakeKeys, &crypt, false)
        .unwrap_err();
    assert!(matches!(err, AppError::Encryption(EncryptionError::Container(_))));
    assert!(crypt.is_mounted(&p.id));
    assert!(crypt.has_container(&p.id));
    assert!(disks.raw_disks.borrow().contains(&p.id));
    assert!(store.load(&p.id).unwrap().is_some());
    assert_eq!(*events.borrow(), vec![format!("crypt.detach:{}", p.id)]);

    // Once detach succeeds, delete detaches BEFORE remove_container and disks.delete.
    *crypt.fail_detach.borrow_mut() = false;
    events.borrow_mut().clear();
    profiles
        .delete_with_crypt(&p.id, &runtime, &disks, &FakeKeys, &crypt, false)
        .unwrap();
    assert_eq!(
        *events.borrow(),
        vec![
            format!("crypt.detach:{}", p.id),
            format!("crypt.remove_container:{}", p.id),
            format!("disks.delete:{}", p.id),
        ]
    );
    assert!(!crypt.is_mounted(&p.id));
    assert!(!crypt.has_container(&p.id));
    assert!(!disks.raw_disks.borrow().contains(&p.id));
    assert!(store.load(&p.id).unwrap().is_none());
}

#[test]
fn delete_with_crypt_removes_unmounted_interrupted_container_before_deleting_disk() {
    let store = FakeStore::default();
    let vault = FakeVault::default();
    let runtime_disks = FakeDisks::default();
    let runtime = FakeRuntime::on(&runtime_disks);
    let events = Rc::new(RefCell::new(Vec::new()));
    let crypt = OrderCrypt {
        events: Rc::clone(&events),
        ..OrderCrypt::default()
    };
    let disks = OrderDisks {
        events: Rc::clone(&events),
        ..OrderDisks::default()
    };
    let profiles = ProfileService::new(&store, &FakeHost, &vault);
    let mut rng = StdRng::seed_from_u64(62);
    let p = profiles.create("UnmountedLeftover", &mut rng).unwrap();
    assert!(!p.encrypted);

    crypt.containers.borrow_mut().insert(p.id.clone());
    disks.raw_disks.borrow_mut().insert(p.id.clone());

    profiles
        .delete_with_crypt(&p.id, &runtime, &disks, &FakeKeys, &crypt, false)
        .unwrap();
    assert_eq!(
        *events.borrow(),
        vec![
            format!("crypt.remove_container:{}", p.id),
            format!("disks.delete:{}", p.id),
        ]
    );
    assert!(!crypt.has_container(&p.id));
    assert!(store.load(&p.id).unwrap().is_none());
}
