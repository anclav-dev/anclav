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
mod watch;

use anclav_vmm_client::machine::Machine;
use anclav_vmm_client::status::{self, running, setting_up};
use anclav_vmm_client::{control, spec};

use std::fs::{self, File};
use std::io::Write;
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::thread::sleep;
use std::time::{Duration, Instant};

use anclav_app::{
    BootMode, BootPlan, BrowserRequest, IdlePolicy, MachineRuntime, ProjectPlan, RuntimeStatus,
};
use anclav_domain::{
    BrowserTabs, Endpoint, EnvVar, ExitAddress, ExitPin, FileAnswer, FileAsk, FileRefusal, GuestVersion,
    HarnessStageAnswer, HarnessStageAsk, IdleReason, Install, ModelId, ModelsAsk, PlainName, ProfileId,
    SecretVar, SyncReport,
};
use anclav_vmm_protocol::{
    ControlRequest, LOCK_FILE, SPEC_FILE, SSH_SOCKET, STATUS_FILE, VIEW_SOCKET, VMM_LOG, VmSecrets, VmSpec,
    VmStatus, lock, read_json, write_json_atomic,
};

pub use host::{HostLimits, HostMarkers, host_markers, host_user};
pub use logs::RunLogs;
pub use old_specs::remove_secret_specs;
pub use proc_usage::{ProcessUsage, of as process_usage};
pub use watch::MachineWatch;

type Result<T> = std::result::Result<T, anclav_app::AdapterError>;

/// How long the VMM may take to open its control socket.
const SPAWN_TIMEOUT: Duration = Duration::from_secs(5);
const POLL: Duration = Duration::from_millis(10);
const PRIVATE_DIR: u32 = 0o700;

pub(crate) type ExitHook = Arc<dyn Fn(&ProfileId) + Send + Sync>;

pub struct KrunRuntime {
    vmm: PathBuf,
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

/// Different for every call in this process.
fn unique() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// Whether the VMM `pid` has started and opened its control socket.
fn is_up(dir: &Path, pid: u32) -> Result<bool> {
    let ours = read_json::<VmStatus>(&dir.join(STATUS_FILE)).is_ok_and(|s| s.pid == pid);
    Ok(ours && control::connect(dir)?.is_some())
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
        let dir = self.dir(id);
        fs::DirBuilder::new()
            .recursive(true)
            .mode(PRIVATE_DIR)
            .create(&dir)?;
        // Files a dead VMM left stay: the new one replaces them once it holds the lock.
        if self.alive(id)? {
            return Err(format!("{id} is already running").into());
        }
        records::prepare(&dir, plan.records.as_deref())?;
        Self::cleanup_mux_socket(&dir);
        Self::reap_orphan_ssh_tunnel(&dir);
        // This start's own spec and log: another start racing this one cannot
        // overwrite the running machine's (the VMM with the lock adopts them).
        let own = format!("{}-{}", std::process::id(), unique());
        let spec_name = format!("spec-{own}.json");
        let log_path = dir.join(format!("vmm-{own}.log"));
        write_json_atomic(&dir.join(&spec_name), &spec::vm_spec(plan, host_markers()))?;
        let log = File::create(&log_path)?;
        let mut cmd = Command::new(&self.vmm);
        // Nothing of the caller's environment reaches the VMM (or libkrun).
        Self::configure_vmm_env(&mut cmd);
        let mut child = cmd
            .arg(&dir)
            .arg(&spec_name)
            .stdin(Stdio::piped())
            .stdout(log.try_clone()?)
            .stderr(log)
            .process_group(0)
            .spawn()?;
        // The secrets go through a pipe, so no file ever holds them.
        if let Some(mut stdin) = child.stdin.take() {
            let secrets = VmSecrets {
                exit: plan.network.exit.split().1,
                entry: plan.network.entry.secrets(),
                sessions: plan.guest.secrets.clone(),
            };
            // A VMM that already gave up (another start won) closed its end; the
            // outcome is read below either way.
            let _ = stdin.write_all(&serde_json::to_vec(&secrets)?);
        }
        let t = Instant::now();
        let failed = |why: String| -> anclav_app::AdapterError {
            let tail = vmm_process::log_tail_of(&log_path);
            let _ = fs::remove_file(&log_path);
            let _ = fs::remove_file(dir.join(&spec_name));
            format!("{why}: {tail}").into()
        };
        while !is_up(&dir, child.id())? {
            if let Some(code) = child.try_wait()? {
                return Err(failed(format!("anclav-vmm exited ({code})")));
            }
            if t.elapsed() > vmm_process::spawn_timeout(plan, SPAWN_TIMEOUT) {
                let _ = child.kill();
                let _ = child.wait();
                Self::reap_orphan_ssh_tunnel(&dir);
                return Err(failed("anclav-vmm did not open its control socket".into()));
            }
            sleep(POLL);
        }
        // Ours is up: its log becomes the machine's.
        fs::rename(&log_path, dir.join(VMM_LOG))?;
        let on_exit = (plan.mode == BootMode::Run)
            .then(|| self.on_exit.clone())
            .flatten();
        Self::spawn_reaper(child, dir, id.clone(), on_exit);
        Ok(())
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

    fn set_host_build_mode(&self, id: &ProfileId, mode: anclav_domain::HostBuildMode) -> Result<()> {
        self.machine(id).set_host_build_mode(mode)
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

    fn seal_records(&self, id: &ProfileId, into: &Path) -> Result<()> {
        Ok(records::seal(&self.dir(id), into)?)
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
