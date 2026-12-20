//! The control socket: status, waiting for readiness, orderly stop (the
//! person's, or the idle timer's), and the projects (their list, a project's
//! whole report).

use std::fs::File;
use std::io::{BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::Arc;
use std::time::Duration;

use anclav_domain::IdleReason;
use anclav_guest_protocol::{HostMessage, recv, send};
use anclav_vmm_protocol::{
    ACCOUNTS_WAIT, ControlRequest, ControlResponse, EXIT_CHECK, FILES_WAIT, HARNESS_STAGE_STEP_WAIT, Phase,
    SIGNAL_WAIT,
};

use crate::guest::{AgentLink, Unanswered};
use crate::idle::Idle;
use crate::network::NetAsks;
use crate::projects::Projects;
use crate::status::StatusBoard;

/// Longest wait a client may ask for in one request.
const MAX_WAIT: Duration = Duration::from_secs(120);
/// The projects' last sync before power-off takes at most this: long enough for a
/// large change to finish (whether it did is recorded for `anclav rm`).
const LAST_SYNC: Duration = Duration::from_secs(60);
/// Allowed bounds for `ControlRequest::Snooze` durations (1s ..= 24h).
const SNOOZE_MIN_MS: u64 = 1_000;
const SNOOZE_MAX_MS: u64 = 86_400_000;

/// What the control socket acts on.
#[derive(Debug, Clone)]
pub struct Machine {
    pub run_dir: std::path::PathBuf,
    pub board: Arc<StatusBoard>,
    pub link: Arc<AgentLink>,
    pub projects: Arc<Projects>,
    /// Its exit checked, where it is asked again.
    pub net: NetAsks,
    pub idle: Arc<Idle>,
    /// The local routes of the person's servers (ADR 0016), changed with the endpoints.
    pub routes: RouteTable,
    /// Its days (ADR 0020), written out as it stops.
    pub book: Arc<crate::activity::Book>,
    /// The agents' request journal (ADR 0025).
    pub journal: Arc<crate::journal::Journal>,
    /// The opt-in host build bridge's live projects and mode (ADR 0030).
    pub host_build: Option<crate::host_build::Live>,
    /// Remote KVM relay generation counter for live `ComputerTools` updates (ADR 0038).
    pub host_build_relay: Option<Arc<std::sync::atomic::AtomicU64>>,
    /// Host-side one-way loopback port bridge manager (ADR 0023).
    pub ports: Arc<crate::port_forward::PortManager>,
}

#[path = "control_idle.rs"]
mod control_idle;
#[path = "control_ops.rs"]
mod control_ops;

pub use self::control_idle::Unused;
use self::control_idle::handle_idle;
pub use self::control_ops::RouteTable;
use self::control_ops::{browser, exit_address, handle_ports, models, new_tor_circuit, set_exit_pin};

pub fn serve(listener: &UnixListener, machine: &Machine, shutdown: Option<&Arc<File>>) {
    for conn in listener.incoming().flatten() {
        let machine = machine.clone();
        let shutdown = shutdown.map(Arc::clone);
        let _ = std::thread::Builder::new()
            .name("control-conn".into())
            .spawn(move || handle(&conn, &machine, shutdown.as_deref()));
    }
}

/// The longest an install may take: hundreds of megabytes through a slow exit.
const INSTALL_WAIT: Duration = Duration::from_secs(30 * 60);
/// The longest work on the browser's data may take: a large cache removed.
const DATA_WAIT: Duration = Duration::from_secs(5 * 60);

/// Long-running host-coordinated guest operations; holds an RAII `WorkGuard` so
/// the idle timer never stops the machine mid-operation (ADR 0033).
fn to_guest(machine: &Machine, ask: ControlRequest) -> ControlResponse {
    let _work_guard = machine.idle.hold_work(IdleReason::Install);
    let (link, board) = (&*machine.link, &*machine.board);
    match ask {
        ControlRequest::HarnessStage { ask } => {
            if !link.supports_harness_stage() {
                return err("the guest image is too old for staged harness installs");
            }
            let clear_after = matches!(ask, anclav_domain::HarnessStageAsk::Cancel { .. });
            let wait = if matches!(ask, anclav_domain::HarnessStageAsk::Install { .. }) {
                INSTALL_WAIT
            } else {
                HARNESS_STAGE_STEP_WAIT
            };
            let res = link.ask_harness_stage(ask, wait);
            if clear_after || res.is_err() {
                board.set_install(None);
            }
            res.map_or_else(unanswered, |answer| ControlResponse::HarnessStage { answer })
        }
        ControlRequest::Install {
            packages,
            environment,
        } => link
            .ask(
                |request| HostMessage::Install {
                    request,
                    packages,
                    environment,
                },
                INSTALL_WAIT,
            )
            .map_or_else(unanswered, |bytes| ControlResponse::Installed { bytes }),
        ControlRequest::Uninstall {
            packages,
            environment,
        } => link
            .ask(
                |request| HostMessage::Remove {
                    request,
                    packages,
                    environment,
                },
                INSTALL_WAIT,
            )
            .map_or_else(unanswered, |bytes| ControlResponse::Installed { bytes }),
        ControlRequest::BrowserData { ask } => link
            .ask_data(ask, DATA_WAIT)
            .map_or_else(unanswered, |result| ControlResponse::BrowserData { result }),
        ControlRequest::BrowserAddon { ask } => {
            if !link.supports_browser_addon() {
                return err("the guest image is too old for browser extensions");
            }
            link.ask_addon(ask, DATA_WAIT)
                .map_or_else(unanswered, |result| ControlResponse::BrowserAddon { result })
        }
        ControlRequest::Files { ask } => link
            .ask_files(ask, FILES_WAIT)
            .map_or_else(unanswered, |result| ControlResponse::Files { result }),
        _ => unanswered(Unanswered::Said("not a guarded guest request".into())),
    }
}

fn err(message: impl Into<String>) -> ControlResponse {
    ControlResponse::Error {
        message: message.into(),
    }
}

fn status_resp(board: &StatusBoard) -> ControlResponse {
    ControlResponse::Status { status: board.get() }
}

fn unanswered(e: Unanswered) -> ControlResponse {
    match e {
        Unanswered::Late => ControlResponse::Late,
        Unanswered::Said(message) => err(message),
    }
}

/// The orderly stop: serialized via `idle.serialize_stop` so concurrent stops
/// wait for in-flight final sync instead of racing `projects.finish()` and
/// powering off mid-sync.
fn stop_machine(machine: &Machine, shutdown: Option<&File>, idle: bool) -> std::io::Result<()> {
    machine.idle.serialize_stop(
        idle,
        || {
            if let Some(ref live) = machine.host_build {
                live.stop();
            }
            machine.ports.close_all();
            machine.projects.finish(LAST_SYNC);
            crate::network::flush_log();
            crate::network::stop_exit();
            machine.book.finish();
            anclav_vmm_protocol::cleanup_entry_ssh(&machine.run_dir);
            anclav_vmm_protocol::cleanup_links(&machine.run_dir);
            anclav_vmm_protocol::cleanup_host_build(&machine.run_dir);
        },
        || stop(&machine.link, shutdown),
        |origin_idle| {
            machine.board.set(Phase::Stopping, |s| s.stopped_idle = origin_idle);
            // The guest powers off next, and the process with it.
            machine.board.flush();
        },
    )
}

/// Asks the agent first; libkrun's power key is the fallback for a guest without one.
fn stop(link: &AgentLink, shutdown: Option<&File>) -> std::io::Result<()> {
    if link.power_off() {
        return Ok(());
    }
    if let Some(mut fd) = shutdown {
        return fd.write_all(&1u64.to_ne_bytes());
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::NotConnected,
        "guest agent is not connected and host lacks shutdown eventfd",
    ))
}

fn handle(conn: &UnixStream, machine: &Machine, shutdown: Option<&File>) {
    let (board, link) = (&machine.board, &machine.link);
    let Ok(read_half) = conn.try_clone() else { return };
    let mut reader = BufReader::new(read_half);
    let mut writer = conn;
    while let Ok(req) = recv::<ControlRequest>(&mut reader) {
        let resp = match req {
            // The connection is the watch's from now on.
            ControlRequest::WatchProcesses { details } => {
                return crate::processes::stream(conn, reader, details, link);
            }
            ControlRequest::Signal { pid, started, signal } => {
                match link.ask_signal((pid, started, signal), SIGNAL_WAIT) {
                    Ok(result) => ControlResponse::Signalled { result },
                    Err(e) => unanswered(e),
                }
            }
            ControlRequest::Status => ControlResponse::Status { status: board.get() },
            ControlRequest::WaitSettled { timeout_ms } => ControlResponse::Status {
                status: board.wait_settled(Duration::from_millis(timeout_ms).min(MAX_WAIT)),
            },
            ControlRequest::Accept { project, path, hash } => {
                match machine.projects.accept(&project, &path, &hash) {
                    Ok(()) => ControlResponse::Status { status: board.get() },
                    Err(message) => ControlResponse::Error { message },
                }
            }
            ControlRequest::Look { project, path } => match machine.projects.look(&project, &path) {
                Ok(version) => ControlResponse::Version { version },
                Err(message) => ControlResponse::Error { message },
            },
            ControlRequest::Projects { projects } => {
                if let Some(ref live) = machine.host_build {
                    crate::host_build::replace_projects(&live.projects, &projects);
                }
                machine.projects.set(projects);
                ControlResponse::Status { status: board.get() }
            }
            ControlRequest::CheckExit => {
                // Not answered in time: the status says what is known.
                machine.net.exit.run(EXIT_CHECK);
                ControlResponse::Status { status: board.get() }
            }
            ControlRequest::ExitPin { pin } => set_exit_pin(machine, &pin),
            ControlRequest::ExitAddress { again } => exit_address(machine, again),
            ControlRequest::NewTorCircuit => new_tor_circuit(machine),
            ControlRequest::ProjectReport { name } => ControlResponse::Report {
                report: board.project_report(&name),
            },
            ControlRequest::RescanProject { name } => {
                machine.projects.wake_host(&name);
                ControlResponse::Ok
            }
            ControlRequest::Browser { command } => browser(machine, command),
            ControlRequest::BrowserTabs => ControlResponse::BrowserTabs { tabs: board.tabs() },
            ControlRequest::Endpoints { endpoints } => {
                machine.routes.set_endpoints(link, endpoints);
                ControlResponse::Status { status: board.get() }
            }
            ControlRequest::Models { ask } => models(machine, ask),
            req @ (ControlRequest::Journal { .. }
            | ControlRequest::JournalEntry { .. }
            | ControlRequest::JournalClear) => machine.journal.answer(&req),
            ControlRequest::Accounts { ask } => match link.ask_accounts(ask, ACCOUNTS_WAIT) {
                Ok(answer) => ControlResponse::Accounts { answer },
                Err(e) => unanswered(e),
            },
            ControlRequest::SessionSecrets { secrets } => {
                machine.journal.add_own(&secrets);
                link.set_secrets(secrets);
                ControlResponse::Status { status: board.get() }
            }
            ask @ (ControlRequest::Install { .. }
            | ControlRequest::HarnessStage { .. }
            | ControlRequest::Uninstall { .. }
            | ControlRequest::Files { .. }
            | ControlRequest::BrowserData { .. }
            | ControlRequest::BrowserAddon { .. }) => to_guest(machine, ask),
            req @ (ControlRequest::Idle { .. }
            | ControlRequest::TouchActivity { .. }
            | ControlRequest::BrowserViewer { .. }
            | ControlRequest::Snooze { .. }) => handle_idle(machine, &req),
            req @ (ControlRequest::PortOpen { .. }
            | ControlRequest::PortClose { .. }
            | ControlRequest::PinnedPorts { .. }) => handle_ports(machine, req),
            req @ (ControlRequest::HostBuildMode { .. }
            | ControlRequest::ComputerTools { .. }
            | ControlRequest::ToolGrant { .. }
            | ControlRequest::ToolAsks
            | ControlRequest::AnswerToolAsk { .. }
            | ControlRequest::DrainToolRuns) => crate::host_build_control::handle_control(machine, req),
            ControlRequest::Stop => match stop_machine(machine, shutdown, false) {
                Ok(()) => ControlResponse::Status { status: board.get() },
                Err(e) => err(format!("signal shutdown: {e}")),
            },
        };
        if send(&mut writer, &resp).is_err() {
            return;
        }
    }
}

#[cfg(test)]
#[path = "control_tests.rs"]
mod tests;
