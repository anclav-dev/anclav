//! The control socket: status, waiting for readiness, orderly stop (the
//! person's, or the idle timer's), and the projects (their list, a project's
//! whole report).

use std::fs::File;
use std::io::{BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::Arc;
use std::time::Duration;

use anclav_domain::ModelsAsk;
use anclav_guest_protocol::{BrowserCommand, HostMessage, recv, send};
use anclav_vmm_protocol::{
    ACCOUNTS_WAIT, ControlRequest, ControlResponse, EXIT_CHECK, FILES_WAIT, HARNESS_STAGE_STEP_WAIT,
    LOCATE_WAIT, MODELS_WAIT, Phase, SIGNAL_WAIT, TOR_CIRCUIT_WAIT,
};

use crate::guest::{AgentLink, Unanswered};
use crate::idle::{Idle, OnIdle};
use crate::network::{NetAsks, local_routes};
use crate::projects::Projects;
use crate::status::StatusBoard;

/// Longest wait for a live exit-pin update on the running network loop.
const PIN_UPDATE_WAIT: Duration = Duration::from_secs(5);
/// Longest wait a client may ask for in one request.
const MAX_WAIT: Duration = Duration::from_secs(120);
/// The projects' last sync before power-off takes at most this: long enough for a
/// large change to finish (whether it did is recorded for `anclav rm`).
const LAST_SYNC: Duration = Duration::from_secs(60);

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
    pub routes: anclav_net::LocalRoutes,
    /// Its days (ADR 0020), written out as it stops.
    pub book: Arc<crate::activity::Book>,
    /// The agents' request journal (ADR 0025).
    pub journal: Arc<crate::journal::Journal>,
    /// Live project allowlist for the opt-in host build bridge (ADR 0030).
    pub host_build_projects: Option<crate::host_build::ProjectAllowlist>,
    /// Host-side one-way loopback port bridge manager (ADR 0023).
    pub ports: Arc<crate::port_forward::PortManager>,
}

/// The machine as the idle timer acts on it.
#[derive(Debug)]
pub struct Unused {
    pub machine: Machine,
    pub shutdown: Option<Arc<File>>,
}

impl OnIdle for Unused {
    fn give_back_memory(&self) {
        // Counted for the app's events list, which says it as one quiet line.
        if self.machine.link.reclaim() {
            self.machine.board.count_given_back();
        }
    }

    fn stop(&self) -> bool {
        match stop_machine(&self.machine, self.shutdown.as_deref(), true) {
            Ok(()) => true,
            Err(e) => {
                eprintln!("anclav-vmm: stop an unused machine: {e}");
                false
            }
        }
    }
}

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

/// What the guest agent does for the person: installs, cached staging, removals, the sessions' keys.
fn to_guest(machine: &Machine, ask: ControlRequest) -> ControlResponse {
    let (link, board) = (&*machine.link, &*machine.board);
    if let ControlRequest::HarnessStage { ask } = ask {
        let clear_after = matches!(ask, anclav_domain::HarnessStageAsk::Cancel { .. });
        let wait = match &ask {
            anclav_domain::HarnessStageAsk::Install { .. } => INSTALL_WAIT,
            anclav_domain::HarnessStageAsk::Begin { .. }
            | anclav_domain::HarnessStageAsk::Chunk { .. }
            | anclav_domain::HarnessStageAsk::Cancel { .. } => HARNESS_STAGE_STEP_WAIT,
        };
        let res = link.ask_harness_stage(ask, wait);
        if clear_after || res.is_err() {
            board.set_install(None);
        }
        return match res {
            Ok(answer) => ControlResponse::HarnessStage { answer },
            Err(e) => unanswered(e),
        };
    }
    let done = match ask {
        ControlRequest::Install {
            packages,
            environment,
        } => link.ask(
            |request| HostMessage::Install {
                request,
                packages,
                environment,
            },
            INSTALL_WAIT,
        ),
        ControlRequest::Uninstall {
            packages,
            environment,
        } => link.ask(
            |request| HostMessage::Remove {
                request,
                packages,
                environment,
            },
            INSTALL_WAIT,
        ),
        ControlRequest::SessionSecrets { secrets } => {
            // Kept for the agent's next connection while none is up (the guest
            // boots, the agent restarts): applied either way.
            // The journal takes the new values out of what it keeps too.
            machine.journal.add_own(&secrets);
            link.set_secrets(secrets);
            return ControlResponse::Status { status: board.get() };
        }
        _ => Err(Unanswered::Said("not a request for the guest".into())),
    };
    match done {
        Ok(bytes) => ControlResponse::Installed { bytes },
        Err(e) => unanswered(e),
    }
}

fn unanswered(e: Unanswered) -> ControlResponse {
    match e {
        Unanswered::Late => ControlResponse::Late,
        Unanswered::Said(message) => ControlResponse::Error { message },
    }
}

/// The orderly stop: the projects' last sync, the connection log and the
/// machine's days written out, then the guest powers off. `idle`: the idle timer stopped it, and its status
/// says so after it ended.
fn stop_machine(machine: &Machine, shutdown: Option<&File>, idle: bool) -> std::io::Result<()> {
    machine.ports.close_all();
    machine.projects.finish(LAST_SYNC);
    crate::network::flush_log();
    machine.book.finish();
    anclav_vmm_protocol::cleanup_entry_ssh(&machine.run_dir);
    anclav_vmm_protocol::cleanup_host_build(&machine.run_dir);
    stop(&machine.link, shutdown)?;
    machine.board.set(Phase::Stopping, |s| s.stopped_idle = idle);
    Ok(())
}

/// An endpoint's model list, fetched by the guest. A server of this computer or its
/// network that is not among the endpoints yet (the dialog adding it asks first)
/// gets its route for this fetch only.
fn models(machine: &Machine, ask: ModelsAsk) -> ControlResponse {
    let link = &machine.link;
    let opened = ask.endpoint.local_route().is_some() && !link.endpoints().contains(&ask.endpoint);
    if opened {
        let mut with = vec![ask.endpoint.clone()];
        with.extend(link.endpoints());
        machine.routes.set(local_routes(&with));
    }
    let answer = link.ask_models(ask, MODELS_WAIT);
    if opened {
        machine.routes.set(local_routes(&link.endpoints()));
    }
    match answer {
        Ok(models) => ControlResponse::Models { models },
        Err(e) => unanswered(e),
    }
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

/// Starts, shows a page in, or stops the browser; what it says from now on
/// answers this: an earlier failure is forgotten (the app tells a start that
/// fails by it).
fn browser(board: &StatusBoard, link: &AgentLink, command: BrowserCommand) -> ControlResponse {
    if matches!(command, BrowserCommand::Open { .. }) {
        board.forget_browser_failure();
    }
    if link.browser(command) {
        ControlResponse::Status { status: board.get() }
    } else {
        ControlResponse::Error {
            message: "the machine is not ready".into(),
        }
    }
}

fn set_exit_pin(machine: &Machine, pin: &anclav_domain::ExitPin) -> ControlResponse {
    match crate::network::net_exit_pin(pin) {
        Ok(net_pin) => {
            machine.net.pin.set(net_pin, PIN_UPDATE_WAIT);
            ControlResponse::Status {
                status: machine.board.get(),
            }
        }
        Err(e) => ControlResponse::Error {
            message: e.to_string(),
        },
    }
}

fn handle_ports(machine: &Machine, req: ControlRequest) -> ControlResponse {
    match req {
        ControlRequest::PortOpen { guest_port } => match machine.ports.open(guest_port) {
            Ok(host_port) => ControlResponse::PortOpened {
                guest_port,
                host_port,
            },
            Err(message) => ControlResponse::Error { message },
        },
        ControlRequest::PortClose { guest_port } => {
            machine.ports.close(guest_port);
            ControlResponse::Status {
                status: machine.board.get(),
            }
        }
        ControlRequest::PinnedPorts { ports } => {
            machine.ports.set_pinned(ports);
            ControlResponse::Status {
                status: machine.board.get(),
            }
        }
        _ => ControlResponse::Error {
            message: "not a port request".into(),
        },
    }
}

fn exit_address(machine: &Machine, again: bool) -> ControlResponse {
    // Asked again: a new lookup (or the one that runs). Otherwise the
    // one made at start, waited for while it runs.
    let wait = if again {
        // Not answered in time: what is known stands.
        machine.net.locate.run(LOCATE_WAIT);
        Duration::ZERO
    } else {
        LOCATE_WAIT
    };
    ControlResponse::ExitAddress {
        address: machine.board.located(wait),
    }
}

fn new_tor_circuit(machine: &Machine) -> ControlResponse {
    match machine.net.tor.new_circuit(TOR_CIRCUIT_WAIT) {
        Some(true) => ControlResponse::Ok,
        Some(false) => ControlResponse::Error {
            message: "this machine is not using a Tor exit".into(),
        },
        None => ControlResponse::Error {
            message: "the network did not answer".into(),
        },
    }
}

fn handle(conn: &UnixStream, machine: &Machine, shutdown: Option<&File>) {
    let (board, link) = (&machine.board, &machine.link);
    let Ok(read_half) = conn.try_clone() else { return };
    let mut reader = BufReader::new(read_half);
    let mut writer = conn;
    while let Ok(req) = recv::<ControlRequest>(&mut reader) {
        let resp = match req {
            // The connection is the watch's from now on.
            ControlRequest::WatchProcesses => return crate::processes::stream(conn, reader, link),
            ControlRequest::Signal { pid, started, signal } => {
                match link.ask_signal((pid, started, signal), SIGNAL_WAIT) {
                    Ok(result) => ControlResponse::Signalled { result },
                    Err(e) => unanswered(e),
                }
            }
            ControlRequest::Status => ControlResponse::Status { status: board.get() },
            ControlRequest::WaitSettled { timeout_ms } => {
                let timeout = Duration::from_millis(timeout_ms).min(MAX_WAIT);
                ControlResponse::Status {
                    status: board.wait_settled(timeout),
                }
            }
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
                if let Some(ref allowlist) = machine.host_build_projects {
                    crate::host_build::replace_projects(allowlist, &projects);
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
            ControlRequest::Browser { command } => browser(board, link, command),
            ControlRequest::BrowserData { ask } => match link.ask_data(ask, DATA_WAIT) {
                Ok(result) => ControlResponse::BrowserData { result },
                Err(e) => unanswered(e),
            },
            ControlRequest::BrowserAddon { ask } => match link.ask_addon(ask, DATA_WAIT) {
                Ok(result) => ControlResponse::BrowserAddon { result },
                Err(e) => unanswered(e),
            },
            ControlRequest::Endpoints { endpoints } => {
                machine.routes.set(local_routes(&endpoints));
                // Kept for the agent's next connection as the keys are.
                link.set_endpoints(endpoints);
                ControlResponse::Status { status: board.get() }
            }
            ControlRequest::Models { ask } => models(machine, ask),
            req @ (ControlRequest::Journal { .. }
            | ControlRequest::JournalEntry { .. }
            | ControlRequest::JournalClear) => machine.journal.answer(&req),
            ControlRequest::Files { ask } => match link.ask_files(ask, FILES_WAIT) {
                Ok(result) => ControlResponse::Files { result },
                Err(e) => unanswered(e),
            },
            ControlRequest::Accounts { ask } => match link.ask_accounts(ask, ACCOUNTS_WAIT) {
                Ok(answer) => ControlResponse::Accounts { answer },
                Err(e) => unanswered(e),
            },
            ask @ (ControlRequest::Install { .. }
            | ControlRequest::HarnessStage { .. }
            | ControlRequest::Uninstall { .. }
            | ControlRequest::SessionSecrets { .. }) => to_guest(machine, ask),
            ControlRequest::Idle { policy } => {
                machine.idle.set_policy(policy);
                ControlResponse::Status { status: board.get() }
            }
            req @ (ControlRequest::PortOpen { .. }
            | ControlRequest::PortClose { .. }
            | ControlRequest::PinnedPorts { .. }) => handle_ports(machine, req),
            ControlRequest::Stop => match stop_machine(machine, shutdown, false) {
                Ok(()) => ControlResponse::Status { status: board.get() },
                Err(e) => ControlResponse::Error {
                    message: format!("signal shutdown: {e}"),
                },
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
