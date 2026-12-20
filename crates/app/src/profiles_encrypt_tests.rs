//! Unit tests for in-place encryption of existing local profiles (`encrypt_local_profile`).

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use anclav_domain::{
    ApiKey, DiskKey, EncryptionError, ExitSecrets, Location, ProfileId, ProfileSecrets, Provider, ServerId,
};
use rand::SeedableRng;
use rand::rngs::StdRng;

use crate::error::AppError;
use crate::fakes::{FakeDisks, FakeHost, FakeRuntime, FakeStore, FakeVault, NoopSnapshots};
use crate::ports::{LocalCrypt, ProfileStore, SecretVault};
use crate::profiles::ProfileService;

#[derive(Debug, Default)]
struct EncryptFakeCrypt {
    unavailable: RefCell<bool>,
    fail_create: RefCell<bool>,
    fail_mount: RefCell<bool>,
    fail_detach: RefCell<bool>,
    created: RefCell<HashMap<ProfileId, (DiskKey, u32)>>,
    mounted: RefCell<HashSet<ProfileId>>,
    events: RefCell<Vec<String>>,
}

impl LocalCrypt for EncryptFakeCrypt {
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
                "create failed".into(),
            )));
        }
        self.created
            .borrow_mut()
            .insert(id.clone(), (key.clone(), max_size_gib));
        Ok(())
    }

    fn mount(&self, id: &ProfileId, key: &DiskKey) -> Result<PathBuf, AppError> {
        self.events.borrow_mut().push(format!("mount:{id}"));
        if *self.fail_mount.borrow() {
            return Err(AppError::Encryption(EncryptionError::Container(
                "mount failed".into(),
            )));
        }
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
                "detach failed".into(),
            )));
        }
        self.mounted.borrow_mut().remove(id);
        Ok(())
    }

    fn is_mounted(&self, id: &ProfileId) -> bool {
        self.mounted.borrow().contains(id)
    }

    fn disk_usage_bytes(&self, id: &ProfileId) -> u64 {
        u64::from(self.created.borrow().contains_key(id)) * 16 * 1024 * 1024
    }
    fn has_container(&self, id: &ProfileId) -> bool {
        self.disk_usage_bytes(id) > 0
    }

    fn remove_container(&self, id: &ProfileId) -> Result<(), AppError> {
        self.events.borrow_mut().push(format!("remove:{id}"));
        self.created.borrow_mut().remove(id);
        Ok(())
    }
}

fn sample_secrets() -> ProfileSecrets {
    let mut secrets = ProfileSecrets {
        exit: ExitSecrets {
            proxy_password: Some("proxy-secret-pass".into()),
            ..ExitSecrets::default()
        },
        ..ProfileSecrets::default()
    };
    secrets.providers.insert(
        Provider::Anthropic,
        ApiKey::try_from("sk-ant-test-key-12345".to_owned()).unwrap(),
    );
    secrets
}

#[test]
fn encrypt_fresh_unbooted_local_profile_without_disk_and_is_idempotent() {
    let store = FakeStore::default();
    let vault = FakeVault::default();
    let disks = FakeDisks::default();
    let runtime = FakeRuntime::on(&disks);
    let crypt = EncryptFakeCrypt::default();
    let profiles = ProfileService::new(&store, &FakeHost, &vault);
    let mut rng = StdRng::seed_from_u64(11);
    let p = profiles.create("FreshLocal", &mut rng).unwrap();
    assert!(!p.encrypted);

    let outcome = profiles
        .encrypt_local_profile(&p.id, &runtime, &disks, &crypt, &NoopSnapshots)
        .unwrap();
    let updated = outcome.profile;
    assert!(outcome.warnings.is_empty());
    assert!(updated.encrypted);
    assert!(!crypt.is_mounted(&p.id));
    assert!(crypt.created.borrow().contains_key(&p.id));
    assert!(disks.encrypted_disks.borrow().is_empty(), "no disk.raw to copy");

    let vid = updated.vault_id.as_ref().unwrap();
    let stored_key = vault.get(vid).unwrap().disk_key.unwrap();
    assert_eq!(crypt.created.borrow().get(&p.id).unwrap().0, stored_key);

    // Calling again is a clean no-op (never double-creates).
    let before = crypt.events.borrow().len();
    let again = profiles
        .encrypt_local_profile(&p.id, &runtime, &disks, &crypt, &NoopSnapshots)
        .unwrap()
        .profile;
    assert!(again.encrypted);
    assert_eq!(crypt.events.borrow().len(), before);
}

#[test]
fn encrypt_existing_profile_migrates_disk_preserves_all_secrets_and_removes_raw_disk() {
    let store = FakeStore::default();
    let vault = FakeVault::default();
    let disks = FakeDisks::default();
    let runtime = FakeRuntime::on(&disks);
    let crypt = EncryptFakeCrypt::default();
    let profiles = ProfileService::new(&store, &FakeHost, &vault);
    let mut rng = StdRng::seed_from_u64(12);
    let p = profiles.create("ExistingWork", &mut rng).unwrap();

    // Seed existing secrets (API key + proxy password) and an existing disk.raw.
    let vid = p.vault_id.clone().unwrap();
    let original = sample_secrets();
    vault.set(&vid, &original).unwrap();
    let disk_bytes = vec![0x42u8; 4096];
    disks
        .raw_disks
        .borrow_mut()
        .insert(p.id.clone(), disk_bytes.clone());

    let updated = profiles
        .encrypt_local_profile(&p.id, &runtime, &disks, &crypt, &NoopSnapshots)
        .unwrap()
        .profile;
    assert!(updated.encrypted);
    assert!(!crypt.is_mounted(&p.id));

    // Every byte of disk.raw is inside the encrypted mount, and disk.raw was deleted after commit.
    let expected_dst = PathBuf::from(format!("/crypt/{}/mnt/data.img", p.id));
    assert_eq!(
        disks.encrypted_disks.borrow().get(&expected_dst),
        Some(&disk_bytes)
    );
    assert!(!disks.raw_disks.borrow().contains_key(&p.id));

    // All prior secrets stay intact alongside the newly generated DiskKey.
    let after = vault.get(&vid).unwrap();
    assert_eq!(after.exit, original.exit);
    assert_eq!(after.providers, original.providers);
    assert!(after.disk_key.is_some());

    // Persisted profile reflects encrypted = true.
    assert!(store.load(&p.id).unwrap().unwrap().encrypted);
    // What earlier runs recorded was copied pre-commit and cleaned up post-commit (W21-04).
    assert_eq!(
        *runtime.calls.borrow(),
        [
            format!("copy records of {} into /crypt/{}/mnt/run", p.id, p.id),
            format!("remove unencrypted records of {}", p.id),
        ]
    );
}

#[test]
fn encrypt_legacy_profile_without_vault_id_generates_one() {
    let store = FakeStore::default();
    let vault = FakeVault::default();
    let disks = FakeDisks::default();
    let runtime = FakeRuntime::on(&disks);
    let crypt = EncryptFakeCrypt::default();
    let profiles = ProfileService::new(&store, &FakeHost, &vault);
    let mut rng = StdRng::seed_from_u64(13);
    let mut p = profiles.create("Legacy", &mut rng).unwrap();
    p.vault_id = None;
    store.save(&p).unwrap();

    let updated = profiles
        .encrypt_local_profile(&p.id, &runtime, &disks, &crypt, &NoopSnapshots)
        .unwrap()
        .profile;
    assert!(updated.encrypted);
    let vid = updated.vault_id.expect("vault_id generated for legacy profile");
    assert!(vault.get(&vid).unwrap().disk_key.is_some());
}

#[test]
fn encrypt_refuses_running_or_remote_profiles() {
    let store = FakeStore::default();
    let vault = FakeVault::default();
    let disks = FakeDisks::default();
    let runtime = FakeRuntime::on(&disks);
    let crypt = EncryptFakeCrypt::default();
    let profiles = ProfileService::new(&store, &FakeHost, &vault);
    let mut rng = StdRng::seed_from_u64(14);

    let local = profiles.create("RunningLocal", &mut rng).unwrap();
    runtime.set_ready(&local.id);
    let err = profiles
        .encrypt_local_profile(&local.id, &runtime, &disks, &crypt, &NoopSnapshots)
        .unwrap_err();
    assert!(matches!(err, AppError::Running(id) if id == local.id));
    assert!(!store.load(&local.id).unwrap().unwrap().encrypted);

    let server_id = ServerId::generate(&mut rng);
    let remote = profiles
        .create_with(
            "RemoteBox",
            profiles.draw(&mut rng),
            profiles.new_resources(),
            Location::Server(server_id),
        )
        .unwrap();
    let err = profiles
        .encrypt_local_profile(&remote.id, &runtime, &disks, &crypt, &NoopSnapshots)
        .unwrap_err();
    assert!(matches!(
        err,
        AppError::Encryption(EncryptionError::LocalUnsupported)
    ));
    assert!(!store.load(&remote.id).unwrap().unwrap().encrypted);
}

#[test]
fn encrypt_rolls_back_container_and_key_preserving_secrets_and_raw_disk_on_copy_or_mount_failure() {
    let store = FakeStore::default();
    let vault = FakeVault::default();
    let disks = FakeDisks::default();
    let runtime = FakeRuntime::on(&disks);
    let crypt = EncryptFakeCrypt::default();
    let profiles = ProfileService::new(&store, &FakeHost, &vault);
    let mut rng = StdRng::seed_from_u64(15);
    let p = profiles.create("RollbackTest", &mut rng).unwrap();

    let vid = p.vault_id.clone().unwrap();
    let original = sample_secrets();
    vault.set(&vid, &original).unwrap();
    let raw_bytes = b"precious-user-disk".to_vec();
    disks
        .raw_disks
        .borrow_mut()
        .insert(p.id.clone(), raw_bytes.clone());

    // Case 1: copy fails mid-way (e.g. ENOSPC).
    *disks.fail_copy.borrow_mut() = Some("not enough free space".into());
    let err = profiles
        .encrypt_local_profile(&p.id, &runtime, &disks, &crypt, &NoopSnapshots)
        .unwrap_err();
    assert!(err.to_string().contains("not enough free space"), "{err}");
    assert!(!crypt.is_mounted(&p.id), "container detached on rollback");
    assert!(
        !crypt.created.borrow().contains_key(&p.id),
        "container removed on rollback"
    );
    assert_eq!(
        vault.get(&vid).unwrap(),
        original,
        "disk_key rolled back, other secrets intact"
    );
    assert!(
        !store.load(&p.id).unwrap().unwrap().encrypted,
        "profile stays unencrypted"
    );
    assert_eq!(
        disks.raw_disks.borrow().get(&p.id),
        Some(&raw_bytes),
        "original disk.raw stays untouched"
    );

    // Case 2: mount fails.
    *disks.fail_copy.borrow_mut() = None;
    *crypt.fail_mount.borrow_mut() = true;
    let err = profiles
        .encrypt_local_profile(&p.id, &runtime, &disks, &crypt, &NoopSnapshots)
        .unwrap_err();
    assert!(matches!(err, AppError::Encryption(EncryptionError::Container(_))));
    assert!(!crypt.created.borrow().contains_key(&p.id));
    assert_eq!(vault.get(&vid).unwrap(), original);
    assert!(!store.load(&p.id).unwrap().unwrap().encrypted);
    assert_eq!(disks.raw_disks.borrow().get(&p.id), Some(&raw_bytes));
}

#[test]
fn a_leftover_container_goes_and_a_failed_create_or_detach_keeps_disk_and_secrets() {
    let store = FakeStore::default();
    let vault = FakeVault::default();
    let disks = FakeDisks::default();
    let runtime = FakeRuntime::on(&disks);
    let crypt = EncryptFakeCrypt::default();
    let profiles = ProfileService::new(&store, &FakeHost, &vault);
    let mut rng = StdRng::seed_from_u64(16);
    let p = profiles.create("SafeRollback", &mut rng).unwrap();

    let vid = p.vault_id.clone().unwrap();
    let original = sample_secrets();
    vault.set(&vid, &original).unwrap();
    let raw_bytes = b"keep-disk-safe".to_vec();
    disks
        .raw_disks
        .borrow_mut()
        .insert(p.id.clone(), raw_bytes.clone());

    // A container beside a profile not encrypted yet is what an interrupted
    // encryption left (W23-03): it goes before this run creates its own; that
    // create fails, and the plain disk and the secrets stay as they were.
    let existing_key = DiskKey::generate(&mut rng);
    crypt
        .created
        .borrow_mut()
        .insert(p.id.clone(), (existing_key, 64));
    *crypt.fail_create.borrow_mut() = true;
    let err = profiles
        .encrypt_local_profile(&p.id, &runtime, &disks, &crypt, &NoopSnapshots)
        .unwrap_err();
    assert!(matches!(err, AppError::Encryption(EncryptionError::Container(_))));
    assert!(!crypt.created.borrow().contains_key(&p.id));
    let events = crypt.events.borrow().clone();
    let removed_at = events.iter().position(|e| e.starts_with("remove:")).unwrap();
    let created_at = events.iter().position(|e| e.starts_with("create:")).unwrap();
    assert!(removed_at < created_at, "{events:?}");
    assert_eq!(events.iter().filter(|e| e.starts_with("remove:")).count(), 1);
    assert_eq!(vault.get(&vid).unwrap(), original);
    assert_eq!(disks.raw_disks.borrow().get(&p.id), Some(&raw_bytes));

    // Fresh attempt where detach fails: rollback must NOT call remove_container while mounted.
    crypt.created.borrow_mut().clear();
    crypt.events.borrow_mut().clear();
    *crypt.fail_create.borrow_mut() = false;
    *crypt.fail_detach.borrow_mut() = true;
    let err = profiles
        .encrypt_local_profile(&p.id, &runtime, &disks, &crypt, &NoopSnapshots)
        .unwrap_err();
    assert!(matches!(err, AppError::Encryption(EncryptionError::Container(_))));
    assert!(
        crypt.is_mounted(&p.id),
        "container remains mounted when detach fails"
    );
    assert!(
        crypt.created.borrow().contains_key(&p.id),
        "mounted container must not be removed"
    );
    assert!(
        !crypt.events.borrow().iter().any(|e| e.starts_with("remove:")),
        "remove_container must not be called when detach fails"
    );
    assert_eq!(vault.get(&vid).unwrap(), original);
    assert!(!store.load(&p.id).unwrap().unwrap().encrypted);
    assert_eq!(disks.raw_disks.borrow().get(&p.id), Some(&raw_bytes));
}
