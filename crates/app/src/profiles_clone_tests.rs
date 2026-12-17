//! Unit tests for profile `notes` / `tags` and 1-click local profile `clone`.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use anclav_domain::{
    ApiKey, DiskKey, EncryptionError, Exit, ExitPin, ExitSecrets, FolderId, Harness, HostBuildMode, Location,
    ProfileId, ProfileMetaError, ProfileSecrets, Provider, ProxyId, PublicExit, ServerId, VaultEntry,
    VaultEntryId, VaultSecret,
};
use rand::SeedableRng;
use rand::rngs::StdRng;

use crate::error::AppError;
use crate::fakes::{FakeDisks, FakeHost, FakeRuntime, FakeStore, FakeVault};
use crate::ports::{LocalCrypt, ProfileStore, SecretVault};
use crate::profiles::ProfileService;

#[derive(Debug, Default)]
struct CloneFakeCrypt {
    fail_create: RefCell<bool>,
    fail_mount_second: RefCell<bool>,
    fail_detach_ids: RefCell<HashSet<ProfileId>>,
    mount_calls: RefCell<usize>,
    created: RefCell<HashMap<ProfileId, (DiskKey, u32)>>,
    mounted: RefCell<HashSet<ProfileId>>,
    removed_containers: RefCell<Vec<ProfileId>>,
}

impl LocalCrypt for CloneFakeCrypt {
    fn available(&self) -> Result<(), AppError> {
        Ok(())
    }

    fn create(&self, id: &ProfileId, key: &DiskKey, max_size_gib: u32) -> Result<(), AppError> {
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
        let call = {
            let mut n = self.mount_calls.borrow_mut();
            *n += 1;
            *n
        };
        if *self.fail_mount_second.borrow() && call == 2 {
            return Err(AppError::Encryption(EncryptionError::Container(
                "mount dst failed".into(),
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
        if self.fail_detach_ids.borrow().contains(id) {
            return Err(AppError::Encryption(EncryptionError::Container(
                "detach busy".into(),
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
        self.removed_containers.borrow_mut().push(id.clone());
        self.created.borrow_mut().remove(id);
        Ok(())
    }
}

#[test]
fn set_notes_and_tags_validates_normalizes_and_clears() {
    let store = FakeStore::default();
    let vault = FakeVault::default();
    let svc = ProfileService::new(&store, &FakeHost, &vault);
    let mut rng = StdRng::seed_from_u64(10);
    let p = svc.create("Work", &mut rng).unwrap();

    let updated = svc
        .set_notes_and_tags(
            &p.id,
            Some("  Prod staging\r\n\x00note  "),
            &["Work".into(), "rust".into(), "WORK".into()],
        )
        .unwrap();
    assert_eq!(updated.notes.as_deref(), Some("Prod staging\nnote"));
    assert_eq!(updated.tags, vec!["work", "rust"]);

    // Empty notes clears to None; empty tags clears to [].
    let cleared = svc.set_notes_and_tags(&p.id, Some("   "), &[]).unwrap();
    assert_eq!(cleared.notes, None);
    assert!(cleared.tags.is_empty());

    // Invalid tag fails without mutating stored profile.
    assert!(matches!(
        svc.set_notes_and_tags(&p.id, Some("keep?"), &["a,b".into()]),
        Err(AppError::ProfileMeta(ProfileMetaError::TagInvalid))
    ));
    assert_eq!(svc.get(&p.id).unwrap().notes, None);
}

#[test]
fn clone_unencrypted_profile_duplicates_disk_and_config_with_fresh_identity_and_no_secrets() {
    let store = FakeStore::default();
    let vault = FakeVault::default();
    let disks = FakeDisks::default();
    let runtime = FakeRuntime::on(&disks);
    let crypt = CloneFakeCrypt::default();
    let svc = ProfileService::new(&store, &FakeHost, &vault);
    let mut rng = StdRng::seed_from_u64(20);

    let folder = FolderId::generate(&mut rng);
    let mut src = svc
        .create_in_folder(
            "Work",
            svc.draw(&mut rng),
            svc.new_resources(),
            Location::Local,
            Some(folder.clone()),
        )
        .unwrap();
    src.notes = Some("Main dev machine".into());
    src.tags = vec!["work".into(), "rust".into()];
    src.harnesses.insert(Harness::ClaudeCode, "1.2.3".into());
    let slot = |n: &str| anclav_domain::SlotName::try_from(n.to_owned()).unwrap();
    let (set, _) = anclav_domain::AccountSet::begin(slot("Personal"), slot("Work")).unwrap();
    src.accounts.insert(Harness::ClaudeCode, set);
    src.providers.insert(Provider::Anthropic);
    src.host_build_mode = HostBuildMode::Full;
    src.exit = PublicExit::Saved {
        id: ProxyId::generate(&mut rng),
    };
    src.exit_pin = ExitPin::Country {
        expected: Some("NL".into()),
    };
    store.save(&src).unwrap();

    // Populate source vault with an API key and a Vault password entry.
    let mut src_secrets = ProfileSecrets {
        exit: ExitSecrets::default(),
        ..ProfileSecrets::default()
    };
    src_secrets.providers.insert(
        Provider::Anthropic,
        ApiKey::try_from("sk-ant-12345678".to_owned()).unwrap(),
    );
    src_secrets.vault.push(VaultEntry {
        id: VaultEntryId::generate(&mut rng),
        label: "GitHub".into(),
        username: "dev".into(),
        url: None,
        secret: VaultSecret::new("super-secret-pw".into()),
        totp_secret: None,
        notes: None,
        updated_at_unix: 1,
    });
    vault.set(src.vault_id.as_ref().unwrap(), &src_secrets).unwrap();
    disks
        .raw_disks
        .borrow_mut()
        .insert(src.id.clone(), b"raw-disk-data".to_vec());

    let cloned = svc
        .clone_local_profile(&src.id, None, &runtime, &disks, &crypt)
        .unwrap();

    assert_ne!(cloned.id, src.id);
    assert_eq!(cloned.name, "Work copy");
    assert_ne!(cloned.vault_id, src.vault_id);
    // Fresh device identity.
    assert_ne!(cloned.device.mac, src.device.mac);
    assert_ne!(cloned.device.machine_id, src.device.machine_id);
    assert_ne!(cloned.device.disk_serial, src.device.disk_serial);
    assert_ne!(cloned.device.fs_uuid, src.device.fs_uuid);
    assert_ne!(cloned.device.part_uuid, src.device.part_uuid);
    // Fresh browser fingerprint seed.
    assert_ne!(
        cloned.browser.as_ref().unwrap().seed(),
        src.browser.as_ref().unwrap().seed()
    );
    // Preserved safe config & metadata.
    assert_eq!(cloned.folder, Some(folder));
    assert_eq!(cloned.notes, src.notes);
    assert_eq!(cloned.tags, src.tags);
    assert_eq!(cloned.harnesses, src.harnesses);
    assert_eq!(cloned.exit, src.exit);
    assert_eq!(cloned.exit_pin, src.exit_pin);
    assert_eq!(cloned.resources, src.resources);
    // Security isolation: no copied vault secrets, API keys, or Full host build mode.
    assert!(cloned.providers.is_empty());
    assert_eq!(cloned.host_build_mode, HostBuildMode::Off);
    let clone_secrets = vault.get(cloned.vault_id.as_ref().unwrap()).unwrap();
    assert!(clone_secrets.is_empty());
    // Disk was cloned.
    assert_eq!(
        disks.raw_disks.borrow().get(&cloned.id).map(Vec::as_slice),
        Some(b"raw-disk-data".as_slice())
    );

    // The other accounts stay behind unless asked for (ADR 0037).
    assert!(cloned.accounts.is_empty());
    // Second clone picks "Work copy 2" and takes them.
    let second = svc
        .clone_with_accounts(&src.id, None, true, &runtime, &disks, &crypt)
        .unwrap();
    assert_eq!(second.name, "Work copy 2");
    assert_eq!(second.accounts, src.accounts);
}

#[test]
fn clone_encrypted_profile_uses_brand_new_disk_key_and_detaches_both_containers() {
    let store = FakeStore::default();
    let vault = FakeVault::default();
    let disks = FakeDisks::default();
    let runtime = FakeRuntime::on(&disks);
    let crypt = CloneFakeCrypt::default();
    let svc = ProfileService::new(&store, &FakeHost, &vault);
    let mut rng = StdRng::seed_from_u64(30);

    let src = svc
        .create_local_encrypted("VaultBox", svc.draw(&mut rng), svc.new_resources(), None, &crypt)
        .unwrap();
    let src_key = vault
        .get(src.vault_id.as_ref().unwrap())
        .unwrap()
        .disk_key
        .unwrap();
    disks.encrypted_disks.borrow_mut().insert(
        PathBuf::from(format!("/crypt/{}/mnt/data.img", src.id)),
        b"encrypted-disk-bytes".to_vec(),
    );

    let cloned = svc
        .clone_local_profile(&src.id, Some("VaultClone"), &runtime, &disks, &crypt)
        .unwrap();
    assert!(cloned.encrypted);
    assert_eq!(cloned.name, "VaultClone");

    let dst_key = vault
        .get(cloned.vault_id.as_ref().unwrap())
        .unwrap()
        .disk_key
        .unwrap();
    assert_ne!(
        dst_key, src_key,
        "clone MUST have an independent AES-256 disk key"
    );
    assert!(!crypt.is_mounted(&src.id), "source container must be detached");
    assert!(!crypt.is_mounted(&cloned.id), "clone container must be detached");
    assert_eq!(
        disks
            .encrypted_disks
            .borrow()
            .get(&PathBuf::from(format!("/crypt/{}/mnt/data.img", cloned.id)))
            .map(Vec::as_slice),
        Some(b"encrypted-disk-bytes".as_slice())
    );
}

#[test]
fn clone_refuses_running_or_remote_profiles_and_rolls_back_on_copy_failure() {
    let store = FakeStore::default();
    let vault = FakeVault::default();
    let disks = FakeDisks::default();
    let running_runtime = FakeRuntime::on(&disks);
    let runtime = FakeRuntime::on(&disks);
    let crypt = CloneFakeCrypt::default();
    let svc = ProfileService::new(&store, &FakeHost, &vault);
    let mut rng = StdRng::seed_from_u64(40);

    // Refuses running profile.
    let running = svc.create("Running", &mut rng).unwrap();
    running_runtime.set_ready(&running.id);
    assert!(matches!(
        svc.clone_local_profile(&running.id, None, &running_runtime, &disks, &crypt),
        Err(AppError::Running(_))
    ));

    // Refuses remote profile.
    let sid = ServerId::try_from("0123456789abcdef").unwrap();
    let remote = svc
        .create_with(
            "Remote",
            svc.draw(&mut rng),
            svc.new_resources(),
            Location::Server(sid),
        )
        .unwrap();
    assert!(matches!(
        svc.clone_local_profile(&remote.id, None, &runtime, &disks, &crypt),
        Err(AppError::OnServer(_))
    ));

    // Rollback on encrypted disk copy failure leaves zero leftover profile, container, or vault key.
    let enc = svc
        .create_local_encrypted("EncFail", svc.draw(&mut rng), svc.new_resources(), None, &crypt)
        .unwrap();
    let profiles_before = svc.list().unwrap().len();
    let keys_before = vault.keys().unwrap().len();
    *disks.fail_copy.borrow_mut() = Some("disk full".into());

    assert!(
        svc.clone_local_profile(&enc.id, Some("FailedClone"), &runtime, &disks, &crypt)
            .is_err()
    );
    assert_eq!(svc.list().unwrap().len(), profiles_before);
    assert_eq!(vault.keys().unwrap().len(), keys_before);
    assert_eq!(crypt.created.borrow().len(), 1);
    assert!(!crypt.is_mounted(&enc.id));

    // Also verifies inline WireGuard exit is sanitized to None (never crashes with SecretMissing).
    *disks.fail_copy.borrow_mut() = None;
    let wg_src = svc.create("WgSrc", &mut rng).unwrap();
    let mut wg_p = svc.get(&wg_src.id).unwrap();
    let exit_wg = Exit::WireGuard(Box::new(
        anclav_domain::WireGuard::from_conf(
            "[Interface]\nPrivateKey = yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBmk=\nAddress = 10.66.0.2/32\n\
             [Peer]\nPublicKey = xTIBA5rboUvnH4htodjb6e697QjLERt1NAB4mZqp8Dg=\nEndpoint = 1.2.3.4:51820\nAllowedIPs = 0.0.0.0/0\n",
        )
        .unwrap(),
    ));
    let (pub_exit, _) = exit_wg.split();
    wg_p.exit = pub_exit;
    store.save(&wg_p).unwrap();
    let wg_clone = svc
        .clone_local_profile(&wg_src.id, Some("WgClone"), &runtime, &disks, &crypt)
        .unwrap();
    assert_eq!(wg_clone.exit, PublicExit::None);
}

#[path = "profiles_clone_rollback_tests.rs"]
mod rollback_tests;
