//! `MachineRuntime` on libkrun: every machine runs in its own `anclav-vmm` process,
//! which outlives the caller (a warm machine survives a restart of the app).
//!
//! The VMM holds its run directory's lock for its whole life, so "locked" is the one
//! reliable sign that a machine's process is alive; files and sockets in the run
//! directory may be left over from a VMM that died.

mod accounts;
mod activity;
mod host;
mod journal;
mod log_file;
mod logs;
mod old_specs;
#[cfg(target_os = "macos")]
mod proc_usage;
#[cfg(not(target_os = "macos"))]
#[path = "proc_usage_linux.rs"]
mod proc_usage;
mod processes;
mod records;
mod sync_files;
mod tail;
mod tally;
mod vmm_kill;
mod vmm_process;
mod vmm_start;
mod watch;

use anclav_vmm_client::control;
use anclav_vmm_client::machine::Machine;
use anclav_vmm_client::status::{self, running, setting_up};

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread::sleep;
use std::time::{Duration, Instant};

use anclav_app::{
    BootPlan, BrowserRequest, EnabledToolPlan, IdlePolicy, MachineRuntime, ProjectPlan, RuntimeStatus,
};
use anclav_domain::{
    Answer, BrowserTabs, Endpoint, EnvVar, ExitAddress, ExitPin, FileAnswer, FileAsk, FileRefusal, Grant,
    GuestVersion, HarnessStageAnswer, HarnessStageAsk, IdleReason, Install, ModelId, ModelsAsk, PlainName,
    ProfileId, SecretVar, SyncReport, ToolAsk, ToolRun,
};
use anclav_vmm_protocol::{
    ControlRequest, LOCK_FILE, SPEC_FILE, SSH_SOCKET, STATUS_FILE, VIEW_SOCKET, VMM_LOG, VmSpec, VmStatus,
    lock, read_json,
};

pub use host::{HostLimits, HostMarkers, host_markers, host_user};
pub use logs::RunLogs;
pub use old_specs::remove_secret_specs;
pub use proc_usage::{ProcessUsage, of as process_usage};
pub use watch::MachineWatch;

type Result<T> = std::result::Result<T, anclav_app::AdapterError>;

/// How long the VMM may take to open its control socket.
pub(crate) const SPAWN_TIMEOUT: Duration = Duration::from_secs(5);
pub(crate) const POLL: Duration = Duration::from_millis(10);
pub(crate) const PRIVATE_DIR: u32 = 0o700;

pub(crate) type ExitHook = Arc<dyn Fn(&ProfileId) + Send + Sync>;

pub struct KrunRuntime {
    pub(crate) vmm: PathBuf,
    run_dir: Box<dyn Fn(&ProfileId) -> PathBuf + Send + Sync>,
    pub(crate) on_exit: Option<ExitHook>,
}

impl std::fmt::Debug for KrunRuntime {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("KrunRuntime")
            .field("vmm", &self.vmm)
            .finish_non_exhaustive()
    }
}

impl KrunRuntime {
    /// `vmm` is the signed `anclav-vmm` binary; `run_dir` names each machine's run
    /// directory (short enough for socket paths).
    pub fn new(vmm: PathBuf, run_dir: impl Fn(&ProfileId) -> PathBuf + Send + Sync + 'static) -> Self {
        Self {
            vmm,
            run_dir: Box::new(run_dir),
            on_exit: None,
        }
    }

    pub(crate) fn dir(&self, id: &ProfileId) -> PathBuf {
        (self.run_dir)(id)
    }

    fn machine<'a>(&self, id: &'a ProfileId) -> Machine<'a> {
        Machine {
            id,
            dir: self.dir(id),
        }
    }

    pub(crate) fn alive(&self, id: &ProfileId) -> Result<bool> {
        Ok(lock::is_held(&self.dir(id).join(LOCK_FILE))?)
    }

    /// What the last VMM left. One that died while booting has its log's last lines
    /// as the error, since it could not write one itself.
    fn stopped_status(&self, id: &ProfileId) -> RuntimeStatus {
        let dir = self.dir(id);
        anclav_vmm_protocol::entry_ssh::cleanup_orphan_entry_ssh(&dir);
        status::stopped(read_json::<VmStatus>(&dir.join(STATUS_FILE)).ok(), || {
            vmm_process::log_tail_of(&dir.join(VMM_LOG))
        })
    }
}

impl MachineRuntime for KrunRuntime {
    fn guest_protocol(&self) -> u32 {
        anclav_guest_protocol::PROTOCOL_VERSION
    }

    /// From the spec the running VMM took; one it cannot read keeps every image.
    fn booted_kernel(&self, id: &ProfileId) -> Result<Option<PathBuf>> {
        if !self.alive(id)? {
            return Ok(None);
        }
        Ok(Some(
            read_json::<VmSpec>(&self.dir(id).join(SPEC_FILE))?.kernel.path,
        ))
    }

    fn status(&self, id: &ProfileId) -> Result<RuntimeStatus> {
        match control::request(&self.dir(id), &ControlRequest::Status)? {
            Some(s) => Ok(running(s, &self.dir(id))),
            // Alive but not answering yet: still setting up.
            None if self.alive(id)? => Ok(setting_up(&self.dir(id))),
            None => Ok(self.stopped_status(id)),
        }
    }

    fn reported_status(&self, id: &ProfileId) -> Result<RuntimeStatus> {
        self.reported(id)
    }

    fn check_exit(&self, id: &ProfileId) -> Result<RuntimeStatus> {
        match control::request(&self.dir(id), &ControlRequest::CheckExit)? {
            Some(s) => Ok(running(s, &self.dir(id))),
            // A VMM older than the check closes without an answer.
            None => self.status(id),
        }
    }

    fn start(&self, id: &ProfileId, plan: &BootPlan) -> Result<()> {
        self.start_machine(id, plan)
    }

    fn wait_settled(&self, id: &ProfileId, timeout: Duration) -> Result<RuntimeStatus> {
        match self.machine(id).wait_settled(timeout)? {
            Some(s) => Ok(running(s, &self.dir(id))),
            None => Ok(self.stopped_status(id)),
        }
    }

    fn wait_stopped(&self, id: &ProfileId, timeout: Duration) -> Result<RuntimeStatus> {
        let t = Instant::now();
        while self.alive(id)? {
            if t.elapsed() > timeout {
                return self.status(id);
            }
            sleep(POLL);
        }
        Ok(self.stopped_status(id))
    }

    fn stop(&self, id: &ProfileId, timeout: Duration) -> Result<()> {
        self.stop_machine(id, timeout)
    }

    fn ssh_socket(&self, id: &ProfileId) -> PathBuf {
        self.dir(id).join(SSH_SOCKET)
    }

    fn browser(&self, id: &ProfileId, request: &BrowserRequest) -> Result<()> {
        self.machine(id).browser(request)
    }

    fn browser_data(
        &self,
        id: &ProfileId,
        ask: anclav_domain::DataAsk,
    ) -> Result<std::result::Result<anclav_domain::DataAnswer, anclav_domain::DataRefusal>> {
        self.machine(id).browser_data(ask)
    }

    fn browser_addon(
        &self,
        id: &ProfileId,
        ask: anclav_domain::AddonAsk,
    ) -> Result<std::result::Result<anclav_domain::AddonAnswer, anclav_domain::DataRefusal>> {
        self.machine(id).browser_addon(ask)
    }

    fn view_socket(&self, id: &ProfileId) -> PathBuf {
        self.dir(id).join(VIEW_SOCKET)
    }

    fn set_projects(&self, id: &ProfileId, projects: &[ProjectPlan]) -> Result<()> {
        self.machine(id).set_projects(projects)
    }

    fn rescan_project(&self, id: &ProfileId, name: &str) -> Result<()> {
        self.machine(id).rescan_project(name)
    }

    fn set_host_build_mode(&self, id: &ProfileId, mode: anclav_domain::HostBuildMode) -> Result<()> {
        self.machine(id).set_host_build_mode(mode)
    }

    fn set_computer_tools(
        &self,
        id: &ProfileId,
        tools: &[EnabledToolPlan],
        read_roots: &[PathBuf],
    ) -> Result<()> {
        self.machine(id).set_computer_tools(tools, read_roots)
    }

    fn set_tool_grant(&self, id: &ProfileId, tool_id: &str, grant: Grant) -> Result<()> {
        self.machine(id).set_tool_grant(tool_id, grant)
    }

    fn tool_asks(&self, id: &ProfileId) -> Result<Vec<ToolAsk>> {
        self.machine(id).tool_asks()
    }

    fn answer_tool_ask(&self, id: &ProfileId, ask_id: &str, answer: Answer) -> Result<()> {
        self.machine(id).answer_tool_ask(ask_id, answer)
    }

    fn drain_tool_runs(&self, id: &ProfileId) -> Result<Vec<ToolRun>> {
        self.machine(id).drain_tool_runs()
    }

    fn accept_file(&self, id: &ProfileId, project: &str, path: &str, hash: &str) -> Result<()> {
        self.machine(id).accept_file(project, path, hash)
    }

    fn guest_version(&self, id: &ProfileId, project: &str, path: &str) -> Result<GuestVersion> {
        self.machine(id).guest_version(project, path)
    }

    fn install(&self, id: &ProfileId, packages: &[Install], environment: &[EnvVar]) -> Result<u64> {
        self.machine(id).install(packages, environment)
    }

    fn harness_stage(&self, id: &ProfileId, ask: HarnessStageAsk) -> Result<HarnessStageAnswer> {
        self.machine(id).harness_stage(ask)
    }

    fn uninstall(&self, id: &ProfileId, packages: &[PlainName], environment: &[EnvVar]) -> Result<()> {
        self.machine(id).uninstall(packages, environment)
    }

    fn set_idle(&self, id: &ProfileId, idle: IdlePolicy) -> Result<bool> {
        self.machine(id).set_idle(idle)
    }

    fn touch_activity(&self, id: &ProfileId, reason: IdleReason) -> Result<()> {
        self.machine(id).touch_activity(reason)
    }

    fn snooze_idle(&self, id: &ProfileId, duration: Duration) -> Result<bool> {
        self.machine(id).snooze_idle(duration)
    }

    fn browser_viewer(&self, id: &ProfileId, active: bool) -> Result<()> {
        self.machine(id).browser_viewer(active)
    }

    fn set_exit_pin(&self, id: &ProfileId, pin: &ExitPin) -> Result<bool> {
        self.machine(id).set_exit_pin(pin)
    }

    fn port_open(&self, id: &ProfileId, guest_port: u16) -> Result<u16> {
        self.machine(id).port_open(guest_port)
    }

    fn port_close(&self, id: &ProfileId, guest_port: u16) -> Result<()> {
        self.machine(id).port_close(guest_port)
    }

    fn set_pinned_ports(&self, id: &ProfileId, ports: &[u16]) -> Result<bool> {
        self.machine(id).set_pinned_ports(ports)
    }

    fn set_session_secrets(&self, id: &ProfileId, secrets: &[SecretVar]) -> Result<bool> {
        self.machine(id).set_session_secrets(secrets)
    }

    fn set_endpoints(&self, id: &ProfileId, endpoints: &[Endpoint]) -> Result<bool> {
        self.machine(id).set_endpoints(endpoints)
    }

    fn list_models(&self, id: &ProfileId, ask: &ModelsAsk) -> Result<Vec<ModelId>> {
        self.machine(id).list_models(ask)
    }

    fn files(&self, id: &ProfileId, ask: FileAsk) -> Result<std::result::Result<FileAnswer, FileRefusal>> {
        self.machine(id).files(ask)
    }

    fn unsynced_projects(&self, id: &ProfileId) -> Result<Vec<String>> {
        Ok(sync_files::unsynced(&self.dir(id))?)
    }

    fn project_report(&self, id: &ProfileId, name: &str) -> Result<Option<SyncReport>> {
        self.machine(id).project_report(name)
    }

    fn exit_address(&self, id: &ProfileId, again: bool) -> Result<Option<ExitAddress>> {
        self.machine(id).exit_address(again)
    }
    fn browser_tabs(&self, id: &ProfileId) -> Result<BrowserTabs> {
        self.machine(id).browser_tabs()
    }
    fn new_tor_circuit(&self, id: &ProfileId) -> Result<()> {
        self.machine(id).new_tor_circuit()
    }

    fn copy_records(&self, id: &ProfileId, into: &Path) -> Result<()> {
        Ok(records::copy_to(&self.dir(id), into)?)
    }

    fn remove_unencrypted_records(&self, id: &ProfileId) -> Result<()> {
        Ok(records::remove_unencrypted(&self.dir(id))?)
    }

    fn remove(&self, id: &ProfileId) -> Result<()> {
        if self.alive(id)? {
            return Err(format!("{id} is running").into());
        }
        let dir = self.dir(id);
        Self::cleanup_run_sockets(&dir);
        match fs::remove_dir_all(dir) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        }
    }
}
