//! The VM's status: kept in memory for the control socket and mirrored to status.json.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError, TryLockError};
use std::time::{Duration, Instant};

use anclav_domain::{
    ExitAddress, Fault, IdleStatus, InstallProgress, PinMismatch, PinMode, PortStatus, SyncReport,
};
use anclav_guest_protocol::BrowserState;
use anclav_net::ExitReport;
use anclav_vmm_protocol::{CONTROL_VERSION, Phase, ProjectStatus, VmStatus, write_json_atomic};

#[derive(Debug)]
pub struct StatusBoard {
    started: Instant,
    file: PathBuf,
    state: Mutex<VmStatus>,
    changed: Condvar,
    /// Each project's last report with every path.
    reports: Mutex<HashMap<String, SyncReport>>,
    /// Where the exit is, once a lookup ended: in memory only, never in the
    /// status file (the exit's public address stays off the disk).
    located: Mutex<Option<ExitAddress>>,
    found: Condvar,
}

impl StatusBoard {
    pub fn new(file: PathBuf) -> Self {
        let status = VmStatus {
            version: CONTROL_VERSION,
            phase: Phase::Booting,
            pid: std::process::id(),
            phase_at_ms: 0,
            applied_revision: None,
            error: None,
            fault: None,
            network: None,
            exit_why: None,
            exit_hop: None,
            pin_mismatch: None,
            projects: vec![],
            browser: None,
            stopped_idle: false,
            install: None,
            memory_given_back: 0,
            ports: vec![],
            idle: None,
        };
        let _ = write_json_atomic(&file, &status);
        Self {
            started: Instant::now(),
            file,
            state: Mutex::new(status),
            changed: Condvar::new(),
            reports: Mutex::new(HashMap::new()),
            located: Mutex::new(None),
            found: Condvar::new(),
        }
    }

    /// What the last lookup of where the exit is found.
    pub fn set_located(&self, address: ExitAddress) {
        *self.located.lock().unwrap_or_else(PoisonError::into_inner) = Some(address);
        self.found.notify_all();
    }

    /// What the last lookup found, waiting for the first one at most `timeout`.
    pub fn located(&self, timeout: Duration) -> Option<ExitAddress> {
        let guard = self.located.lock().unwrap_or_else(PoisonError::into_inner);
        let (guard, _) = self
            .found
            .wait_timeout_while(guard, timeout, |a| a.is_none())
            .unwrap_or_else(PoisonError::into_inner);
        guard.clone()
    }

    fn lock(&self) -> MutexGuard<'_, VmStatus> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn get(&self) -> VmStatus {
        self.lock().clone()
    }

    /// Writes `status.json` without in-memory-only exit IP details (`pin_mismatch`,
    /// ADR 0004). Full status including `pin_mismatch` is served over `ControlRequest::Status`.
    fn mirror(&self, s: &VmStatus) {
        if s.pin_mismatch.is_some() {
            let mut disk = s.clone();
            disk.pin_mismatch = None;
            let _ = write_json_atomic(&self.file, &disk);
        } else {
            let _ = write_json_atomic(&self.file, s);
        }
    }

    /// Moves to `phase`. A phase that means things go well forgets an earlier error;
    /// `Stopping` keeps it, so a failed machine still says why after it stopped.
    pub fn set(&self, phase: Phase, update: impl FnOnce(&mut VmStatus)) {
        let mut s = self.lock();
        Self::apply(&mut s, self.since_start(), phase, update);
        self.mirror(&s);
        self.changed.notify_all();
    }

    fn since_start(&self) -> u64 {
        u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    fn apply(s: &mut VmStatus, at_ms: u64, phase: Phase, update: impl FnOnce(&mut VmStatus)) {
        if matches!(phase, Phase::Booting | Phase::Applied | Phase::Ready) {
            s.error = None;
            s.fault = None;
        }
        s.phase = phase;
        s.phase_at_ms = at_ms;
        update(s);
    }

    /// The exit's own state, without changing the phase.
    pub fn set_network(&self, report: &ExitReport) {
        let mut s = self.lock();
        let why = report.down.as_ref().map(|w| w.code().to_owned());
        let hop = report.hop.map(|h| h.as_str().to_owned());
        let pin_mismatch = report.pin_mismatch.as_ref().map(|m| PinMismatch {
            mode: match m.mode {
                anclav_net::PinMode::Ip => PinMode::Ip,
                anclav_net::PinMode::Country => PinMode::Country,
            },
            expected: m.expected.clone(),
            observed: m.observed.clone(),
        });
        if s.network.as_deref() == Some(report.text.as_str())
            && s.exit_why == why
            && s.exit_hop == hop
            && s.pin_mismatch == pin_mismatch
        {
            return;
        }
        s.network = Some(report.text.clone());
        s.exit_why = why;
        s.exit_hop = hop;
        s.pin_mismatch = pin_mismatch;
        self.mirror(&s);
    }

    /// The browser's state, without changing the phase.
    /// How the install that runs stands (`None`: it ended).
    pub fn set_install(&self, progress: Option<InstallProgress>) {
        let mut s = self.lock();
        s.install = progress;
        self.mirror(&s);
    }

    /// The guest gave memory back after the machine went unused.
    pub fn count_given_back(&self) {
        let mut s = self.lock();
        s.memory_given_back = s.memory_given_back.saturating_add(1);
        self.mirror(&s);
    }

    pub fn set_browser(&self, state: BrowserState) {
        let mut s = self.lock();
        s.browser = Some(state);
        self.mirror(&s);
    }

    /// Updates detected and forwarded guest ports; writes `status.json` only on change.
    pub fn set_ports(&self, ports: Vec<PortStatus>) {
        let mut s = self.lock();
        if s.ports == ports {
            return;
        }
        s.ports = ports;
        self.mirror(&s);
    }

    /// Updates the live idle monitor snapshot; mirrors to `status.json` only when
    /// `state` or `last_reason` changes, `cpu_percent` flips or shifts by `>= 5%`,
    /// or `stop_at_s` shifts by `>= 15s`.
    pub fn set_idle(&self, idle: Option<IdleStatus>) {
        let mut s = self.lock();
        if !idle_needs_mirror(s.idle, idle) {
            return;
        }
        s.idle = idle;
        self.mirror(&s);
    }

    /// A failure the browser reported before is not this ask's: until the agent
    /// says how it stands now, nothing is known.
    pub fn forget_browser_failure(&self) {
        let mut s = self.lock();
        if matches!(s.browser, Some(BrowserState::Failed { .. })) {
            s.browser = None;
            self.mirror(&s);
        }
    }

    /// A project's sync state (added, or replaced); `None` forgets the project.
    /// The status carries its report capped ([`SyncReport::capped`]); the whole
    /// one is kept for [`StatusBoard::project_report`]. The status file changes
    /// only when the state did: the app hears of every change to it, and a sync
    /// reports after each cycle whether or not anything moved.
    pub fn set_project(&self, name: &str, state: Option<ProjectStatus>) {
        let mut reports = self.reports.lock().unwrap_or_else(PoisonError::into_inner);
        let mut s = self.lock();
        reports.remove(name);
        let shown = state.map(|mut p| {
            if let Some(full) = p.report.take() {
                p.report = Some(full.capped());
                reports.insert(name.to_owned(), full);
            }
            p
        });
        let mut projects: Vec<ProjectStatus> =
            s.projects.iter().filter(|p| p.name != name).cloned().collect();
        projects.extend(shown);
        projects.sort_by(|a, b| a.name.cmp(&b.name));
        if projects == s.projects {
            return;
        }
        s.projects = projects;
        self.mirror(&s);
    }

    /// A project's last report with every path, `None` before its first cycle.
    pub fn project_report(&self, name: &str) -> Option<SyncReport> {
        let reports = self.reports.lock().unwrap_or_else(PoisonError::into_inner);
        reports.get(name).cloned()
    }

    /// The machine failed for `fault`; `detail`: the log's English.
    pub fn fail(&self, fault: Fault, detail: &str) {
        self.set(Phase::Failed, |s| failed(s, fault, detail));
    }

    /// For the panic hook: never waits, since the panicking thread may hold the lock.
    fn try_fail(&self, detail: &str) {
        let mut s = match self.state.try_lock() {
            Ok(s) => s,
            Err(TryLockError::Poisoned(p)) => p.into_inner(),
            Err(TryLockError::WouldBlock) => return,
        };
        Self::apply(&mut s, self.since_start(), Phase::Failed, |s| {
            failed(s, Fault::Crashed, detail);
        });
        self.mirror(&s);
        self.changed.notify_all();
    }

    /// Waits until the phase leaves `Booting` or the timeout passes.
    pub fn wait_settled(&self, timeout: Duration) -> VmStatus {
        let guard = self.lock();
        let (guard, _) = self
            .changed
            .wait_timeout_while(guard, timeout, |s| s.phase == Phase::Booting)
            .unwrap_or_else(PoisonError::into_inner);
        guard.clone()
    }
}

const IDLE_STOP_AT_SHIFT_S: u64 = 15;
const IDLE_CPU_SHIFT_PCT: u8 = 5;

fn idle_needs_mirror(prev: Option<IdleStatus>, next: Option<IdleStatus>) -> bool {
    match (prev, next) {
        (None, None) => false,
        (None, Some(_)) | (Some(_), None) => true,
        (Some(a), Some(b)) => {
            a.state != b.state
                || a.last_reason != b.last_reason
                || cpu_percent_shifted(a.cpu_percent, b.cpu_percent)
                || stop_at_shifted(a.stop_at_s, b.stop_at_s)
        }
    }
}

const fn cpu_percent_shifted(a: Option<u8>, b: Option<u8>) -> bool {
    match (a, b) {
        (None, None) => false,
        (Some(_), None) | (None, Some(_)) => true,
        (Some(x), Some(y)) => x.abs_diff(y) >= IDLE_CPU_SHIFT_PCT,
    }
}

const fn stop_at_shifted(a: Option<u64>, b: Option<u64>) -> bool {
    match (a, b) {
        (None, None) => false,
        (Some(_), None) | (None, Some(_)) => true,
        (Some(x), Some(y)) => x.abs_diff(y) >= IDLE_STOP_AT_SHIFT_S,
    }
}

fn failed(s: &mut VmStatus, fault: Fault, detail: &str) {
    s.error = Some(detail.to_owned());
    s.fault = Some(fault);
}

static PANIC_BOARD: OnceLock<Arc<StatusBoard>> = OnceLock::new();

/// Threads whose panics do not fail the machine: the network's (tokio catches a
/// panic in one connection's task, and the loop itself reports through
/// `network::start`), its log writer, and the projects' sync (each reports its own
/// end in the project's state: a sync bug must not stop the machine).
const SURVIVABLE: [&str; 2] = ["net", "net-log"];
const SURVIVABLE_PREFIXES: [&str; 3] = ["sync", "port-fwd", "ssh-bridge"];

/// A panic marks the machine failed with the thread and the message, so the host
/// does not wait for a VM that will never become ready — except on the network's
/// threads, where one guest connection's panic must not end the machine.
pub fn report_panics(board: &Arc<StatusBoard>) {
    if PANIC_BOARD.set(Arc::clone(board)).is_err() {
        return;
    }
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let name = std::thread::current().name().unwrap_or("unnamed").to_owned();
        if !SURVIVABLE.contains(&name.as_str())
            && !SURVIVABLE_PREFIXES.iter().any(|p| name.starts_with(p))
            && let Some(b) = PANIC_BOARD.get()
        {
            b.try_fail(&format!("anclav-vmm panicked in thread {name}: {info}"));
        }
        previous(info);
    }));
}

#[cfg(test)]
#[path = "status_tests.rs"]
mod tests;
