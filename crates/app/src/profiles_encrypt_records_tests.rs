//! Unit tests verifying crash-safe two-phase record migration during `encrypt_local_profile`.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use anclav_domain::{
    DataAnswer, DataAsk, DataRefusal, DiskKey, EncryptionError, Endpoint, EnvVar, FileAnswer, FileAsk,
    FileRefusal, GuestVersion, Install, ModelId, ModelsAsk, PlainName, ProfileId, SecretVar,
};
use rand::SeedableRng;
use rand::rngs::StdRng;

use crate::boot::{BootPlan, IdlePolicy, ProjectPlan};
use crate::browser::BrowserRequest;
use crate::error::AppError;
use crate::fakes::{FAKE_PROTOCOL, FakeDisks, FakeHost, FakeStore, FakeVault, NoopSnapshots};
use crate::ports::{LocalCrypt, MachineRuntime, PortResult, ProfileStore, RuntimeStatus};
use crate::profiles::ProfileService;

#[derive(Debug, Default)]
struct RecordsCrypt {
    fail_detach: RefCell<bool>,
    containers: RefCell<HashSet<ProfileId>>,
    mounted: RefCell<HashSet<ProfileId>>,
    events: Rc<RefCell<Vec<String>>>,
}

impl LocalCrypt for RecordsCrypt {
    fn available(&self) -> Result<(), AppError> {
        Ok(())
    }
    fn create(&self, id: &ProfileId, _: &DiskKey, _: u32) -> Result<(), AppError> {
        self.events.borrow_mut().push(format!("create:{id}"));
        self.containers.borrow_mut().insert(id.clone());
        Ok(())
    }
    fn mount(&self, id: &ProfileId, _: &DiskKey) -> Result<PathBuf, AppError> {
        self.events.borrow_mut().push(format!("mount:{id}"));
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
        u64::from(self.containers.borrow().contains(id)) * 1024
    }
    fn has_container(&self, id: &ProfileId) -> bool {
        self.containers.borrow().contains(id)
    }
    fn remove_container(&self, id: &ProfileId) -> Result<(), AppError> {
        self.events.borrow_mut().push(format!("remove_container:{id}"));
        self.containers.borrow_mut().remove(id);
        Ok(())
    }
}

#[derive(Debug, Default)]
struct RecordsRuntime {
    plain: RefCell<BTreeMap<String, String>>,
    sealed: RefCell<HashMap<PathBuf, BTreeMap<String, String>>>,
    fail_remove: RefCell<Option<String>>,
    events: Rc<RefCell<Vec<String>>>,
}

impl MachineRuntime for RecordsRuntime {
    fn guest_protocol(&self) -> u32 {
        FAKE_PROTOCOL
    }
    fn booted_kernel(&self, _: &ProfileId) -> PortResult<Option<PathBuf>> {
        Ok(None)
    }
    fn status(&self, _: &ProfileId) -> PortResult<RuntimeStatus> {
        Ok(RuntimeStatus::Stopped {
            last: None,
            applied_revision: None,
            error: None,
            idle: false,
        })
    }
    fn start(&self, _: &ProfileId, _: &BootPlan) -> PortResult<()> {
        Ok(())
    }
    fn wait_settled(&self, id: &ProfileId, _: Duration) -> PortResult<RuntimeStatus> {
        self.status(id)
    }
    fn wait_stopped(&self, id: &ProfileId, _: Duration) -> PortResult<RuntimeStatus> {
        self.status(id)
    }
    fn stop(&self, _: &ProfileId, _: Duration) -> PortResult<()> {
        Ok(())
    }
    fn ssh_socket(&self, id: &ProfileId) -> PathBuf {
        PathBuf::from(format!("/run/{id}/ssh.sock"))
    }
    fn set_projects(&self, _: &ProfileId, _: &[ProjectPlan]) -> PortResult<()> {
        Ok(())
    }
    fn accept_file(&self, _: &ProfileId, _: &str, _: &str, _: &str) -> PortResult<()> {
        Ok(())
    }
    fn guest_version(&self, _: &ProfileId, _: &str, _: &str) -> PortResult<GuestVersion> {
        Err("unused".into())
    }
    fn install(&self, _: &ProfileId, _: &[Install], _: &[EnvVar]) -> PortResult<u64> {
        Ok(0)
    }
    fn uninstall(&self, _: &ProfileId, _: &[PlainName], _: &[EnvVar]) -> PortResult<()> {
        Ok(())
    }
    fn set_idle(&self, _: &ProfileId, _: IdlePolicy) -> PortResult<bool> {
        Ok(false)
    }
    fn set_session_secrets(&self, _: &ProfileId, _: &[SecretVar]) -> PortResult<bool> {
        Ok(false)
    }
    fn set_endpoints(&self, _: &ProfileId, _: &[Endpoint]) -> PortResult<bool> {
        Ok(false)
    }
    fn list_models(&self, _: &ProfileId, _: &ModelsAsk) -> PortResult<Vec<ModelId>> {
        Ok(Vec::new())
    }
    fn unsynced_projects(&self, _: &ProfileId) -> PortResult<Vec<String>> {
        Ok(Vec::new())
    }
    fn browser(&self, _: &ProfileId, _: &BrowserRequest) -> PortResult<()> {
        Ok(())
    }
    fn browser_data(&self, _: &ProfileId, _: DataAsk) -> PortResult<Result<DataAnswer, DataRefusal>> {
        Err("unused".into())
    }
    fn files(&self, _: &ProfileId, _: FileAsk) -> PortResult<Result<FileAnswer, FileRefusal>> {
        Err("unused".into())
    }
    fn view_socket(&self, id: &ProfileId) -> PathBuf {
        PathBuf::from(format!("/run/{id}/view.sock"))
    }
    fn remove(&self, _: &ProfileId) -> PortResult<()> {
        Ok(())
    }
    fn copy_records(&self, id: &ProfileId, into: &Path) -> PortResult<()> {
        self.events.borrow_mut().push(format!("copy_records:{id}"));
        self.sealed
            .borrow_mut()
            .insert(into.to_path_buf(), self.plain.borrow().clone());
        Ok(())
    }
    fn remove_unencrypted_records(&self, id: &ProfileId) -> PortResult<()> {
        self.events
            .borrow_mut()
            .push(format!("remove_unencrypted_records:{id}"));
        if let Some(msg) = self.fail_remove.borrow().clone() {
            return Err(msg.into());
        }
        self.plain.borrow_mut().clear();
        Ok(())
    }
}

fn sample_records() -> BTreeMap<String, String> {
    BTreeMap::from([
        ("sync-app.json".to_owned(), r#"{"rev":1}"#.to_owned()),
        ("journal.jsonl".to_owned(), "{\"ok\":true}\n".to_owned()),
        ("activity.json".to_owned(), r#"{"days":2}"#.to_owned()),
        ("net.log".to_owned(), "allow example.com\n".to_owned()),
    ])
}

#[test]
fn encrypt_keeps_plaintext_records_intact_when_detach_or_save_fails() {
    let store = FakeStore::default();
    let vault = FakeVault::default();
    let disks = FakeDisks::default();
    let events = Rc::new(RefCell::new(Vec::new()));
    let crypt = RecordsCrypt {
        events: Rc::clone(&events),
        ..RecordsCrypt::default()
    };
    let runtime = RecordsRuntime {
        plain: RefCell::new(sample_records()),
        events: Rc::clone(&events),
        ..RecordsRuntime::default()
    };
    let profiles = ProfileService::new(&store, &FakeHost, &vault);
    let mut rng = StdRng::seed_from_u64(41);
    let p = profiles.create("RecordRollback", &mut rng).unwrap();

    // Case 1: `crypt.detach` fails after copying records.
    *crypt.fail_detach.borrow_mut() = true;
    assert!(
        profiles
            .encrypt_local_profile(&p.id, &runtime, &disks, &crypt, &NoopSnapshots)
            .is_err()
    );
    assert!(!store.load(&p.id).unwrap().unwrap().encrypted);
    assert_eq!(
        *runtime.plain.borrow(),
        sample_records(),
        "plaintext records must stay intact when detach fails"
    );
    assert!(
        !events
            .borrow()
            .iter()
            .any(|e| e.starts_with("remove_unencrypted_records:"))
    );

    // Case 2: `locked.update` (`store.save`) fails after detach; rollback removes container.
    *crypt.fail_detach.borrow_mut() = false;
    crypt.mounted.borrow_mut().clear();
    crypt.containers.borrow_mut().clear();
    events.borrow_mut().clear();
    *store.fail_save.borrow_mut() = true;
    assert!(
        profiles
            .encrypt_local_profile(&p.id, &runtime, &disks, &crypt, &NoopSnapshots)
            .is_err()
    );
    assert!(!crypt.is_mounted(&p.id));
    assert!(!crypt.has_container(&p.id), "container removed on rollback");
    assert!(!store.load(&p.id).unwrap().unwrap().encrypted);
    assert_eq!(
        *runtime.plain.borrow(),
        sample_records(),
        "plaintext records must stay intact when profile save fails"
    );
    assert!(
        !events
            .borrow()
            .iter()
            .any(|e| e.starts_with("remove_unencrypted_records:"))
    );
}

#[test]
fn encrypt_copies_records_pre_commit_and_removes_plaintext_post_commit_with_warning_on_failure() {
    let store = FakeStore::default();
    let vault = FakeVault::default();
    let disks = FakeDisks::default();
    let events = Rc::new(RefCell::new(Vec::new()));
    let crypt = RecordsCrypt {
        events: Rc::clone(&events),
        ..RecordsCrypt::default()
    };
    let runtime = RecordsRuntime {
        plain: RefCell::new(sample_records()),
        events: Rc::clone(&events),
        ..RecordsRuntime::default()
    };
    let profiles = ProfileService::new(&store, &FakeHost, &vault);
    let mut rng = StdRng::seed_from_u64(42);
    let p = profiles.create("RecordCommit", &mut rng).unwrap();

    let outcome = profiles
        .encrypt_local_profile(&p.id, &runtime, &disks, &crypt, &NoopSnapshots)
        .unwrap();
    assert!(outcome.profile.encrypted);
    assert!(outcome.warnings.is_empty(), "{:?}", outcome.warnings);
    assert_eq!(
        runtime
            .sealed
            .borrow()
            .get(&PathBuf::from(format!("/crypt/{}/mnt/run", p.id))),
        Some(&sample_records())
    );
    assert!(runtime.plain.borrow().is_empty(), "plaintext records removed");
    let log = events.borrow();
    let copy_at = log.iter().position(|e| e.starts_with("copy_records:")).unwrap();
    let detach_at = log.iter().position(|e| e.starts_with("detach:")).unwrap();
    let remove_at = log
        .iter()
        .position(|e| e.starts_with("remove_unencrypted_records:"))
        .unwrap();
    assert!(copy_at < detach_at && detach_at < remove_at, "{log:?}");
    drop(log);

    // Post-commit cleanup failure is surfaced as a non-fatal warning while commit succeeds.
    let p2 = profiles.create("RecordWarn", &mut rng).unwrap();
    *runtime.plain.borrow_mut() = sample_records();
    *runtime.fail_remove.borrow_mut() = Some("permission denied on net.log".into());
    let outcome = profiles
        .encrypt_local_profile(&p2.id, &runtime, &disks, &crypt, &NoopSnapshots)
        .unwrap();
    assert!(outcome.profile.encrypted);
    assert_eq!(
        runtime
            .sealed
            .borrow()
            .get(&PathBuf::from(format!("/crypt/{}/mnt/run", p2.id))),
        Some(&sample_records())
    );
    assert_eq!(outcome.warnings.len(), 1, "{:?}", outcome.warnings);
    assert!(outcome.warnings[0].contains("unencrypted records"));
    assert!(outcome.warnings[0].contains("permission denied on net.log"));
}
