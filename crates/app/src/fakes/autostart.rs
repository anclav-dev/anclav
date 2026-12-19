//! In-memory auto-start store and per-profile runtime fake for server reboot tests.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::PathBuf;
use std::time::Duration;

use anclav_domain::{
    DataAnswer, DataAsk, DataRefusal, Endpoint, EnvVar, FileAnswer, FileAsk, FileRefusal, GuestVersion,
    Install, ModelId, ModelsAsk, PlainName, ProfileId, SecretVar, ServerId,
};

use crate::boot::{BootMode, BootPlan, IdlePolicy, ProjectPlan};
use crate::browser::BrowserRequest;
use crate::fakes::{FAKE_PROTOCOL, FakeStore, FakeVault};
use crate::ports::{
    MachinePhase, MachineReach, MachineRuntime, PortResult, ProfileStore, RuntimeStatus, SecretVault,
};
use crate::server_autostart::{RebootCheck, ServerAutoStartStore};

#[derive(Default)]
struct FakeServerEntry {
    last_boot_id: Option<String>,
    wanted: BTreeSet<ProfileId>,
}

#[derive(Default)]
pub struct FakeAutoStartStore {
    servers: RefCell<BTreeMap<ServerId, FakeServerEntry>>,
}

impl ServerAutoStartStore for FakeAutoStartStore {
    fn mark_running(&self, server: &ServerId, profile: &ProfileId) -> PortResult<()> {
        self.servers
            .borrow_mut()
            .entry(server.clone())
            .or_default()
            .wanted
            .insert(profile.clone());
        Ok(())
    }
    fn mark_stopped(&self, server: &ServerId, profile: &ProfileId) -> PortResult<()> {
        if let Some(entry) = self.servers.borrow_mut().get_mut(server) {
            entry.wanted.remove(profile);
        }
        Ok(())
    }
    fn forget_profile(&self, profile: &ProfileId) -> PortResult<()> {
        for entry in self.servers.borrow_mut().values_mut() {
            entry.wanted.remove(profile);
        }
        Ok(())
    }
    fn forget_server(&self, server: &ServerId) -> PortResult<()> {
        self.servers.borrow_mut().remove(server);
        Ok(())
    }
    fn record_boot_id(&self, server: &ServerId, boot_id: &str) -> PortResult<RebootCheck> {
        let mut map = self.servers.borrow_mut();
        let entry = map.entry(server.clone()).or_default();
        match &entry.last_boot_id {
            None => {
                entry.last_boot_id = Some(boot_id.to_owned());
                Ok(RebootCheck::FirstSeen)
            }
            Some(prev) if prev == boot_id => Ok(RebootCheck::SameBoot),
            Some(_) => {
                entry.last_boot_id = Some(boot_id.to_owned());
                Ok(RebootCheck::Rebooted {
                    wanted: entry.wanted.iter().cloned().collect(),
                })
            }
        }
    }
}

/// Per-profile runtime fake supporting independent running/stopped states,
/// injected start failures, and encrypted-container vault unlock verification.
pub struct MultiRuntime<'a> {
    store: &'a FakeStore,
    vault: &'a FakeVault,
    pub running: RefCell<HashSet<ProfileId>>,
    pub fail_on: RefCell<HashMap<ProfileId, String>>,
    pub unlocked: RefCell<Vec<ProfileId>>,
    pub started: RefCell<Vec<ProfileId>>,
    last: RefCell<HashMap<ProfileId, (MachinePhase, Option<u32>)>>,
}

impl<'a> MultiRuntime<'a> {
    pub fn new(store: &'a FakeStore, vault: &'a FakeVault) -> Self {
        Self {
            store,
            vault,
            running: RefCell::default(),
            fail_on: RefCell::default(),
            unlocked: RefCell::default(),
            started: RefCell::default(),
            last: RefCell::default(),
        }
    }
}

impl MachineRuntime for MultiRuntime<'_> {
    fn guest_protocol(&self) -> u32 {
        FAKE_PROTOCOL
    }
    fn booted_kernel(&self, _: &ProfileId) -> PortResult<Option<PathBuf>> {
        Ok(None)
    }
    fn status(&self, id: &ProfileId) -> PortResult<RuntimeStatus> {
        if self.running.borrow().contains(id) {
            return Ok(RuntimeStatus::Running {
                phase: MachinePhase::Ready,
                applied_revision: Some(1),
                error: None,
                exit: None,
                identity: None,
                network: None,
                projects: Vec::new(),
                browser: None,
                install: None,
                outdated: false,
                memory_given_back: 0,
                reach: MachineReach::Connected,
                ports: vec![],
                idle: None,
                tool_asks_seq: 0,
                tool_runs_seq: 0,
            });
        }
        let last = self.last.borrow().get(id).copied();
        Ok(RuntimeStatus::Stopped {
            last: last.map(|l| l.0),
            applied_revision: last.and_then(|l| l.1),
            error: None,
            idle: false,
        })
    }
    fn start(&self, id: &ProfileId, plan: &BootPlan) -> PortResult<()> {
        if let Some(reason) = self.fail_on.borrow().get(id) {
            return Err(reason.clone().into());
        }
        if let Some(profile) = self.store.load(id)?
            && profile.encrypted
        {
            let vid = profile.vault_id.as_ref().ok_or("missing vault id")?;
            let _key = self.vault.get(vid)?.disk_key.ok_or("missing disk key")?;
            self.unlocked.borrow_mut().push(id.clone());
        }
        match plan.mode {
            BootMode::Provision => {
                self.last
                    .borrow_mut()
                    .insert(id.clone(), (MachinePhase::Applied, Some(plan.guest.revision)));
            }
            BootMode::Run => {
                self.running.borrow_mut().insert(id.clone());
                self.started.borrow_mut().push(id.clone());
            }
        }
        Ok(())
    }
    fn wait_settled(&self, id: &ProfileId, _: Duration) -> PortResult<RuntimeStatus> {
        self.status(id)
    }
    fn wait_stopped(&self, id: &ProfileId, _: Duration) -> PortResult<RuntimeStatus> {
        self.status(id)
    }
    fn stop(&self, id: &ProfileId, _: Duration) -> PortResult<()> {
        self.running.borrow_mut().remove(id);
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
    fn browser_viewer(&self, _: &ProfileId, _: bool) -> PortResult<()> {
        Ok(())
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
}
