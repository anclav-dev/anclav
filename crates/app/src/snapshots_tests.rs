//! Unit tests for [`SnapshotService`] invariants and rollback semantics.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use anclav_domain::{
    DiskKey, Location, ProfileId, SNAPSHOT_NAME_MAX_LEN, SNAPSHOTS_MAX_PER_PROFILE, ServerId, SnapshotError,
    SnapshotId, SnapshotMeta,
};
use rand::SeedableRng;
use rand::rngs::StdRng;

use crate::error::AppError;
use crate::fakes::{FakeHost, FakeRuntime, FakeStore, FakeVault};
use crate::ports::{LocalCrypt, MachineRuntime, PortResult, ProfileStore, SnapshotStore};
use crate::profiles::ProfileService;
use crate::snapshots::SnapshotService;

#[derive(Debug, Default)]
struct FakeCrypt {
    mounted: RefCell<HashSet<ProfileId>>,
}

impl LocalCrypt for FakeCrypt {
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

type SnapshotMap = HashMap<SnapshotId, (SnapshotMeta, Vec<u8>)>;

#[derive(Debug, Default)]
struct FakeSnapshots {
    /// Live disk payload per `(profile_id, encrypted)`.
    disks: RefCell<HashMap<(ProfileId, bool), Vec<u8>>>,
    /// Stored snapshots per `profile_id`: `(SnapshotMeta, payload_bytes)`.
    items: RefCell<HashMap<ProfileId, SnapshotMap>>,
    fail_restore: RefCell<bool>,
}

impl FakeSnapshots {
    fn put_disk(&self, id: &ProfileId, encrypted: bool, bytes: &[u8]) {
        self.disks
            .borrow_mut()
            .insert((id.clone(), encrypted), bytes.to_vec());
    }

    fn disk_bytes(&self, id: &ProfileId, encrypted: bool) -> Option<Vec<u8>> {
        self.disks.borrow().get(&(id.clone(), encrypted)).cloned()
    }
}

impl SnapshotStore for FakeSnapshots {
    fn list(&self, id: &ProfileId) -> PortResult<Vec<SnapshotMeta>> {
        let map = self.items.borrow();
        let mut out: Vec<SnapshotMeta> = map
            .get(id)
            .into_iter()
            .flat_map(|m| m.values().map(|(meta, _)| meta.clone()))
            .collect();
        out.sort_by(|a, b| {
            b.created_at_secs
                .cmp(&a.created_at_secs)
                .then_with(|| b.id.cmp(&a.id))
        });
        Ok(out)
    }

    fn get(&self, id: &ProfileId, snapshot_id: &SnapshotId) -> PortResult<Option<SnapshotMeta>> {
        Ok(self
            .items
            .borrow()
            .get(id)
            .and_then(|m| m.get(snapshot_id))
            .map(|(meta, _)| meta.clone()))
    }

    fn has_disk(&self, id: &ProfileId, encrypted: bool) -> PortResult<bool> {
        Ok(self.disks.borrow().contains_key(&(id.clone(), encrypted)))
    }

    fn create(
        &self,
        id: &ProfileId,
        snapshot_id: &SnapshotId,
        name: &str,
        created_at_secs: u64,
        encrypted: bool,
    ) -> PortResult<SnapshotMeta> {
        let payload = self
            .disks
            .borrow()
            .get(&(id.clone(), encrypted))
            .cloned()
            .ok_or("disk missing")?;
        let meta = SnapshotMeta {
            id: snapshot_id.clone(),
            name: name.to_owned(),
            created_at_secs,
            encrypted,
            size_bytes: payload.len() as u64,
            logical_bytes: (!encrypted).then_some(payload.len() as u64),
        };
        self.items
            .borrow_mut()
            .entry(id.clone())
            .or_default()
            .insert(snapshot_id.clone(), (meta.clone(), payload));
        Ok(meta)
    }

    fn restore(
        &self,
        id: &ProfileId,
        snapshot_id: &SnapshotId,
        encrypted: bool,
        _: Option<&SnapshotMeta>,
    ) -> PortResult<()> {
        if *self.fail_restore.borrow() {
            return Err("simulated swap failure".into());
        }
        let payload = self
            .items
            .borrow()
            .get(id)
            .and_then(|m| m.get(snapshot_id))
            .map(|(_, bytes)| bytes.clone())
            .ok_or("snapshot missing")?;
        self.disks.borrow_mut().insert((id.clone(), encrypted), payload);
        Ok(())
    }

    fn delete(&self, id: &ProfileId, snapshot_id: &SnapshotId) -> PortResult<bool> {
        Ok(self
            .items
            .borrow_mut()
            .get_mut(id)
            .and_then(|m| m.remove(snapshot_id))
            .is_some())
    }
}

struct Env {
    store: FakeStore,
    host: FakeHost,
    vault: FakeVault,
    runtime: FakeRuntime,
    crypt: FakeCrypt,
    snapshots: FakeSnapshots,
}

impl Env {
    fn new() -> Self {
        Self {
            store: FakeStore::default(),
            host: FakeHost,
            vault: FakeVault::default(),
            runtime: FakeRuntime::default(),
            crypt: FakeCrypt::default(),
            snapshots: FakeSnapshots::default(),
        }
    }

    fn service(&self) -> SnapshotService<'_, FakeStore, FakeRuntime, FakeCrypt, FakeSnapshots> {
        SnapshotService {
            profiles: &self.store,
            runtime: &self.runtime,
            crypt: &self.crypt,
            snapshots: &self.snapshots,
        }
    }

    fn make_local_profile(&self, name: &str, encrypted: bool) -> ProfileId {
        let svc = ProfileService::new(&self.store, &self.host, &self.vault);
        let mut rng = StdRng::seed_from_u64(42);
        let mut profile = svc.create(name, &mut rng).unwrap();
        profile.encrypted = encrypted;
        self.store.save(&profile).unwrap();
        profile.id
    }

    fn make_remote_profile(&self, name: &str) -> ProfileId {
        let svc = ProfileService::new(&self.store, &self.host, &self.vault);
        let mut rng = StdRng::seed_from_u64(99);
        let device = svc.draw(&mut rng);
        let resources = svc.new_resources();
        let server_id = ServerId::try_from("0123456789abcdef").unwrap();
        let profile = svc
            .create_with(name, device, resources, Location::Server(server_id))
            .unwrap();
        profile.id
    }
}

#[test]
fn create_list_newest_first_restore_exact_bytes_and_delete() {
    let env = Env::new();
    let id = env.make_local_profile("Dev", false);
    env.snapshots.put_disk(&id, false, b"disk-v1");

    let s1 = env.service().create_at(&id, Some("  Initial  "), 1_000).unwrap();
    assert_eq!(s1.name, "Initial");
    assert!(!s1.encrypted);
    assert_eq!(s1.size_bytes, 7);

    env.snapshots.put_disk(&id, false, b"disk-v2-changed");
    let s2 = env.service().create_at(&id, None, 2_000).unwrap();
    assert!(s2.name.starts_with("Snapshot 1970-01-01"));

    let listed = env.service().list(&id).unwrap();
    assert_eq!(listed.len(), 2);
    assert_eq!(listed[0].id, s2.id);
    assert_eq!(listed[1].id, s1.id);

    env.snapshots.put_disk(&id, false, b"disk-v3-broken");
    let restored = env.service().restore(&id, &s1.id).unwrap();
    assert_eq!(restored.id, s1.id);
    assert_eq!(
        env.snapshots.disk_bytes(&id, false).as_deref(),
        Some(&b"disk-v1"[..])
    );

    // Simulated restore failure leaves live bytes untouched.
    *env.snapshots.fail_restore.borrow_mut() = true;
    assert!(env.service().restore(&id, &s2.id).is_err());
    assert_eq!(
        env.snapshots.disk_bytes(&id, false).as_deref(),
        Some(&b"disk-v1"[..])
    );
    *env.snapshots.fail_restore.borrow_mut() = false;

    env.service().delete(&id, &s1.id).unwrap();
    assert_eq!(env.service().list(&id).unwrap().len(), 1);
    assert!(matches!(
        env.service().delete(&id, &s1.id),
        Err(AppError::Snapshot(SnapshotError::NotFound(_)))
    ));
}

#[test]
fn refuses_running_remote_missing_disk_mounted_container_and_encryption_mismatch() {
    let env = Env::new();
    let local = env.make_local_profile("Local", false);
    let remote = env.make_remote_profile("Remote");

    // Missing disk refused with clean NoDisk error.
    assert!(matches!(
        env.service().create_at(&local, Some("First"), 100),
        Err(AppError::Snapshot(SnapshotError::NoDisk))
    ));

    // Remote profile refused on all operations.
    assert!(matches!(env.service().list(&remote), Err(AppError::OnServer(_))));
    assert!(matches!(
        env.service().create_at(&remote, Some("Remote"), 100),
        Err(AppError::OnServer(_))
    ));
    let any_id = SnapshotId::try_from("s-100-deadbeef").unwrap();
    assert!(matches!(
        env.service().restore(&remote, &any_id),
        Err(AppError::OnServer(_))
    ));
    assert!(matches!(
        env.service().delete(&remote, &any_id),
        Err(AppError::OnServer(_))
    ));

    // Running profile refused for create and restore.
    env.snapshots.put_disk(&local, false, b"live");
    let snap = env.service().create_at(&local, Some("Clean"), 200).unwrap();
    env.runtime.set_ready(&local);
    assert!(matches!(
        env.service().create_at(&local, Some("While running"), 300),
        Err(AppError::Running(_))
    ));
    assert!(matches!(
        env.service().restore(&local, &snap.id),
        Err(AppError::Running(_))
    ));
    env.runtime.stop(&local, std::time::Duration::ZERO).unwrap();

    // Mounted encrypted container refused for create and restore.
    env.crypt.mounted.borrow_mut().insert(local.clone());
    assert!(matches!(
        env.service().create_at(&local, Some("Mounted"), 400),
        Err(AppError::Snapshot(SnapshotError::ContainerMounted))
    ));
    assert!(matches!(
        env.service().restore(&local, &snap.id),
        Err(AppError::Snapshot(SnapshotError::ContainerMounted))
    ));
    env.crypt.mounted.borrow_mut().remove(&local);

    // Encryption mismatch refused when profile flips encrypted state.
    let mut profile = env.store.load(&local).unwrap().unwrap();
    profile.encrypted = true;
    env.store.save(&profile).unwrap();
    assert!(matches!(
        env.service().restore(&local, &snap.id),
        Err(AppError::Snapshot(SnapshotError::EncryptionMismatch))
    ));
}

#[test]
fn enforces_name_validation_and_per_profile_snapshot_cap() {
    let env = Env::new();
    let id = env.make_local_profile("CapTest", false);
    env.snapshots.put_disk(&id, false, b"bytes");

    assert!(matches!(
        env.service().create_at(&id, Some("   "), 1),
        Err(AppError::Snapshot(SnapshotError::EmptyName))
    ));
    assert!(matches!(
        env.service().create_at(&id, Some("bad\nname"), 1),
        Err(AppError::Snapshot(SnapshotError::ControlChars))
    ));
    assert!(matches!(
        env.service()
            .create_at(&id, Some(&"x".repeat(SNAPSHOT_NAME_MAX_LEN + 1)), 1),
        Err(AppError::Snapshot(SnapshotError::NameTooLong { .. }))
    ));

    for i in 0..SNAPSHOTS_MAX_PER_PROFILE {
        env.service()
            .create_at(&id, Some(&format!("Snap {i}")), 1_000 + i as u64)
            .unwrap();
    }
    let saved = env.service().list(&id).unwrap();
    env.snapshots.put_disk(&id, false, b"unsaved work");
    assert!(matches!(
        env.service().restore_with_options(&id, &saved[0].id, true),
        Err(AppError::Snapshot(SnapshotError::TooMany { .. }))
    ));
    assert_eq!(env.snapshots.disk_bytes(&id, false).unwrap(), b"unsaved work");
    assert_eq!(env.service().list(&id).unwrap(), saved);
    assert!(matches!(
        env.service().create_at(&id, Some("One too many"), 2_000),
        Err(AppError::Snapshot(SnapshotError::TooMany { max })) if max == SNAPSHOTS_MAX_PER_PROFILE
    ));
}

#[test]
fn restore_resets_applied_revision_and_harness_permissions_and_preserves_on_failure() {
    let env = Env::new();
    let id = env.make_local_profile("RevReset", false);
    env.snapshots.put_disk(&id, false, b"disk-v1");
    let snap = env.service().create_at(&id, Some("Before renew"), 500).unwrap();

    let mut perms = anclav_domain::HarnessPermissions::default();
    perms.set(
        anclav_domain::Harness::ClaudeCode,
        anclav_domain::PermissionMode::FullAccess,
    );
    let state = crate::ports::MachineState {
        applied_revision: Some(3),
        harness_permissions: Some(perms.clone()),
        ..crate::ports::MachineState::default()
    };
    env.store.set_state(&id, &state).unwrap();

    // Failed restore must leave `applied_revision` and `harness_permissions` untouched.
    *env.snapshots.fail_restore.borrow_mut() = true;
    assert!(env.service().restore(&id, &snap.id).is_err());
    let svc = env.service();
    let err = svc.restore_with_options(&id, &snap.id, true).unwrap_err();
    let items = svc.list(&id).unwrap();
    let saved = items.iter().find(|s| s.id != snap.id).unwrap();
    assert!(err.to_string().contains(saved.id.as_str()));
    assert!(err.to_string().contains("simulated swap failure"));
    let after_fail = env.store.state(&id).unwrap();
    assert_eq!(after_fail.applied_revision, Some(3));
    assert_eq!(after_fail.harness_permissions, Some(perms));
    *env.snapshots.fail_restore.borrow_mut() = false;

    // Successful restore clears `applied_revision` and `harness_permissions` so next boot
    // re-provisions `profile.device` and reconciles harness permission launchers.
    env.service().restore(&id, &snap.id).unwrap();
    let after_ok = env.store.state(&id).unwrap();
    assert_eq!(after_ok.applied_revision, None);
    assert_eq!(after_ok.harness_permissions, None);
}

#[path = "snapshots_project_tests.rs"]
mod projects;
