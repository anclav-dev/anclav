//! Contract between the host core and one `anclav-vmm` process.
//!
//! The core writes a [`VmSpec`] into the machine's run directory and starts
//! `anclav-vmm <run-dir>`. The process owns the VM until the guest powers off. It
//! answers [`ControlRequest`]s on [`CONTROL_SOCKET`] and mirrors its [`VmStatus`] into
//! [`STATUS_FILE`], so the last state can be read after the process has exited (a dead
//! pid in [`PID_FILE`] means the guest powered off).

mod control;
mod entry_ssh;
mod files;
mod host_build;
pub mod lock;

use std::path::PathBuf;

use anclav_domain::{
    Endpoint, EnvVar, ExitPin, ExitSecrets, Fault, GuestAddressing, IdleStatus, InstallProgress, PinMismatch,
    PortStatus, PublicExit, PublicProxy, PublicWireGuard, SecretVar, SyncLimits, SyncReport,
};
use anclav_guest_protocol::{BootMode, BrowserState, GuestDevice};
use serde::{Deserialize, Serialize};

pub use control::{
    ACCOUNTS_WAIT, ControlRequest, ControlResponse, EXIT_CHECK, FILES_WAIT, HARNESS_STAGE_STEP_WAIT,
    LOCATE_WAIT, MODELS_WAIT, SIGNAL_WAIT, TOR_CIRCUIT_WAIT,
};
pub use entry_ssh::{ENTRY_SSH_PID, ENTRY_SSH_SOCKET, cleanup_entry_ssh};
pub use files::{
    JOURNAL_ROWS, older_journal, read_journal, read_journal_entry, read_journal_rows, read_json,
    write_json_atomic,
};
pub use host_build::{HOST_BUILD_SOCKET, HostBuildSpec, cleanup_host_build};

/// No core dumps for this process: a crash must not write the keys and passwords in
/// its memory to disk. Every binary of ours calls it first.
pub fn disable_core_dumps() {
    let none = rustix::process::Rlimit {
        current: Some(0),
        maximum: Some(0),
    };
    let _ = rustix::process::setrlimit(rustix::process::Resource::Core, none);
}

/// What this VMM's control socket, spec and status mean. Bumped whenever a
/// request, an answer or a field changes so that a VMM built before cannot serve
/// the app: a machine started by such a VMM keeps running it until it stops, and
/// the app tells the person to restart it instead of failing on a request.
pub const CONTROL_VERSION: u32 = 16;

/// Files inside a machine's run directory.
pub const SPEC_FILE: &str = "spec.json";
pub const STATUS_FILE: &str = "status.json";
pub const PID_FILE: &str = "vmm.pid";
pub const CONSOLE_LOG: &str = "console.log";
pub const VMM_LOG: &str = "vmm.log";
/// One JSON line per connection the guest opened or was refused; never payloads.
pub const NET_LOG: &str = "net.log";
/// The agents' request journal, one JSON row per line, while it is kept (ADR 0025).
pub const JOURNAL_FILE: &str = "journal.jsonl";
/// Refusals, beside [`NET_LOG`] (the network writes it: `anclav_net::REFUSALS_FILE`).
pub const NET_REFUSED_LOG: &str = "net-refused.log";
/// The machine's days (`anclav_domain::Activity`), kept across its runs (ADR 0020).
pub const ACTIVITY_FILE: &str = "activity.json";
/// What a full log file moves to before a new one starts.
pub const ROTATED_SUFFIX: &str = ".1";
/// Locked by the machine's `anclav-vmm` for its whole life (see [`lock`]).
pub const LOCK_FILE: &str = "vmm.lock";
/// Overrides libkrun's log level (0 off … 5 trace) for debugging a boot; the only
/// variable the runtime passes to the VMM.
pub const KRUN_LOG_ENV: &str = "ANCLAV_KRUN_LOG";
pub const CONTROL_SOCKET: &str = "control.sock";
/// The guest agent's stream ends here (guest vsock port [`anclav_guest_protocol::HOST_PORT`]).
pub const GUEST_SOCKET: &str = "guest.sock";
/// Connecting here reaches the guest's sshd ([`GUEST_SSH_PORT`]).
pub const SSH_SOCKET: &str = "ssh.sock";
pub const GUEST_SSH_PORT: u32 = 22;
/// Connecting here reaches the browser's screen (RFB) while it runs
/// ([`anclav_guest_protocol::VIEW_PORT`]).
pub const VIEW_SOCKET: &str = "view.sock";
/// Connecting here reaches the guest's sync server (its vsock port is the sync
/// crate's); a project's sync state is kept beside it, in `sync-<name>.json`.
pub const SYNC_SOCKET: &str = "sync.sock";
/// Connecting here reaches the guest's port-forward listener
/// ([`anclav_guest_protocol::PORT_FORWARD_PORT`], ADR 0023).
pub const PORT_FORWARD_SOCKET: &str = "ports.sock";
/// Debug-only local Unix socket streaming guest console output (`0o600`, read-only).
/// Strictly excluded from release builds.
#[cfg(debug_assertions)]
pub const DEBUG_CONSOLE_SOCKET: &str = "console.sock";
/// Debug-only env var forwarded to `anclav-vmm` (`0`/`false`/`off` disables; enabled by default in debug builds).
#[cfg(debug_assertions)]
pub const DEBUG_CONSOLE_ENV: &str = "ANCLAV_DEBUG_CONSOLE";

/// Removes `<run_dir>/console.sock` if present and not a symlink (debug builds only).
#[cfg(debug_assertions)]
pub fn cleanup_debug_console(run_dir: &std::path::Path) {
    let path = run_dir.join(DEBUG_CONSOLE_SOCKET);
    if let Ok(meta) = std::fs::symlink_metadata(&path)
        && !meta.file_type().is_symlink()
    {
        let _ = std::fs::remove_file(&path);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum KernelFormat {
    Raw,
    Elf,
    ImageGz,
    ImageZstd,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KernelSpec {
    pub path: PathBuf,
    pub format: KernelFormat,
    pub initrd: Option<PathBuf>,
    pub cmdline: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiskSpec {
    /// Shown to the guest as the disk's serial number.
    pub serial: String,
    pub path: PathBuf,
    pub read_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VmSpec {
    pub name: String,
    pub cpus: u8,
    pub memory_mib: u32,
    pub kernel: KernelSpec,
    pub disks: Vec<DiskSpec>,
    /// The NIC's MAC address.
    pub mac: [u8; 6],
    /// `MIDR_EL1` the vCPUs report. Required on macOS (local Apple Silicon); optional
    /// on remote Linux KVM servers when custom device identity is disabled.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub midr: Option<u64>,
    /// Caps of the feature ID registers (ISAR0, ISAR1, PFR0, PFR1, MMFR1, MMFR2), so
    /// the guest lists the model's features rather than the host's. Required on macOS;
    /// optional on remote Linux KVM servers when custom device identity is disabled.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id_caps: Option<[u64; 6]>,
    pub boot: BootMode,
    pub device: GuestDevice,
    pub network: NetworkSpec,
    /// Kept in sync while the machine runs (not while it provisions).
    #[serde(default)]
    pub projects: Vec<ProjectSpec>,
    /// A host file whose content holds one of these (the host's home folder) is not
    /// copied into the guest.
    #[serde(default)]
    pub host_markers: Vec<String>,
    /// Set in every login and ssh session of the guest (the profile's presets).
    #[serde(default)]
    pub environment: Vec<EnvVar>,
    /// The person's own model endpoints, until they change (ADR 0016).
    #[serde(default)]
    pub endpoints: Vec<Endpoint>,
    /// What the machine does when nothing in it has been used for a while.
    #[serde(default)]
    pub idle: IdlePolicy,
    /// The agents' request journal (ADR 0025); off in a spec from before.
    #[serde(default)]
    pub journal: JournalSpec,
    /// Opt-in sandboxed macOS host build bridge (`vsock:7003`, ADR 0030); OFF by default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_build: Option<HostBuildSpec>,
    /// Guest TCP ports pinned to auto-forward to `127.0.0.1` whenever they listen (ADR 0023).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pinned_ports: Vec<u16>,
}

/// Whether the VMM reads the model APIs' requests, and where it keeps them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct JournalSpec {
    #[serde(default)]
    pub on: bool,
    /// The rows are also appended to [`JOURNAL_FILE`] (redacted, size-capped);
    /// else they live in the VMM's memory only.
    #[serde(default)]
    pub keep: bool,
}

/// When an unused machine reclaims memory and auto-stops (ADR 0033); `None` disables
/// that phase. Activity is driven by host probes (network, SSH, CPU, ports), explicit
/// terminal/sync touches, and RAII guards for installs and host builds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct IdlePolicy {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reclaim_after_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop_after_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub keep_awake: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub browser_sleep_after_ms: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectSpec {
    pub name: String,
    pub host_path: PathBuf,
    pub guest_path: String,
    pub ignore: Vec<String>,
    pub binding: String,
    #[serde(default)]
    pub allow_private_keys: bool,
    #[serde(default)]
    pub limits: SyncLimits,
    #[serde(default)]
    pub keep_git_identity: bool,
}

/// What a VMM gets on its stdin and nowhere else: its exit's secrets (at the top,
/// as before keys existed), its optional entry hop's secrets, and the providers'
/// keys for the guest's sessions.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VmSecrets {
    #[serde(flatten)]
    pub exit: ExitSecrets,
    #[serde(default, skip_serializing_if = "ExitSecrets::is_empty")]
    pub entry: ExitSecrets,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sessions: Vec<SecretVar>,
}

impl std::fmt::Debug for VmSecrets {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("VmSecrets(***)")
    }
}

impl VmSecrets {
    /// Read from what the runtime wrote; a fixed message, never a quote of it.
    pub fn parse(text: &[u8]) -> Result<Self, &'static str> {
        if text.is_empty() {
            return Ok(Self::default());
        }
        serde_json::from_slice(text).map_err(|_| "the machine's secrets are not readable")
    }
}

/// How one project's sync stands, as shown ("synced", "syncing 3, conflicts 1").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectStatus {
    pub name: String,
    pub state: String,
    /// The same in parts; none before the first cycle.
    #[serde(default)]
    pub report: Option<SyncReport>,
}

/// Optional fail-closed first hop before `exit` in a VMM's [`NetworkSpec`] (ADR 0029).
/// Public fields only; passwords and WireGuard keys arrive in [`VmSecrets::entry`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum NetworkEntrySpec {
    #[default]
    Direct,
    Http(PublicProxy),
    Socks5(PublicProxy),
    Tor {
        port: u16,
        /// Per-profile Tor stream isolation identifier (never a secret or host detail).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        isolation: Option<String>,
    },
    UnixSocks5 {
        path: PathBuf,
    },
    #[serde(rename = "wireguard")]
    WireGuard(Box<PublicWireGuard>),
}

impl NetworkEntrySpec {
    pub const fn is_direct(&self) -> bool {
        matches!(self, Self::Direct)
    }
}

/// Everything the guest sends leaves through `exit`; the guest sees `addressing`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetworkSpec {
    /// Without its secrets: they reach the VMM on its stdin ([`VmSecrets`] as JSON),
    /// never through a file.
    pub exit: PublicExit,
    /// Optional fail-closed first hop before `exit`; defaults to `Direct` (OFF).
    #[serde(default, skip_serializing_if = "NetworkEntrySpec::is_direct")]
    pub entry: NetworkEntrySpec,
    /// Optional fail-closed lock on the observed exit IP or country.
    #[serde(default, skip_serializing_if = "ExitPin::is_off")]
    pub exit_pin: ExitPin,
    pub addressing: GuestAddressing,
    /// Days the connection log keeps its lines.
    #[serde(default = "default_log_keep_days")]
    pub log_keep_days: u32,
    /// Names refused before any exit, with everything under them.
    #[serde(default)]
    pub blocked: Vec<BlockedName>,
}

/// A refused name and what refuses it: a preset (its harness's id) or, without
/// one, the profile's own list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockedName {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
}

fn default_log_keep_days() -> u32 {
    7
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    /// The VM runs; the agent has not reported yet.
    Booting,
    /// Provisioning applied the device; the guest powers off.
    Applied,
    /// Logins over SSH are accepted.
    Ready,
    Failed,
    Stopping,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VmStatus {
    /// The [`CONTROL_VERSION`] of the VMM that writes it; 0 from one made before
    /// it was written.
    #[serde(default)]
    pub version: u32,
    pub phase: Phase,
    pub pid: u32,
    /// Milliseconds since the VMM process started, when the phase was reached.
    pub phase_at_ms: u64,
    pub applied_revision: Option<u32>,
    /// Why the machine failed, in the log's English.
    pub error: Option<String>,
    /// The same as a code the app words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fault: Option<Fault>,
    /// How the exit stands when it has a state of its own ("tunnel up", ...).
    #[serde(default)]
    pub network: Option<String>,
    /// Why the exit does not work, while it does not: a code the app words
    /// (`anclav_net::Why::code`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_why: Option<String>,
    /// Which hop (`"entry"` or `"exit"`) failed when `exit_why` is set (ADR 0029).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_hop: Option<String>,
    /// Active exit pin mismatch while the network is paused fail-closed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pin_mismatch: Option<PinMismatch>,
    #[serde(default)]
    pub projects: Vec<ProjectStatus>,
    /// The browser's last reported state; none before it was ever asked for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub browser: Option<BrowserState>,
    /// It stopped itself after nothing in it was used for the idle policy's time.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stopped_idle: bool,
    /// How the install that runs stands; none when none runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub install: Option<InstallProgress>,
    /// Times the guest gave memory back after the machine went unused (ADR
    /// 0015), since it booted; 0 from a VMM made before it was counted.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub memory_given_back: u32,
    /// Detected and forwarded guest TCP servers (ADR 0023).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ports: Vec<PortStatus>,
    /// Live idle monitor snapshot for this running machine.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idle: Option<IdleStatus>,
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde passes the field by reference"
)]
const fn is_zero(n: &u32) -> bool {
    *n == 0
}

#[cfg(test)]
#[path = "lib_tests.rs"]
mod tests;
