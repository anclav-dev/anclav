//! Tests for encrypted profile placement, vault disk keys, and rollback on servers.

use super::*;

fn encryption_error(err: &AppError) -> Option<&EncryptionError> {
    match err {
        AppError::Encryption(e) => Some(e),
        _ => None,
    }
}

#[test]
fn encrypted_profile_creation_requires_checked_server_with_gocryptfs() {
    let w = World::default();
    let vault = FakeVault::default();
    let profiles = ProfileService::new(&w.profiles, &FakeHost, &vault);
    let device = profiles.draw(&mut StdRng::seed_from_u64(11));
    let res = profiles.new_resources();

    // Local profiles are refused.
    let err = profiles
        .create_encrypted_on_server("LocalEnc", device.clone(), res, Location::Local, None, &w.servers)
        .unwrap_err();
    assert_eq!(encryption_error(&err), Some(&EncryptionError::LocalUnsupported));

    // Unknown server is refused.
    let missing = ServerId::try_from("0123456789abcdef").unwrap();
    let err = profiles
        .create_encrypted_on_server(
            "MissingSrv",
            device.clone(),
            res,
            Location::Server(missing),
            None,
            &w.servers,
        )
        .unwrap_err();
    assert!(matches!(err, AppError::ServerNotFound(_)), "{err:?}");

    // Unchecked server is refused as unusable.
    let s = w.add(KeyChoice::Own("id_ed25519".into()));
    let err = profiles
        .create_encrypted_on_server(
            "Unchecked",
            device.clone(),
            res,
            Location::Server(s.id.clone()),
            None,
            &w.servers,
        )
        .unwrap_err();
    assert!(matches!(err, AppError::ServerUnusable(_)), "{err:?}");

    // Checked server without gocryptfs is refused cleanly.
    *w.remote.probe.borrow_mut() = GOOD.replace("gocryptfs=yes", "gocryptfs=no");
    w.svc().check(&s.id).unwrap();
    let place_err = w.svc().place_encrypted(&s.id).unwrap_err();
    assert!(matches!(
        encryption_error(&place_err),
        Some(EncryptionError::ServerNoGocryptfs(_))
    ));
    let err = profiles
        .create_encrypted_on_server(
            "NoCrypt",
            device,
            res,
            Location::Server(s.id.clone()),
            None,
            &w.servers,
        )
        .unwrap_err();
    assert!(matches!(
        encryption_error(&err),
        Some(EncryptionError::ServerNoGocryptfs(_))
    ));
    assert!(vault.keys().unwrap().is_empty(), "refusals store no key");
}

#[test]
fn encrypted_profile_stores_random_disk_key_and_removes_it_on_delete() {
    let w = World::default();
    let s = w.add(KeyChoice::Own("id_ed25519".into()));
    *w.remote.probe.borrow_mut() = GOOD.into();
    w.svc().check(&s.id).unwrap();
    let loc = w.svc().place_encrypted(&s.id).unwrap();

    let vault = FakeVault::default();
    let profiles = ProfileService::new(&w.profiles, &FakeHost, &vault);
    let device = profiles.draw(&mut StdRng::seed_from_u64(12));
    let p = profiles
        .create_encrypted_on_server("Vaulted", device, profiles.new_resources(), loc, None, &w.servers)
        .unwrap();
    assert!(p.encrypted);
    let vid = p.vault_id.clone().unwrap();
    let kept = SecretVault::get(&vault, &vid).unwrap();
    let key = kept.disk_key.as_ref().unwrap();
    assert_eq!(key.as_str().len(), anclav_domain::DISK_KEY_BYTES * 2);

    profiles
        .delete(
            &p.id,
            &crate::fakes::FakeRuntime::default(),
            &crate::fakes::FakeDisks::default(),
            &crate::fakes::FakeKeys,
            false,
        )
        .unwrap();
    assert!(vault.keys().unwrap().is_empty(), "disk_key removed with profile");
}

#[test]
fn failed_encrypted_profile_creation_cleans_up_vault_key() {
    struct FailingCreate(FakeStore);
    impl ProfileStore for FailingCreate {
        fn list(&self) -> PortResult<Vec<anclav_domain::Profile>> {
            self.0.list()
        }
        fn unreadable(&self) -> PortResult<Vec<crate::ports::UnreadableProfile>> {
            self.0.unreadable()
        }
        fn load(&self, id: &anclav_domain::ProfileId) -> PortResult<Option<anclav_domain::Profile>> {
            self.0.load(id)
        }
        fn save(&self, p: &anclav_domain::Profile) -> PortResult<()> {
            self.0.save(p)
        }
        fn create(&self, _: &anclav_domain::Profile) -> PortResult<bool> {
            Err("simulated disk full".into())
        }
        fn lock(&self, id: &anclav_domain::ProfileId) -> PortResult<crate::ports::ProfileLock> {
            self.0.lock(id)
        }
        fn try_lock(&self, id: &anclav_domain::ProfileId) -> PortResult<Option<crate::ports::ProfileLock>> {
            self.0.try_lock(id)
        }
        fn machine_lock(&self, id: &anclav_domain::ProfileId) -> PortResult<crate::ports::ProfileLock> {
            self.0.machine_lock(id)
        }
        fn claims_lock(&self) -> PortResult<crate::ports::ProfileLock> {
            self.0.claims_lock()
        }
        fn try_lease(&self, id: &anclav_domain::ProfileId) -> PortResult<Option<crate::ports::ProfileLock>> {
            self.0.try_lease(id)
        }
        fn delete(&self, id: &anclav_domain::ProfileId) -> PortResult<()> {
            self.0.delete(id)
        }
        fn state(&self, id: &anclav_domain::ProfileId) -> PortResult<crate::ports::MachineState> {
            self.0.state(id)
        }
        fn set_state(&self, id: &anclav_domain::ProfileId, s: &crate::ports::MachineState) -> PortResult<()> {
            self.0.set_state(id, s)
        }
    }

    let w = World::default();
    let s = w.add(KeyChoice::Own("id_ed25519".into()));
    *w.remote.probe.borrow_mut() = GOOD.into();
    w.svc().check(&s.id).unwrap();

    let store = FailingCreate(FakeStore::default());
    let vault = FakeVault::default();
    let profiles = ProfileService::new(&store, &FakeHost, &vault);
    let device = profiles.draw(&mut StdRng::seed_from_u64(13));
    let err = profiles
        .create_encrypted_on_server(
            "Broken",
            device,
            profiles.new_resources(),
            Location::Server(s.id),
            None,
            &w.servers,
        )
        .unwrap_err();
    assert!(matches!(
        err,
        AppError::Adapter {
            step: "save profile",
            ..
        }
    ));
    assert!(
        vault.keys().unwrap().is_empty(),
        "failed creation rolled back the newly generated disk_key"
    );
}
