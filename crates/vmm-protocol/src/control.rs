//! The control socket's messages: what the core asks a VMM and what it answers.

use std::path::PathBuf;

use anclav_domain::{
    AccountAnswer, AccountAsk, AddonAnswer, AddonAsk, Answer, BrowserTabs, DataAnswer, DataAsk, DataRefusal,
    Endpoint, EnvVar, ExitAddress, ExitPin, FileAnswer, FileAsk, FileRefusal, Grant, GuestVersion,
    HarnessStageAnswer, HarnessStageAsk, HostBuildMode, IdleReason, Install, JournalEntry, JournalRow,
    ModelId, ModelsAsk, PlainName, ProcessDetail, ProcessSample, ProcessSignal, SecretVar, SignalRefusal,
    SyncReport, ToolAsk, ToolRun,
};
use anclav_guest_protocol::BrowserCommand;
use serde::{Deserialize, Serialize};

use crate::{EnabledToolSpec, IdlePolicy, ProjectSpec, VmStatus};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ControlRequest {
    Status,
    /// Answers once the phase is no longer `Booting`, or when the timeout passes.
    WaitSettled {
        timeout_ms: u64,
    },
    /// Asks the guest to power off (after a last sync of the projects).
    Stop,
    /// Replaces the projects kept in sync.
    Projects {
        projects: Vec<ProjectSpec>,
    },
    /// The person set the host build bridge's mode (ADR 0030): one other than the
    /// machine started with stops the bridge at once (its runs killed) until the
    /// machine starts again; the one it started with resumes it.
    HostBuildMode {
        mode: HostBuildMode,
    },
    /// The guest's version of a project's file waiting for review.
    Look {
        project: String,
        path: String,
    },
    /// Applies the guest's version of a file waiting for review if its content
    /// still has `hash` (the version the person looked at).
    Accept {
        project: String,
        path: String,
        hash: String,
    },
    /// A project's last report with every path (the status carries it capped).
    ProjectReport {
        name: String,
    },
    /// Wakes a running project's sync loop to immediately rescan its host folder
    /// (used when external watchers like the Windows 9p watcher report changes).
    RescanProject {
        name: String,
    },
    /// Starts, shows a page in, or stops the profile's browser (ADR 0009); its
    /// state comes back in the status.
    Browser {
        command: BrowserCommand,
    },
    /// Installs packages in the guest, then sets every session's variables;
    /// answered with [`ControlResponse::Installed`] once the guest is done.
    Install {
        packages: Vec<Install>,
        environment: Vec<EnvVar>,
    },
    /// Streams and installs a verified harness artifact from the host cache;
    /// answered with [`ControlResponse::HarnessStage`].
    HarnessStage {
        ask: HarnessStageAsk,
    },
    /// Removes packages from the guest, then sets every session's variables.
    Uninstall {
        packages: Vec<PlainName>,
        environment: Vec<EnvVar>,
    },
    /// The keys of the guest's new sessions from now on.
    SessionSecrets {
        secrets: Vec<SecretVar>,
    },
    /// Checks the exit again (a proxy: one connection, no request) and answers
    /// with the status once it says what was found, at most [`EXIT_CHECK`] later.
    CheckExit,
    /// Updates the running machine's exit IP / country pin live and answers with
    /// the updated status.
    ExitPin {
        pin: ExitPin,
    },
    /// Where the exit is (its public address and country): the lookup made as
    /// the machine started, waited for while it runs, or (`again`) a new one;
    /// answered with [`ControlResponse::ExitAddress`] at most [`LOCATE_WAIT`] later.
    ExitAddress {
        again: bool,
    },
    /// Rotates the embedded Tor client's circuit isolation token so all new
    /// connections use a fresh Tor exit circuit and exit IP; answered with
    /// [`ControlResponse::Ok`].
    NewTorCircuit,
    /// The idle policy from now on (the person changed it in the settings).
    Idle {
        policy: IdlePolicy,
    },
    /// Marks the machine as active for the given signal; answered with [`ControlResponse::Ok`].
    TouchActivity {
        reason: IdleReason,
    },
    /// Postpones idle auto-stop by `duration_ms`; answered with [`ControlResponse::Status`].
    Snooze {
        duration_ms: u64,
    },
    /// The browser's open tabs as it last told them (empty while it is
    /// closed); answered with [`ControlResponse::BrowserTabs`].
    BrowserTabs,
    /// Tracks whether a host browser viewer is attached; answered with [`ControlResponse::Ok`].
    BrowserViewer {
        active: bool,
    },
    /// Works on the browser's data while it is closed (ADR 0013); answered with
    /// [`ControlResponse::BrowserData`] once the guest is done.
    BrowserData {
        ask: DataAsk,
    },
    /// Installs or removes a browser extension while it is closed; answered with
    /// [`ControlResponse::BrowserAddon`].
    BrowserAddon {
        ask: AddonAsk,
    },
    /// The endpoints the harnesses' files are written from, from now on (ADR 0016).
    Endpoints {
        endpoints: Vec<Endpoint>,
    },
    /// Fetches an endpoint's model list through the guest's network; answered
    /// with [`ControlResponse::Models`].
    Models {
        ask: ModelsAsk,
    },
    /// Works on the guest's files as its user (ADR 0017); answered with
    /// [`ControlResponse::Files`].
    Files {
        ask: FileAsk,
    },
    /// Who is signed in to the harnesses, or a sign-out, as the guest's user
    /// (ADR 0010); answered with [`ControlResponse::Accounts`].
    Accounts {
        ask: AccountAsk,
    },
    /// The guest's processes: this connection then carries
    /// [`ControlResponse::Processes`] each second until the client closes it
    /// (the guest reads nothing while no connection watches), with the
    /// costlier numbers of `details` (the views shown) as long as it is open.
    /// A client that needs other views opens another watch.
    WatchProcesses {
        #[serde(default)]
        details: Vec<ProcessDetail>,
    },
    /// Signals a process of the guest (`started`: which one, as its sample
    /// said); answered with [`ControlResponse::Signalled`].
    Signal {
        pid: u32,
        started: u64,
        signal: ProcessSignal,
    },
    /// The journal's rows after `after` (their ids grow), newest last; answered
    /// with [`ControlResponse::Journal`].
    Journal {
        after: u64,
    },
    /// One row with its bodies; answered with [`ControlResponse::JournalEntry`].
    JournalEntry {
        id: u64,
    },
    /// Empties the journal (and its file, when kept); answered with the status.
    JournalClear,
    /// Opens a host-side `127.0.0.1` forward to `guest_port`; answered with
    /// [`ControlResponse::PortOpened`] (ADR 0023).
    PortOpen {
        guest_port: u16,
    },
    /// Closes an active host-side forward for `guest_port`; answered with the status.
    PortClose {
        guest_port: u16,
    },
    /// Replaces the running VMM's pinned ports set live; answered with the status.
    PinnedPorts {
        ports: Vec<u16>,
    },
    /// Live update of enabled computer tools and read-only library/SDK roots on a
    /// running VMM (ADR 0038): pushes `HostMessage::ComputerTools` to the guest;
    /// answered with [`ControlResponse::Ok`].
    ComputerTools {
        enabled_tools: Vec<EnabledToolSpec>,
        read_roots: Vec<PathBuf>,
    },
    /// Live update of a computer tool's stored/session grant on a running VMM
    /// (ADR 0038); answered with [`ControlResponse::Ok`].
    ToolGrant {
        tool_id: String,
        grant: Grant,
    },
    /// Lists open computer-tool permission asks waiting in VMM memory (ADR 0038);
    /// answered with [`ControlResponse::ToolAsks`].
    ToolAsks,
    /// Delivers the person's answer to an open computer-tool permission ask
    /// (ADR 0038); answered with [`ControlResponse::Ok`].
    AnswerToolAsk {
        ask_id: String,
        answer: Answer,
    },
    /// Drains completed or denied computer-tool run records buffered in VMM memory
    /// so the host persists them into ADR 0026 machine events (ADR 0038);
    /// answered with [`ControlResponse::ToolRuns`].
    DrainToolRuns,
}

/// The longest [`ControlRequest::Signal`] takes.
pub const SIGNAL_WAIT: std::time::Duration = std::time::Duration::from_secs(10);

/// The longest [`ControlRequest::CheckExit`] takes: a proxy that does not
/// answer is given up on sooner.
pub const EXIT_CHECK: std::time::Duration = std::time::Duration::from_secs(20);

/// The longest [`ControlRequest::ExitAddress`] takes: the lookup gives up sooner.
pub const LOCATE_WAIT: std::time::Duration = std::time::Duration::from_secs(35);

/// The longest [`ControlRequest::NewTorCircuit`] takes.
pub const TOR_CIRCUIT_WAIT: std::time::Duration = std::time::Duration::from_secs(10);

/// The longest [`ControlRequest::Models`] takes: the guest's download gives up sooner.
pub const MODELS_WAIT: std::time::Duration = std::time::Duration::from_secs(90);

/// The longest [`ControlRequest::Files`] takes: the guest gives up sooner (a
/// large folder deleted).
pub const FILES_WAIT: std::time::Duration = std::time::Duration::from_secs(5 * 60 + 30);

/// The longest [`ControlRequest::Accounts`] takes: the guest gives up sooner.
pub const ACCOUNTS_WAIT: std::time::Duration = std::time::Duration::from_secs(25);

/// The longest a single `HarnessStage` Begin/Chunk/Cancel RPC may take (bounded
/// so a stuck chunk never waits 30 minutes).
pub const HARNESS_STAGE_STEP_WAIT: std::time::Duration = std::time::Duration::from_secs(60);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ControlResponse {
    Status {
        status: VmStatus,
    },
    /// To [`ControlRequest::Install`] and [`ControlRequest::Uninstall`]: the bytes
    /// the packages take in the guest.
    Installed {
        bytes: u64,
    },
    /// To [`ControlRequest::HarnessStage`].
    HarnessStage {
        answer: HarnessStageAnswer,
    },
    /// To [`ControlRequest::Look`].
    Version {
        version: GuestVersion,
    },
    /// To [`ControlRequest::ProjectReport`]; `None` before the project's first cycle.
    Report {
        report: Option<SyncReport>,
    },
    /// To [`ControlRequest::BrowserData`].
    BrowserData {
        result: Result<DataAnswer, DataRefusal>,
    },
    /// To [`ControlRequest::BrowserAddon`].
    BrowserAddon {
        result: Result<AddonAnswer, DataRefusal>,
    },
    /// To [`ControlRequest::BrowserTabs`].
    BrowserTabs {
        tabs: BrowserTabs,
    },
    /// To [`ControlRequest::ExitAddress`]; none while the lookup has not ended.
    ExitAddress {
        address: Option<ExitAddress>,
    },
    /// To [`ControlRequest::Models`]: the ids (the guest's reason comes as an error).
    Models {
        models: Vec<ModelId>,
    },
    /// To [`ControlRequest::Files`].
    Files {
        result: Result<FileAnswer, FileRefusal>,
    },
    /// To [`ControlRequest::Accounts`] (the guest's reason comes as an error).
    Accounts {
        answer: AccountAnswer,
    },
    /// On a [`ControlRequest::WatchProcesses`] connection: the guest's
    /// processes now.
    Processes {
        sample: ProcessSample,
    },
    /// To [`ControlRequest::Signal`].
    Signalled {
        result: Result<(), SignalRefusal>,
    },
    /// To [`ControlRequest::Journal`]: whether it reads (the guest trusts the
    /// authority) and the rows asked for.
    Journal {
        reading: bool,
        rows: Vec<JournalRow>,
    },
    /// To [`ControlRequest::JournalEntry`]; none when the row is gone.
    JournalEntry {
        entry: Option<Box<JournalEntry>>,
    },
    /// To [`ControlRequest::PortOpen`]: the host loopback port bound for `guest_port`.
    PortOpened {
        guest_port: u16,
        host_port: u16,
    },
    /// To [`ControlRequest::ToolAsks`]: open computer-tool permission asks in VMM memory.
    ToolAsks {
        asks: Vec<ToolAsk>,
    },
    /// To [`ControlRequest::DrainToolRuns`]: completed/denied tool runs drained from VMM memory.
    ToolRuns {
        runs: Vec<ToolRun>,
    },
    /// Generic success acknowledgement (e.g., to [`ControlRequest::NewTorCircuit`]).
    Ok,
    /// The guest did not answer within the request's limit (its agent's
    /// journal says why). A VMM from before says it as an [`Self::Error`].
    Late,
    Error {
        message: String,
    },
}
