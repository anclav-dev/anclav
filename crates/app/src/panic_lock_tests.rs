use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

use anclav_domain::{
    DataAnswer, DataAsk, DataRefusal, DiskKey, Endpoint, EnvVar, FileAnswer, FileAsk, FileRefusal,
    GuestVersion, Install, Location, ModelId, ModelsAsk, PlainName, Profile, ProfileId, SecretVar, ServerId,
};
use rand::SeedableRng;
use rand::rngs::StdRng;

use super::*;
use crate::boot::{BootPlan, IdlePolicy, ProjectPlan};
use crate::browser::BrowserRequest;
use crate::fakes::{FakeHost, FakeStore, FakeVault};
use crate::ports::{MachinePhase, MachineReach, MachineState, ProfileLock, UnreadableProfile};
use crate::{AdapterError, ProfileService};

struct SyncProfiles(Mutex<Vec<Profile>>);

impl ProfileStore for SyncProfiles {
    fn list(&self) -> Result<Vec<Profile>, AdapterError> {
        Ok(self.0.lock().unwrap().clone())
    }
    fn unreadable(&self) -> Result<Vec<UnreadableProfile>, AdapterError> {
        Ok(Vec::new())
    }
    fn load(&self, id: &ProfileId) -> Result<Option<Profile>, AdapterError> {
        Ok(self.0.lock().unwrap().iter().find(|p| &p.id == id).cloned())
    }
    fn save(&self, _: &Profile) -> Result<(), AdapterError> {
        Ok(())
    }
    fn create(&self, _: &Profile) -> Result<bool, AdapterError> {
        Ok(true)
    }
    fn lock(&self, _: &ProfileId) -> Result<ProfileLock, AdapterError> {
        Ok(ProfileLock::new(()))
    }
    fn delete(&self, _: &ProfileId) -> Result<(), AdapterError> {
        Ok(())
    }
    fn state(&self, _: &ProfileId) -> Result<MachineState, AdapterError> {
        Ok(MachineState::default())
    }
    fn set_state(&self, _: &ProfileId, _: &MachineState) -> Result<(), AdapterError> {
        Ok(())
    }
}

struct SyncRuntime {
    running: Mutex<HashSet<ProfileId>>,
    fail_stop: HashSet<ProfileId>,
    stopped: Mutex<Vec<ProfileId>>,
}

impl MachineRuntime for SyncRuntime {
    fn guest_protocol(&self) -> u32 {
        1
    }
    fn booted_kernel(&self, _: &ProfileId) -> Result<Option<PathBuf>, AdapterError> {
        Ok(None)
    }
    fn status(&self, id: &ProfileId) -> Result<RuntimeStatus, AdapterError> {
        if self.running.lock().unwrap().contains(id) {
            Ok(RuntimeStatus::Running {
                phase: MachinePhase::Ready,
                applied_revision: None,
                error: None,
                exit: None,
                identity: None,
                network: None,
                projects: Vec::new(),
                browser: None,
                install: None,
                outdated: false,
                memory_given_back: 0,
                reach: MachineReach::Local,
                ports: Vec::new(),
                idle: None,
            })
        } else {
            Ok(RuntimeStatus::Stopped {
                last: None,
                applied_revision: None,
                error: None,
                idle: false,
            })
        }
    }
    fn start(&self, _: &ProfileId, _: &BootPlan) -> Result<(), AdapterError> {
        Ok(())
    }
    fn wait_settled(&self, id: &ProfileId, _: Duration) -> Result<RuntimeStatus, AdapterError> {
        self.status(id)
    }
    fn wait_stopped(&self, id: &ProfileId, _: Duration) -> Result<RuntimeStatus, AdapterError> {
        self.status(id)
    }
    fn stop(&self, id: &ProfileId, _: Duration) -> Result<(), AdapterError> {
        if self.fail_stop.contains(id) {
            return Err("forced stop failed".into());
        }
        self.running.lock().unwrap().remove(id);
        self.stopped.lock().unwrap().push(id.clone());
        Ok(())
    }
    fn ssh_socket(&self, _: &ProfileId) -> PathBuf {
        PathBuf::new()
    }
    fn set_projects(&self, _: &ProfileId, _: &[ProjectPlan]) -> Result<(), AdapterError> {
        Ok(())
    }
    fn accept_file(&self, _: &ProfileId, _: &str, _: &str, _: &str) -> Result<(), AdapterError> {
        Ok(())
    }
    fn guest_version(&self, _: &ProfileId, _: &str, _: &str) -> Result<GuestVersion, AdapterError> {
        unreachable!()
    }
    fn install(&self, _: &ProfileId, _: &[Install], _: &[EnvVar]) -> Result<u64, AdapterError> {
        Ok(0)
    }
    fn uninstall(&self, _: &ProfileId, _: &[PlainName], _: &[EnvVar]) -> Result<(), AdapterError> {
        Ok(())
    }
    fn set_idle(&self, _: &ProfileId, _: IdlePolicy) -> Result<bool, AdapterError> {
        Ok(false)
    }
    fn set_session_secrets(&self, _: &ProfileId, _: &[SecretVar]) -> Result<bool, AdapterError> {
        Ok(false)
    }
    fn set_endpoints(&self, _: &ProfileId, _: &[Endpoint]) -> Result<bool, AdapterError> {
        Ok(false)
    }
    fn list_models(&self, _: &ProfileId, _: &ModelsAsk) -> Result<Vec<ModelId>, AdapterError> {
        Ok(Vec::new())
    }
    fn unsynced_projects(&self, _: &ProfileId) -> Result<Vec<String>, AdapterError> {
        Ok(Vec::new())
    }
    fn browser(&self, _: &ProfileId, _: &BrowserRequest) -> Result<(), AdapterError> {
        Ok(())
    }
    fn browser_data(
        &self,
        _: &ProfileId,
        _: DataAsk,
    ) -> Result<Result<DataAnswer, DataRefusal>, AdapterError> {
        unreachable!()
    }
    fn files(&self, _: &ProfileId, _: FileAsk) -> Result<Result<FileAnswer, FileRefusal>, AdapterError> {
        unreachable!()
    }
    fn view_socket(&self, _: &ProfileId) -> PathBuf {
        PathBuf::new()
    }
    fn remove(&self, _: &ProfileId) -> Result<(), AdapterError> {
        Ok(())
    }
}

#[derive(Debug)]
struct SyncCrypt {
    mounted: Mutex<HashSet<ProfileId>>,
    fail_detach: HashSet<ProfileId>,
    detached: Mutex<BTreeMap<ProfileId, usize>>,
}

impl LocalCrypt for SyncCrypt {
    fn available(&self) -> Result<(), AppError> {
        Ok(())
    }
    fn create(&self, _: &ProfileId, _: &DiskKey, _: u32) -> Result<(), AppError> {
        Ok(())
    }
    fn mount(&self, _: &ProfileId, _: &DiskKey) -> Result<PathBuf, AppError> {
        Ok(PathBuf::new())
    }
    fn detach(&self, id: &ProfileId) -> Result<(), AppError> {
        if self.fail_detach.contains(id) {
            return Err(AppError::Encryption(anclav_domain::EncryptionError::Container(
                "busy".into(),
            )));
        }
        self.mounted.lock().unwrap().remove(id);
        *self.detached.lock().unwrap().entry(id.clone()).or_default() += 1;
        Ok(())
    }
    fn is_mounted(&self, id: &ProfileId) -> bool {
        self.mounted.lock().unwrap().contains(id)
    }
    fn disk_usage_bytes(&self, _: &ProfileId) -> u64 {
        0
    }
    fn remove_container(&self, _: &ProfileId) -> Result<(), AppError> {
        Ok(())
    }
}

fn make_profile(name: &str, encrypted: bool, location: Location, seed: u64) -> Profile {
    let store = FakeStore::default();
    let vault = FakeVault::default();
    let svc = ProfileService::new(&store, &FakeHost, &vault);
    let device = svc.draw(&mut StdRng::seed_from_u64(seed));
    let mut p = svc
        .create_with(name, device, svc.new_resources(), location)
        .unwrap();
    p.encrypted = encrypted;
    p
}

#[test]
fn stops_running_local_vms_detaches_all_encrypted_containers_and_skips_remote() {
    let sid = ServerId::try_from("0123456789abcdef").unwrap();
    let p_run = make_profile("Running Enc", true, Location::Local, 1);
    let p_stopped_enc = make_profile("Idle Enc", true, Location::Local, 2);
    let p_plain = make_profile("Running Plain", false, Location::Local, 3);
    let p_remote = make_profile("Remote Box", true, Location::Server(sid), 4);

    let profiles = SyncProfiles(Mutex::new(vec![
        p_run.clone(),
        p_stopped_enc.clone(),
        p_plain.clone(),
        p_remote.clone(),
    ]));
    let runtime = SyncRuntime {
        running: Mutex::new(HashSet::from([
            p_run.id.clone(),
            p_plain.id.clone(),
            p_remote.id.clone(),
        ])),
        fail_stop: HashSet::new(),
        stopped: Mutex::new(Vec::new()),
    };
    let crypt = SyncCrypt {
        mounted: Mutex::new(HashSet::from([p_run.id.clone(), p_stopped_enc.id.clone()])),
        fail_detach: HashSet::new(),
        detached: Mutex::new(BTreeMap::new()),
    };

    let out = panic_lock_local(&profiles, &runtime, &crypt).unwrap();
    assert_eq!(out.stopped_machines, 2);
    assert_eq!(out.locked_containers, 2);
    assert!(out.errors.is_empty());
    // Remote machine must remain untouched.
    assert!(runtime.running.lock().unwrap().contains(&p_remote.id));
    assert!(!crypt.is_mounted(&p_run.id));
    assert!(!crypt.is_mounted(&p_stopped_enc.id));
}

#[test]
fn continues_and_reports_errors_when_one_stop_or_detach_fails() {
    let p_stuck = make_profile("Stuck VM", true, Location::Local, 5);
    let p_ok = make_profile("Good VM", true, Location::Local, 6);
    let profiles = SyncProfiles(Mutex::new(vec![p_stuck.clone(), p_ok.clone()]));
    let runtime = SyncRuntime {
        running: Mutex::new(HashSet::from([p_stuck.id.clone(), p_ok.id.clone()])),
        fail_stop: HashSet::from([p_stuck.id.clone()]),
        stopped: Mutex::new(Vec::new()),
    };
    let crypt = SyncCrypt {
        mounted: Mutex::new(HashSet::from([p_stuck.id.clone(), p_ok.id.clone()])),
        fail_detach: HashSet::new(),
        detached: Mutex::new(BTreeMap::new()),
    };

    let out = panic_lock_local(&profiles, &runtime, &crypt).unwrap();
    assert_eq!(out.stopped_machines, 1);
    assert_eq!(out.locked_containers, 1);
    assert_eq!(out.errors.len(), 2);
    // Stuck VM container must NOT be detached while VM is still running.
    assert!(crypt.is_mounted(&p_stuck.id));
    assert!(!crypt.is_mounted(&p_ok.id));
}
