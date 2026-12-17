use super::*;

const DISK_KEY: &str = "a1b2c3d4e5f60718293a4b5c6d7e8f90a1b2c3d4e5f60718293a4b5c6d7e8f90";

#[derive(Clone)]
pub(super) struct Profiles(pub(super) Profile);
impl ProfileStore for Profiles {
    fn list(&self) -> PortResult<Vec<Profile>> {
        Ok(vec![self.0.clone()])
    }
    fn unreadable(&self) -> PortResult<Vec<UnreadableProfile>> {
        Ok(vec![])
    }
    fn load(&self, id: &ProfileId) -> PortResult<Option<Profile>> {
        Ok((id == &self.0.id).then(|| self.0.clone()))
    }
    fn save(&self, _: &Profile) -> PortResult<()> {
        unreachable!()
    }
    fn create(&self, _: &Profile) -> PortResult<bool> {
        unreachable!()
    }
    fn try_lock(&self, id: &ProfileId) -> PortResult<Option<ProfileLock>> {
        self.lock(id).map(Some)
    }
    fn lock(&self, _: &ProfileId) -> PortResult<ProfileLock> {
        Ok(ProfileLock::new(()))
    }
    fn machine_lock(&self, _: &ProfileId) -> PortResult<ProfileLock> {
        Ok(ProfileLock::new(()))
    }
    fn claims_lock(&self) -> PortResult<ProfileLock> {
        Ok(ProfileLock::new(()))
    }
    fn try_lease(&self, _: &ProfileId) -> PortResult<Option<ProfileLock>> {
        Ok(Some(ProfileLock::new(())))
    }
    fn delete(&self, _: &ProfileId) -> PortResult<()> {
        unreachable!()
    }
    fn state(&self, _: &ProfileId) -> PortResult<MachineState> {
        Ok(MachineState::default())
    }
    fn set_state(&self, _: &ProfileId, _: &MachineState) -> PortResult<()> {
        Ok(())
    }
}

#[derive(Clone)]
pub(super) struct Servers(pub(super) Server);
impl ServerStore for Servers {
    fn list(&self) -> PortResult<Vec<Server>> {
        Ok(vec![self.0.clone()])
    }
    fn save(&self, _: &Server) -> PortResult<()> {
        unreachable!()
    }
    fn update(&self, _: &ServerId, _: &mut dyn FnMut(&mut Server)) -> PortResult<Option<Server>> {
        unreachable!()
    }
    fn delete(&self, _: &ServerId) -> PortResult<()> {
        unreachable!()
    }
}

#[derive(Clone)]
pub(super) struct Vault {
    pub(super) server: ServerSecrets,
    pub(super) profiles: Arc<Mutex<HashMap<VaultId, ProfileSecrets>>>,
}
impl ServerVault for Vault {
    fn get(&self, _: &ServerId) -> PortResult<ServerSecrets> {
        Ok(self.server.clone())
    }
    fn set(&self, _: &ServerId, _: &ServerSecrets) -> PortResult<()> {
        unreachable!()
    }
}

impl SecretVault for Vault {
    fn get(&self, key: &VaultId) -> PortResult<ProfileSecrets> {
        Ok(self
            .profiles
            .lock()
            .unwrap()
            .get(key)
            .cloned()
            .unwrap_or_default())
    }
    fn set(&self, key: &VaultId, secrets: &ProfileSecrets) -> PortResult<()> {
        let mut map = self.profiles.lock().unwrap();
        if secrets.is_empty() {
            map.remove(key);
        } else {
            map.insert(key.clone(), secrets.clone());
        }
        Ok(())
    }
    fn keys(&self) -> PortResult<Vec<VaultId>> {
        Ok(self.profiles.lock().unwrap().keys().cloned().collect())
    }
}

#[test]
fn encrypted_container_uses_stdin_only_locks_on_stop_and_fails_closed_without_key() {
    if !Path::new(support::SSHD).exists() {
        eprintln!("no sshd here: skipped");
        return;
    }
    let f = fixture_with(true, Some(DISK_KEY));
    let id = f.profile.id.clone();

    // First ensure initializes and unlocks the container via stdin, then makes disk.
    let disk = f.machines.ensure(&id, &f.image, 64).unwrap();
    assert_eq!(disk, f.data.join("profiles/work/disk.raw"));
    assert!(f.data.join("profiles/work.crypt/hash").is_file());
    assert!(f.data.join("profiles/work.mounted").is_file());

    let took = Arc::new(Mutex::new(Vec::new()));
    fake_vmm(f.data.join("run/work"), took);
    let plan = BootPlan::new(
        BootMode::Run,
        &f.profile,
        Exit::None,
        &f.image,
        disk,
        "ssh-ed25519 AAAA".into(),
        "u",
    );
    f.machines.start(&id, &plan).unwrap();
    assert_eq!(
        running_reach(f.machines.status(&id).unwrap()),
        MachineReach::Connected
    );

    // Passphrase never appeared in any file, argv log, or env log.
    assert!(
        holds(f.dir.path(), DISK_KEY.as_bytes()).is_empty(),
        "disk key leaked to argv, env, or a file on disk"
    );
    let calls = std::fs::read_to_string(f.data.join("calls.log")).unwrap();
    assert!(calls.contains("init-crypt work"), "{calls}");
    assert!(calls.contains("unlock work"), "{calls}");

    // Stopping the VM locks the container at rest.
    f.machines.stop(&id, Duration::from_secs(10)).unwrap();
    assert!(
        !f.data.join("profiles/work.mounted").exists(),
        "container must be unmounted/locked after stop"
    );
    let calls = std::fs::read_to_string(f.data.join("calls.log")).unwrap();
    assert!(calls.contains("lock work"), "{calls}");

    // Reading root_fs_uuid on a locked container (e.g. after `anclav-lock@`)
    // unlocks and returns the real UUID instead of falling back to None.
    assert_eq!(
        f.machines.root_fs_uuid(&id).unwrap().as_deref(),
        Some("0b9c1f3e-1111-2222-3333-444455556666")
    );
    f.machines.stop(&id, Duration::from_secs(10)).unwrap();
    assert!(!f.data.join("profiles/work.mounted").exists());

    // Second start reuses the existing container via unlock (no second init-crypt).
    fake_vmm(f.data.join("run/work"), Arc::new(Mutex::new(Vec::new())));
    f.machines.start(&id, &plan).unwrap();
    let calls = std::fs::read_to_string(f.data.join("calls.log")).unwrap();
    assert_eq!(calls.matches("init-crypt work").count(), 1, "{calls}");
    f.machines.stop(&id, Duration::from_secs(10)).unwrap();
    assert!(!f.data.join("profiles/work.mounted").exists());

    // Removing the disk key from the vault makes start fail closed WITHOUT calling start.
    f.secrets.lock().unwrap().clear();
    let start_calls_before = std::fs::read_to_string(f.data.join("calls.log"))
        .unwrap()
        .matches("start work")
        .count();
    let err = f.machines.start(&id, &plan).unwrap_err();
    assert!(
        err.to_string().contains("missing encryption key"),
        "expected missing key error, got: {err}"
    );
    let start_calls_after = std::fs::read_to_string(f.data.join("calls.log"))
        .unwrap()
        .matches("start work")
        .count();
    assert_eq!(
        start_calls_before, start_calls_after,
        "missing key must fail closed without invoking helper start"
    );
    assert!(!f.data.join("profiles/work.mounted").exists());
    let _ = f.remote.call(&f.server, &["-O", "exit"]).command().output();
}
