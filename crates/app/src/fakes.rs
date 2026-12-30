//! In-memory adapters for testing the use cases without files or VMs.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use anclav_domain::{Endpoint, EnvVar, ModelId, ProfileId, SecretVar, SnapshotId, SnapshotMeta};

use crate::boot::{BootMode, BootPlan};
use crate::ports::{MachinePhase, PortResult, SnapshotStore, SshKeys};

mod accounts;
mod autostart;
mod disks;
mod guest;
mod host;
mod images;
mod processes;
mod proxies;
mod runtime;
mod servers;
mod store;

pub use accounts::FakeAccounts;
pub use autostart::{FakeAutoStartStore, MultiRuntime};
pub use disks::FakeDisks;
pub use guest::{FakeFiles, FakeLocal};
pub use host::FakeHost;
pub use images::{FAKE_PROTOCOL, FakeImages, OldImages, fake_image};
pub use processes::FakeProcesses;
pub use proxies::FakeProxies;
pub use servers::{FAKE_FOLDER, FAKE_PART_SHA, FakeParts, FakeRemote, FakeSecrets, FakeServers};
pub use store::{FakeStore, FakeVault, Waiting};

/// A browser that runs without an agent's limits, start `run`.
pub fn running(run: u32) -> crate::browser::BrowserStatus {
    crate::browser::BrowserStatus::Running {
        opened: 0,
        run,
        limited: false,
        dialog: false,
        tabs: 0,
    }
}

/// The root filesystem UUID on the fake disk; the fake guest renames it when it
/// provisions, as the real one does.
pub type DiskUuid = Rc<RefCell<Option<String>>>;

#[derive(Debug, Default)]
pub struct NoopSnapshots;

impl SnapshotStore for NoopSnapshots {
    fn list(&self, _: &ProfileId) -> PortResult<Vec<SnapshotMeta>> {
        Ok(Vec::new())
    }
    fn get(&self, _: &ProfileId, _: &SnapshotId) -> PortResult<Option<SnapshotMeta>> {
        Ok(None)
    }
    fn has_disk(&self, _: &ProfileId, _: bool) -> PortResult<bool> {
        Ok(false)
    }
    fn create(&self, _: &ProfileId, _: &SnapshotId, _: &str, _: u64, _: bool) -> PortResult<SnapshotMeta> {
        Err("unused".into())
    }
    fn restore(&self, _: &ProfileId, _: &SnapshotId, _: bool, _: Option<&SnapshotMeta>) -> PortResult<()> {
        Ok(())
    }
    fn delete(&self, _: &ProfileId, _: &SnapshotId) -> PortResult<bool> {
        Ok(false)
    }
}

#[derive(Debug)]
pub struct FakeKeys;

impl SshKeys for FakeKeys {
    fn ensure(&self, _: &ProfileId) -> PortResult<String> {
        Ok("ssh-ed25519 AAAA test".into())
    }
    fn private_key(&self, id: &ProfileId) -> PathBuf {
        PathBuf::from(format!("/keys/{id}"))
    }
    fn delete(&self, _: &ProfileId) -> PortResult<()> {
        Ok(())
    }
    fn forget_host_keys(&self, _: &ProfileId) -> PortResult<()> {
        Ok(())
    }
}

/// Behaves like a guest that applies its device and boots instantly.
#[derive(Debug, Default)]
pub struct FakeRuntime {
    plans: RefCell<Vec<BootPlan>>,
    running: RefCell<Option<MachinePhase>>,
    error: RefCell<Option<anclav_domain::Failure>>,
    stops: RefCell<usize>,
    last: RefCell<Option<(MachinePhase, Option<u32>)>>,
    break_provisioning: RefCell<bool>,
    /// Set: the guest renames the filesystem but the host never hears back.
    cut_provisioning_short: RefCell<bool>,
    pub disk_uuid: DiskUuid,
    pub(crate) projects: RefCell<Vec<crate::boot::ProjectPlan>>,
    pub unsynced: RefCell<Vec<String>>,
    /// Set: the sync state is in a closed encrypted container.
    pub sync_sealed: RefCell<bool>,
    /// What was asked of the running machine (installs, removals).
    pub calls: RefCell<Vec<String>>,
    /// Every session's variables, as last set.
    pub environment: RefCell<Vec<EnvVar>>,
    /// The sessions' keys, as last given to the running machine.
    pub secrets: RefCell<Vec<SecretVar>>,
    /// The endpoints, as last given to the running machine; the models a list
    /// fetched through it holds.
    pub endpoints: RefCell<Vec<Endpoint>>,
    pub models: RefCell<Vec<ModelId>>,
    /// The launchers of the packages last installed (or relinked).
    pub launchers: RefCell<Vec<String>>,
    /// Set: installs fail with this (a download that did not match its digest).
    pub install_fails: RefCell<Option<String>>,
    browser: RefCell<Option<crate::browser::BrowserRequest>>,
    /// The browser's cookies in the machine, and how it stands (a running one
    /// refuses work on its data).
    pub cookies: RefCell<Vec<anclav_domain::Cookie>>,
    pub addons: RefCell<std::collections::BTreeMap<String, Vec<u8>>>,
    pub exit_addr: RefCell<Option<anclav_domain::ExitAddress>>,
    browser_status: RefCell<Option<crate::browser::BrowserStatus>>,
    /// The browser's open tabs, as the machine would tell them.
    pub tabs: RefCell<anclav_domain::BrowserTabs>,
    /// Set: `BrowserRequest::Close` leaves the browser running (timeout tests).
    pub ignore_browser_close: RefCell<bool>,
    /// Set: the machine runs on an older VMM.
    pub outdated: RefCell<bool>,
    /// Set: the running VMM closes a host build mode request unanswered (built before it).
    pub host_build_mode_unknown: RefCell<bool>,
    /// How often the machine gave memory back since it booted.
    pub given_back: RefCell<u32>,
    /// Why the running machine's exit is down, as it last said; and what a
    /// check of it finds.
    pub exit_down: RefCell<Option<String>>,
    /// Live ports reported by the fake runtime, and pinned ports last pushed to it.
    pub ports: RefCell<Vec<anclav_domain::PortStatus>>,
    pub pinned_ports: RefCell<Vec<u16>>,
    pub exit_checked: RefCell<Option<String>>,
    /// What other threads do while the guest applies its device.
    pub while_provisioning: Waiting,
    /// The machine's files.
    pub files: RefCell<FakeFiles>,
    /// The harnesses signed in to in the machine.
    pub accounts: RefCell<FakeAccounts>,
    /// The machine's processes.
    pub processes: RefCell<FakeProcesses>,
    /// Idle monitor status and idle control calls recorded by tests.
    pub idle_status: RefCell<Option<anclav_domain::IdleStatus>>,
    pub idle_policies: RefCell<Vec<crate::boot::IdlePolicy>>,
    pub idle_policies_by_id: RefCell<Vec<(ProfileId, crate::boot::IdlePolicy)>>,
    pub idle_touches: RefCell<Vec<anclav_domain::IdleReason>>,
    pub idle_snoozes: RefCell<Vec<std::time::Duration>>,
    pub browser_viewers: RefCell<Vec<(ProfileId, bool)>>,
    pub fail_idle_for: RefCell<Option<ProfileId>>,
    /// Set: another start wins the race: its machine is up and `start` refuses with this.
    pub start_fails: RefCell<Option<String>>,
    /// Set: a machine still on its way up reaches this phase once waited for.
    pub settles_to: RefCell<Option<MachinePhase>>,
    /// Set: any start is refused before it begins (a server whose part is
    /// another release's), with these words.
    pub cannot_start: RefCell<Option<String>>,
    /// Set: the machine cannot be asked (its server is gone), with these words.
    pub status_fails: RefCell<Option<String>>,
}

impl FakeRuntime {
    /// A machine that is up and accepts logins.
    pub fn set_ready(&self, _: &ProfileId) {
        *self.running.borrow_mut() = Some(MachinePhase::Ready);
    }

    /// A machine in `phase`, as one another start left on its way up.
    pub fn set_phase(&self, phase: MachinePhase) {
        *self.running.borrow_mut() = Some(phase);
    }

    pub fn set_browser(&self, status: Option<crate::browser::BrowserStatus>) {
        *self.browser_status.borrow_mut() = status;
    }

    pub fn last_browser(&self, _: &ProfileId) -> Option<crate::browser::BrowserRequest> {
        self.browser.borrow().clone()
    }

    fn running(&self, id: &ProfileId) -> PortResult<()> {
        match *self.running.borrow() {
            Some(_) => Ok(()),
            None => Err(format!("{id} is not running").into()),
        }
    }
    pub fn modes(&self) -> Vec<BootMode> {
        self.plans.borrow().iter().map(|p| p.mode).collect()
    }
    pub fn plans(&self) -> Vec<BootPlan> {
        self.plans.borrow().clone()
    }
    /// A runtime whose guest writes to these disks.
    pub fn on(disks: &FakeDisks) -> Self {
        Self {
            disk_uuid: disks.uuid.clone(),
            ..Self::default()
        }
    }
    pub fn stops(&self) -> usize {
        *self.stops.borrow()
    }
    /// The guest's agent reports a failure and keeps the machine up, as the real one.
    pub fn fail_provisioning(&self) {
        *self.break_provisioning.borrow_mut() = true;
    }
    pub fn cut_provisioning_short(&self, on: bool) {
        *self.cut_provisioning_short.borrow_mut() = on;
    }
}
