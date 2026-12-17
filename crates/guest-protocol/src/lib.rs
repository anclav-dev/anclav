//! Messages between the host and the agent inside the guest.
//!
//! The agent opens one vsock stream to the host (CID 2, [`HOST_PORT`]) per boot and
//! speaks newline-delimited JSON: it says [`GuestMessage::Hello`], the host answers
//! with [`HostMessage::Configure`], and the agent reports what it did. Field types come
//! from the domain, so a malformed value is rejected while decoding, before the agent
//! writes anything to disk.

use std::io::{BufRead, Write};

use anclav_domain::{
    AccountAnswer, AccountAsk, AddonAnswer, AddonAsk, BootAccounts, BrowserFault, BrowserPage, BrowserUrl,
    DataAnswer, DataAsk, DataRefusal, Endpoint, EnvVar, FileAnswer, FileAsk, FileRefusal, FontSystem,
    GuestAddressing, HarnessStageAnswer, HarnessStageAsk, Hostname, Install, InstallProgress, Locale,
    MachineId, ModelId, ModelsAsk, PlainName, ProcessDetail, ProcessSample, ProcessSignal, SecretVar,
    SignalRefusal, TabsUpdate, Timezone, UserName, Uuid,
};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub mod host_build;
pub mod ports;

pub use host_build::{
    HOST_BUILD_PORT, HostBuildArrival, HostBuildFrameError, HostBuildRun, HostBuildWireRequest,
    HostBuildWireResponse, MAX_PROGRAM_NAME_BYTES, MAX_REQUEST_BYTES as MAX_HOST_BUILD_REQUEST_BYTES,
    MAX_RESPONSE_BYTES as MAX_HOST_BUILD_RESPONSE_BYTES, OLDER_IMAGE_REASON, OlderBuildRequest,
    is_program_name,
};
pub use ports::{
    GuestPort, PORT_ACK_OK, PORT_ACK_REFUSED, PORT_FORWARD_PORT, read_connect_ack, read_target_port,
    write_connect_ack, write_target_port,
};

/// vsock port on the host side that the agent connects to.
pub const HOST_PORT: u32 = 7000;
/// Bumped on any incompatible change to the messages below.
pub const PROTOCOL_VERSION: u32 = 12;
/// Longest line either side accepts: a browser's cookies (at most
/// [`anclav_domain::COOKIE_BYTES_MAX`] of them, escaped as JSON); every other
/// message is a few kilobytes.
pub const MAX_LINE: usize = 4 * anclav_domain::COOKIE_BYTES_MAX;

/// What the host wants from this boot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BootMode {
    /// Apply the device, then power off. The next boot runs with it.
    Provision,
    /// The device is already applied; report readiness.
    Run,
}

/// The parts of the profile's device that live inside the guest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuestDevice {
    pub revision: u32,
    pub hostname: Hostname,
    pub user: UserName,
    pub authorized_keys: Vec<String>,
    pub machine_id: MachineId,
    pub fs_uuid: Uuid,
    pub part_uuid: Uuid,
    pub timezone: Timezone,
    pub locale: Locale,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[allow(
    clippy::large_enum_variant,
    reason = "one message per boot; never stored in bulk"
)]
pub enum HostMessage {
    Configure {
        mode: BootMode,
        device: GuestDevice,
        /// The guest's eth0, gateway and resolver, applied with the device.
        network: GuestAddressing,
        /// Set in every login and ssh session; written on every boot.
        #[serde(default)]
        environment: Vec<EnvVar>,
        /// The providers' keys for the user's sessions: kept in memory only
        /// (ADR 0011). Never sent with `Provision`.
        #[serde(default)]
        secrets: Vec<SecretVar>,
        /// The person's own model endpoints, written into the harnesses'
        /// system-wide files (ADR 0016). Never sent with `Provision`.
        #[serde(default)]
        endpoints: Vec<Endpoint>,
        /// The certificate of the machine's authority for this boot (ADR 0025),
        /// PEM: trusted system-wide until power-off. Never its key; never sent
        /// with `Provision`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        authority: Option<String>,
        /// Whether the host build bridge is on for this run boot (never on
        /// `Provision`): a command the machine lacks is asked of the computer.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        host_build: bool,
        /// Whether Codex CLI telemetry and startup update checks should be disabled
        /// in `/etc/codex/config.toml` whenever Codex is installed (never on `Provision`).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        codex_no_telemetry: bool,
        /// The harnesses' accounts as the profile keeps them (ADR 0037),
        /// numbers only: made so in the machine before its sessions start.
        /// Never sent with `Provision`.
        #[serde(default, skip_serializing_if = "BootAccounts::is_empty")]
        accounts: BootAccounts,
        /// The host takes [`GuestMessage::Tabs`] (never on `Provision`): an
        /// older one never says so and is never sent them.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        browser_tabs: bool,
    },
    /// The keys of new sessions from now on, in place of the ones before.
    Secrets { secrets: Vec<SecretVar> },
    /// The endpoints from now on: the harnesses' files are written anew.
    Endpoints { endpoints: Vec<Endpoint> },
    /// Fetch an endpoint's model list through the machine's network; answered
    /// with [`GuestMessage::Models`].
    Models { request: u64, ask: ModelsAsk },
    /// Install these packages (each download checked against its digest), then
    /// write every session's variables anew; answered with [`GuestMessage::Done`].
    Install {
        request: u64,
        packages: Vec<Install>,
        environment: Vec<EnvVar>,
    },
    /// Stream a verified harness artifact from the host's local cache and
    /// install it without touching the network; answered with
    /// [`GuestMessage::HarnessStage`].
    HarnessStage { request: u64, ask: HarnessStageAsk },
    /// Remove these packages, then write every session's variables anew; answered
    /// with [`GuestMessage::Done`].
    Remove {
        request: u64,
        packages: Vec<PlainName>,
        environment: Vec<EnvVar>,
    },
    /// Shut the guest down in an orderly way.
    PowerOff,
    /// Nothing has been used for a while: give the host back what memory can
    /// be given (the cold page cache, scattered free pages).
    Reclaim,
    /// Start, show a page in, or stop the profile's browser (ADR 0009).
    Browser { command: BrowserCommand },
    /// Work on the browser's data while it is closed (ADR 0013); answered with
    /// [`GuestMessage::BrowserData`].
    BrowserData { request: u64, ask: DataAsk },
    /// Install or remove browser extensions while the browser is closed (chunked
    /// transfer into `~/.local/share/browser-addons/<id>/`); answered with
    /// [`GuestMessage::BrowserAddon`].
    BrowserAddonInstall { request: u64, ask: AddonAsk },
    /// Works on the machine's files as its user (ADR 0017); answered with
    /// [`GuestMessage::Files`].
    Files { request: u64, ask: FileAsk },
    /// Who is signed in to the harnesses, or a sign-out, read and done as the
    /// machine's user (ADR 0010); answered with [`GuestMessage::Accounts`].
    Accounts { request: u64, ask: AccountAsk },
    /// Whether the host wants [`GuestMessage::Processes`] from now on: a
    /// sample a second while on, nothing read while off. Sent again while on
    /// when the views shown change: `details` are the costlier numbers to
    /// read with each sample (an older agent never reads them and ignores
    /// the field).
    Processes {
        watch: bool,
        #[serde(default)]
        details: Vec<ProcessDetail>,
    },
    /// This computer's wall clock now, in milliseconds since the Unix epoch:
    /// the machine's clock is set to it (at each connection, and when this
    /// computer wakes from sleep, which the machine's clock never sees). Sent
    /// only to an agent whose hello says it `sets_clock`.
    Clock { unix_ms: u64 },
    /// Signals the process `pid` that started at `started` (its pid may have
    /// been used again since); answered with [`GuestMessage::Signalled`].
    Signal {
        request: u64,
        pid: u32,
        started: u64,
        signal: ProcessSignal,
    },
}

/// vsock port in the guest where the browser's screen (RFB) is served while it runs.
pub const VIEW_PORT: u32 = 7002;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum BrowserCommand {
    /// Starts it if it is not running, with `config` (its device, as JSON) on a
    /// screen of `screen` and `prefs` (`user.js` lines) forced at its start;
    /// opens `url` in it either way. `fonts`: the system whose fonts it reads
    /// (none: Linux's, as the layer has them); `font_disk`: the person's fonts
    /// of that system are the machine's attached disk (ADR 0013).
    Open {
        config: String,
        screen: (u16, u16),
        url: Option<BrowserPage>,
        #[serde(default)]
        prefs: String,
        #[serde(default)]
        fonts: Option<FontSystem>,
        #[serde(default)]
        font_disk: bool,
        /// Whether the profile's exit carries UDP (WireGuard = true; stream exits = false).
        /// When false, HTTP/3 (QUIC) is disabled so Firefox does not stall on dropped UDP:443.
        #[serde(default)]
        udp: bool,
        /// Inactive background tab discard timeout in minutes (`0` disables `anclav-tab-sleeper`).
        #[serde(default)]
        tab_discard_minutes: u32,
        /// An agent on the host may drive it (ADR 0031): it starts with the
        /// limits that asks for. Unknown to an older guest, which starts it
        /// without them and says so (`Running::limited` false).
        #[serde(default)]
        agent_control: bool,
    },
    Close,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum BrowserState {
    /// `opened` counts the pages programs in the machine (an agent's sign-in)
    /// asked for since it booted; a new count means one was just shown in the
    /// running browser. The host asks for the person's attention, never their
    /// focus (ADR 0010). `run` tells this start of the browser from the ones
    /// before (its screen is another).
    Running {
        #[serde(default)]
        opened: u32,
        #[serde(default)]
        run: u32,
        /// It started with the limits for an agent's control (ADR 0031); an
        /// older guest never says so.
        #[serde(default)]
        limited: bool,
        /// A dialog window (a file chooser, a print or bookmark dialog) is open
        /// on its screen, or, for a limited start, the guest can no longer
        /// tell: an agent's input is refused meanwhile (ADR 0031 § 5).
        #[serde(default)]
        dialog: bool,
    },
    Stopped,
    /// `error`: the guest's words, the log's only; `why`: as a code.
    Failed {
        error: String,
        #[serde(default)]
        why: BrowserFault,
    },
    /// A program in the machine asked for a page while the browser was closed:
    /// it waits until the person opens the browser, which opens with it.
    /// `opened` as in `Running`.
    Wanted {
        url: BrowserUrl,
        #[serde(default)]
        opened: u32,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum GuestMessage {
    Hello {
        protocol: u32,
        agent_version: String,
        applied_revision: Option<u32>,
        /// The agent sets the machine's clock when told ([`HostMessage::Clock`]);
        /// an older one never says so and is never told.
        #[serde(default)]
        sets_clock: bool,
        /// The agent moves files between folders (`FileAsk::Move`); an older one
        /// never says so and is never asked (it could not read the ask).
        #[serde(default)]
        moves_files: bool,
    },
    /// Provisioning finished; the guest powers off next.
    Applied {
        revision: u32,
    },
    /// Logins over SSH are accepted.
    Ready,
    /// The authority of `Configure` is trusted in the machine (ADR 0025).
    Trusted,
    /// Whether anything in the machine is in use now (an ssh session, the
    /// browser, an install); sent each time that changes, from not in use at
    /// the start.
    Activity {
        busy: bool,
    },
    Failed {
        error: String,
    },
    Browser {
        state: BrowserState,
    },
    /// The outcome of an install (the bytes the packages take) or a removal.
    Done {
        request: u64,
        result: Result<u64, String>,
    },
    /// The outcome of [`HostMessage::HarnessStage`].
    HarnessStage {
        request: u64,
        result: Result<HarnessStageAnswer, String>,
    },
    /// The outcome of [`HostMessage::BrowserData`].
    BrowserData {
        request: u64,
        result: Result<DataAnswer, DataRefusal>,
    },
    /// The outcome of [`HostMessage::BrowserAddonInstall`].
    BrowserAddon {
        request: u64,
        result: Result<AddonAnswer, DataRefusal>,
    },
    /// How an install (`request`) stands while it runs.
    Progress {
        request: u64,
        progress: InstallProgress,
    },
    /// The outcome of [`HostMessage::Models`]: the ids, or why there are none.
    Models {
        request: u64,
        result: Result<Vec<ModelId>, String>,
    },
    /// The outcome of [`HostMessage::Files`].
    Files {
        request: u64,
        result: Result<FileAnswer, FileRefusal>,
    },
    /// The outcome of [`HostMessage::Accounts`]: never a token, only the
    /// accounts' names and plans; the reason in fixed words.
    Accounts {
        request: u64,
        result: Result<AccountAnswer, String>,
    },
    /// What runs in the machine now, while the host watches.
    Processes {
        sample: ProcessSample,
    },
    /// The outcome of [`HostMessage::Signal`].
    Signalled {
        request: u64,
        result: Result<(), SignalRefusal>,
    },
    /// User-owned listening TCP servers inside the guest; emitted only when the sorted list changes (ADR 0023).
    Ports {
        ports: Vec<GuestPort>,
    },
    /// The browser's open tabs, each time they change while it runs (ADR
    /// 0009), each picture once a connection; only to a host whose
    /// `Configure` said it takes them. At most [`TABS_LINE_MAX`] a line.
    Tabs {
        update: TabsUpdate,
    },
}

#[derive(Debug, Error)]
pub enum WireError {
    #[error("connection closed")]
    Closed,
    #[error("line longer than {MAX_LINE} bytes")]
    TooLong,
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error("bad message: {0}")]
    Json(#[from] serde_json::Error),
}

/// Writes one message as a JSON line.
pub fn send<T: Serialize>(w: &mut impl Write, msg: &T) -> Result<(), WireError> {
    let mut line = serde_json::to_vec(msg)?;
    line.push(b'\n');
    w.write_all(&line)?;
    w.flush()?;
    Ok(())
}

/// Reads one JSON line.
pub fn recv<T: DeserializeOwned>(r: &mut (impl BufRead + ?Sized)) -> Result<T, WireError> {
    Ok(serde_json::from_slice(&limits::recv_line(r)?)?)
}

mod limits;
pub use limits::{TABS_LINE_MAX, recv_guest};

#[cfg(test)]
#[path = "lib_tests.rs"]
mod tests;
