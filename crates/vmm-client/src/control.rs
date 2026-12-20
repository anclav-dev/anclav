//! Client side of the VMM's control socket.

use std::io::{BufReader, ErrorKind};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

use anclav_app::NoAnswer;
use anclav_domain::{
    AccountAnswer, AccountAsk, AddonAnswer, AddonAsk, BrowserTabs, DataAnswer, DataAsk, DataRefusal,
    ExitAddress, FileAnswer, FileAsk, FileRefusal, GuestVersion, HarnessStageAnswer, HarnessStageAsk,
    ModelId, ModelsAsk, ProcessSignal, SignalRefusal, SyncReport, ToolAsk, ToolRun,
};
use anclav_guest_protocol::{WireError, recv, send};
use anclav_vmm_protocol::{
    ACCOUNTS_WAIT, CONTROL_SOCKET, ControlRequest, ControlResponse, EXIT_CHECK, FILES_WAIT,
    HARNESS_STAGE_STEP_WAIT, LOCATE_WAIT, MODELS_WAIT, SIGNAL_WAIT, TOR_CIRCUIT_WAIT, VmStatus,
};

type Result<T> = std::result::Result<T, anclav_app::AdapterError>;

/// How long a VMM may take to answer anything but a wait.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(5);
/// How long starting or stopping the guest browser may take (Direct VPS display wait is 5 s).
const BROWSER_ANSWER_TIMEOUT: Duration = Duration::from_secs(15);
/// The longest a VMM spends on the projects' last sync before powering off.
const LAST_SYNC: Duration = Duration::from_secs(60);
/// The longest a project's sync takes to answer the person (a cycle may run first).
const PROJECT_ASK: Duration = Duration::from_secs(30);
/// The longest an install in the guest may take (the VMM waits as long).
const INSTALL: Duration = Duration::from_secs(30 * 60);
/// The longest work on the browser's data may take (the VMM waits as long).
const BROWSER_DATA: Duration = Duration::from_secs(5 * 60);

/// `None` when no VMM listens there (no socket, or one a dead VMM left behind).
/// Any other failure is an error: "cannot tell" must not read as "stopped".
pub fn connect(run_dir: &Path) -> Result<Option<UnixStream>> {
    match UnixStream::connect(run_dir.join(CONTROL_SOCKET)) {
        Ok(s) => Ok(Some(s)),
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::ConnectionRefused) => Ok(None),
        Err(e) => Err(format!("control socket of {}: {e}", run_dir.display()).into()),
    }
}

fn read_timeout(req: &ControlRequest) -> Duration {
    let wait = match req {
        ControlRequest::WaitSettled { timeout_ms } => Duration::from_millis(*timeout_ms),
        // A stop first syncs the projects once more.
        ControlRequest::Stop => LAST_SYNC,
        ControlRequest::Accept { .. } | ControlRequest::Look { .. } => PROJECT_ASK,
        ControlRequest::Install { .. }
        | ControlRequest::HarnessStage {
            ask: HarnessStageAsk::Install { .. },
        }
        | ControlRequest::Uninstall { .. } => INSTALL,
        ControlRequest::HarnessStage { .. } => HARNESS_STAGE_STEP_WAIT,
        ControlRequest::CheckExit => EXIT_CHECK,
        ControlRequest::ExitAddress { .. } => LOCATE_WAIT,
        ControlRequest::NewTorCircuit => TOR_CIRCUIT_WAIT,
        ControlRequest::BrowserData { .. } | ControlRequest::BrowserAddon { .. } => BROWSER_DATA,
        ControlRequest::Models { .. } => MODELS_WAIT,
        ControlRequest::Files { .. } => FILES_WAIT,
        ControlRequest::Accounts { .. } => ACCOUNTS_WAIT,
        ControlRequest::Signal { .. } => SIGNAL_WAIT,
        ControlRequest::Browser { .. } => return BROWSER_ANSWER_TIMEOUT,
        ControlRequest::Status
        | ControlRequest::ExitPin { .. }
        | ControlRequest::Projects { .. }
        | ControlRequest::HostBuildMode { .. }
        | ControlRequest::ProjectReport { .. }
        | ControlRequest::RescanProject { .. }
        | ControlRequest::SessionSecrets { .. }
        | ControlRequest::Idle { .. }
        | ControlRequest::TouchActivity { .. }
        | ControlRequest::Snooze { .. }
        | ControlRequest::BrowserViewer { .. }
        | ControlRequest::BrowserTabs
        | ControlRequest::Endpoints { .. }
        | ControlRequest::Journal { .. }
        | ControlRequest::JournalEntry { .. }
        | ControlRequest::JournalClear
        | ControlRequest::PortOpen { .. }
        | ControlRequest::PortClose { .. }
        | ControlRequest::PinnedPorts { .. }
        | ControlRequest::ComputerTools { .. }
        | ControlRequest::ToolGrant { .. }
        | ControlRequest::ToolAsks
        | ControlRequest::AnswerToolAsk { .. }
        | ControlRequest::DrainToolRuns
        // A watch is its own connection (`processes`), never asked here.
        | ControlRequest::WatchProcesses { .. } => Duration::ZERO,
    };
    wait + ANSWER_TIMEOUT
}

/// The VMM's answer to `req`; `None` when no VMM is listening (the machine is
/// stopped or its process died).
fn ask(run_dir: &Path, req: &ControlRequest) -> Result<Option<ControlResponse>> {
    let Some(stream) = connect(run_dir)? else {
        return Ok(None);
    };
    stream.set_write_timeout(Some(ANSWER_TIMEOUT))?;
    stream.set_read_timeout(Some(read_timeout(req)))?;
    let mut writer = stream.try_clone()?;
    send(&mut writer, req)?;
    match recv::<ControlResponse>(&mut BufReader::new(stream)) {
        Ok(ControlResponse::Error { message }) => Err(message.into()),
        Ok(ControlResponse::Late) => Err(Box::new(NoAnswer("the guest did not answer in time".into()))),
        Ok(answer) => Ok(Some(answer)),
        // The VMM exits when the guest powers off, which can cut an answer short;
        // a VMM older than the request closes the connection without an answer.
        Err(WireError::Closed) => Ok(None),
        Err(WireError::Io(e)) if e.kind() == ErrorKind::ConnectionReset => Ok(None),
        Err(WireError::Io(e)) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
            Err(Box::new(NoAnswer(format!(
                "the VMM in {} did not answer",
                run_dir.display()
            ))))
        }
        Err(e) => Err(e.into()),
    }
}

/// The machine's status after `req`; `None` when no VMM is listening.
pub fn request(run_dir: &Path, req: &ControlRequest) -> Result<Option<VmStatus>> {
    match ask(run_dir, req)? {
        Some(ControlResponse::Status { status }) => Ok(Some(status)),
        Some(other) => Err(format!("the VMM answered {other:?} to a status request").into()),
        None => Ok(None),
    }
}

/// Applies a live control update (`Idle`, `SessionSecrets`, `Endpoints`):
/// accepts either [`ControlResponse::Status`] (VMM) or [`ControlResponse::Ok`]
/// (`DirectHost` daemon); `false` when no daemon is listening.
pub fn apply(run_dir: &Path, req: &ControlRequest) -> Result<bool> {
    match ask(run_dir, req)? {
        Some(ControlResponse::Status { .. } | ControlResponse::Ok) => Ok(true),
        Some(other) => Err(format!("the VMM answered {other:?} to a control update").into()),
        None => Ok(false),
    }
}

/// A project's whole report: `None` when no VMM answers (or one too old to
/// know the request), or before the project's first cycle.
pub fn report(run_dir: &Path, name: &str) -> Result<Option<SyncReport>> {
    let req = ControlRequest::ProjectReport {
        name: name.to_owned(),
    };
    match ask(run_dir, &req)? {
        Some(ControlResponse::Report { report }) => Ok(report),
        Some(other) => Err(format!("the VMM answered {other:?} to a report request").into()),
        None => Ok(None),
    }
}

/// Wakes a running project's sync loop to immediately rescan its host folder;
/// `false` when no VMM answers (stopped or older VMM).
pub fn rescan_project(run_dir: &Path, name: &str) -> Result<bool> {
    apply(
        run_dir,
        &ControlRequest::RescanProject {
            name: name.to_owned(),
        },
    )
}

/// Where the exit is (`again`: asked anew); `None` when no VMM answers or the
/// lookup has not ended.
pub fn exit_address(run_dir: &Path, again: bool) -> Result<Option<ExitAddress>> {
    match ask(run_dir, &ControlRequest::ExitAddress { again })? {
        Some(ControlResponse::ExitAddress { address }) => Ok(address),
        Some(other) => Err(format!("the VMM answered {other:?} to an exit address request").into()),
        None => Ok(None),
    }
}

/// The browser's open tabs; none when no VMM answers (or one too old to know
/// the request, which closes the connection without an answer).
pub fn browser_tabs(run_dir: &Path) -> Result<BrowserTabs> {
    match ask(run_dir, &ControlRequest::BrowserTabs)? {
        Some(ControlResponse::BrowserTabs { tabs }) => Ok(tabs),
        Some(other) => Err(format!("the VMM answered {other:?} to a tabs request").into()),
        None => Ok(BrowserTabs::default()),
    }
}

/// Rotates the running machine's embedded Tor circuit; `None` when no VMM answers.
pub fn new_tor_circuit(run_dir: &Path) -> Result<Option<()>> {
    match ask(run_dir, &ControlRequest::NewTorCircuit)? {
        Some(ControlResponse::Ok) => Ok(Some(())),
        Some(other) => Err(format!("the VMM answered {other:?} to a new Tor circuit request").into()),
        None => Ok(None),
    }
}

/// Installs or removes packages in the guest: the bytes they take; `None` when no
/// VMM answers.
pub fn guest_software(run_dir: &Path, req: &ControlRequest) -> Result<Option<u64>> {
    match ask(run_dir, req)? {
        Some(ControlResponse::Installed { bytes }) => Ok(Some(bytes)),
        Some(_) => Err("the VMM answered something else to an install".into()),
        None => Ok(None),
    }
}

/// Streams or installs a cached harness artifact in the guest; `None` when no VMM answers.
pub fn harness_stage(run_dir: &Path, ask_for: HarnessStageAsk) -> Result<Option<HarnessStageAnswer>> {
    match ask(run_dir, &ControlRequest::HarnessStage { ask: ask_for })? {
        Some(ControlResponse::HarnessStage { answer }) => Ok(Some(answer)),
        Some(_) => Err("the VMM answered something else to a cached harness install".into()),
        None => Ok(None),
    }
}

/// Work on the browser's data in the guest: `None` when no VMM answers.
pub fn browser_data(
    run_dir: &Path,
    ask_for: DataAsk,
) -> Result<Option<std::result::Result<DataAnswer, DataRefusal>>> {
    match ask(run_dir, &ControlRequest::BrowserData { ask: ask_for })? {
        Some(ControlResponse::BrowserData { result }) => Ok(Some(result)),
        Some(_) => Err("the VMM answered something else to work on the browser's data".into()),
        None => Ok(None),
    }
}

/// Install or remove a browser extension in the guest: `None` when no VMM answers.
pub fn browser_addon(
    run_dir: &Path,
    ask_for: AddonAsk,
) -> Result<Option<std::result::Result<AddonAnswer, DataRefusal>>> {
    match ask(run_dir, &ControlRequest::BrowserAddon { ask: ask_for })? {
        Some(ControlResponse::BrowserAddon { result }) => Ok(Some(result)),
        Some(_) => Err("the VMM answered something else to a browser extension request".into()),
        None => Ok(None),
    }
}

/// An endpoint's model list, fetched by the guest: `None` when no VMM answers.
pub fn models(run_dir: &Path, ask_for: ModelsAsk) -> Result<Option<Vec<ModelId>>> {
    match ask(run_dir, &ControlRequest::Models { ask: ask_for })? {
        Some(ControlResponse::Models { models }) => Ok(Some(models)),
        Some(_) => Err("the VMM answered something else to a model list".into()),
        None => Ok(None),
    }
}

/// Work on the guest's files (ADR 0017): `None` when no VMM answers.
pub fn files(
    run_dir: &Path,
    ask_for: FileAsk,
) -> Result<Option<std::result::Result<FileAnswer, FileRefusal>>> {
    match ask(run_dir, &ControlRequest::Files { ask: ask_for })? {
        Some(ControlResponse::Files { result }) => Ok(Some(result)),
        Some(_) => Err("the VMM answered something else to work on the files".into()),
        None => Ok(None),
    }
}

/// The harnesses' accounts (ADR 0010): `None` when no VMM answers.
pub fn accounts(run_dir: &Path, ask_for: AccountAsk) -> Result<Option<AccountAnswer>> {
    match ask(run_dir, &ControlRequest::Accounts { ask: ask_for })? {
        Some(ControlResponse::Accounts { answer }) => Ok(Some(answer)),
        Some(_) => Err("the VMM answered something else about the accounts".into()),
        None => Ok(None),
    }
}

/// Signals a process of the guest: `None` when no VMM answers.
pub fn signal(
    run_dir: &Path,
    pid: u32,
    started: u64,
    signal: ProcessSignal,
) -> Result<Option<std::result::Result<(), SignalRefusal>>> {
    match ask(run_dir, &ControlRequest::Signal { pid, started, signal })? {
        Some(ControlResponse::Signalled { result }) => Ok(Some(result)),
        Some(_) => Err("the VMM answered something else to a signal".into()),
        None => Ok(None),
    }
}

/// The guest's version of a project's file waiting for review: `None` when no VMM
/// answers.
pub fn guest_version(run_dir: &Path, project: &str, path: &str) -> Result<Option<GuestVersion>> {
    let req = ControlRequest::Look {
        project: project.to_owned(),
        path: path.to_owned(),
    };
    match ask(run_dir, &req)? {
        Some(ControlResponse::Version { version }) => Ok(Some(version)),
        Some(other) => Err(format!("the VMM answered {other:?} to a look").into()),
        None => Ok(None),
    }
}

/// The running VMM's answer to a journal request; `None` when no VMM answers.
pub fn journal(run_dir: &Path, req: &ControlRequest) -> Result<Option<ControlResponse>> {
    ask(run_dir, req)
}

/// Opens a host loopback forward to `guest_port`; `None` when no VMM answers.
pub fn port_open(run_dir: &Path, guest_port: u16) -> Result<Option<u16>> {
    match ask(run_dir, &ControlRequest::PortOpen { guest_port })? {
        Some(ControlResponse::PortOpened { host_port, .. }) => Ok(Some(host_port)),
        Some(other) => Err(format!("the VMM answered {other:?} to a port open request").into()),
        None => Ok(None),
    }
}

/// Sends a control request that expects [`ControlResponse::Ok`]; `None` when no VMM answers.
pub fn ok(run_dir: &Path, req: &ControlRequest) -> Result<Option<()>> {
    match ask(run_dir, req)? {
        Some(ControlResponse::Ok) => Ok(Some(())),
        Some(other) => Err(format!("the VMM answered {other:?} to a control request").into()),
        None => Ok(None),
    }
}

/// Open computer-tool permission asks waiting in VMM memory; empty when no VMM answers.
pub fn tool_asks(run_dir: &Path) -> Result<Vec<ToolAsk>> {
    match ask(run_dir, &ControlRequest::ToolAsks)? {
        Some(ControlResponse::ToolAsks { asks }) => Ok(asks),
        Some(other) => Err(format!("the VMM answered {other:?} to a tool asks request").into()),
        None => Ok(Vec::new()),
    }
}

/// Drains completed or denied computer-tool run records from VMM memory; empty when no VMM answers.
pub fn drain_tool_runs(run_dir: &Path) -> Result<Vec<ToolRun>> {
    match ask(run_dir, &ControlRequest::DrainToolRuns)? {
        Some(ControlResponse::ToolRuns { runs }) => Ok(runs),
        Some(other) => Err(format!("the VMM answered {other:?} to a tool runs request").into()),
        None => Ok(Vec::new()),
    }
}

#[cfg(test)]
mod tests {
    use anclav_guest_protocol::BrowserCommand;

    use super::*;

    #[test]
    fn browser_control_uses_dedicated_answer_timeout() {
        assert_eq!(
            read_timeout(&ControlRequest::Browser {
                command: BrowserCommand::Close,
            }),
            Duration::from_secs(15)
        );
        assert_eq!(read_timeout(&ControlRequest::Status), Duration::from_secs(5));
        assert_eq!(read_timeout(&ControlRequest::BrowserTabs), Duration::from_secs(5));
    }
}
