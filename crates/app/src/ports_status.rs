//! Runtime status shapes reported by [`crate::ports::MachineRuntime`].

use anclav_domain::{
    Failure, Identity, IdleStatus, InstallProgress, PinMismatch, PortStatus, Profile, PublicExit, SyncReport,
};

use crate::browser::BrowserStatus;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MachinePhase {
    Booting,
    Applied,
    Ready,
    Failed,
    Stopping,
}

/// How a project's sync stands ("synced", "syncing 3, conflicts 1", ...).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProjectSync {
    pub name: String,
    pub state: String,
    /// The same in parts; none before the first cycle.
    pub report: Option<SyncReport>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(
    clippy::large_enum_variant,
    reason = "read, looked at and dropped; never kept in bulk"
)]
pub enum RuntimeStatus {
    Stopped {
        last: Option<MachinePhase>,
        applied_revision: Option<u32>,
        error: Option<Failure>,
        /// It stopped itself: nothing in it was used for the idle time.
        idle: bool,
    },
    Running {
        phase: MachinePhase,
        applied_revision: Option<u32>,
        error: Option<Failure>,
        /// The exit the machine booted with, when known: traffic keeps leaving
        /// through it until a restart, whatever the profile says now.
        exit: Option<PublicExit>,
        /// The identity the machine booted with, when known: ssh reaches it as
        /// that until a restart, whatever the profile says now.
        identity: Option<Identity>,
        /// The exit's own state, for exits that have one.
        network: Option<ExitState>,
        projects: Vec<ProjectSync>,
        /// The browser's last state; none before it was asked for.
        browser: Option<BrowserStatus>,
        /// How the install that runs stands; none when none runs.
        install: Option<InstallProgress>,
        /// Started by an older version of the app's VMM, which cannot do
        /// everything this one asks: the person restarts it (ADR 0012).
        outdated: bool,
        /// Times it gave memory back after going unused, since it booted.
        memory_given_back: u32,
        /// Whether the app reaches it now.
        reach: MachineReach,
        /// Detected and forwarded guest TCP servers (ADR 0023).
        ports: Vec<PortStatus>,
        /// Live idle monitor state reported by the VMM.
        idle: Option<IdleStatus>,
        /// Counter bumped whenever open computer-tool asks change in VMM memory (ADR 0038).
        tool_asks_seq: u32,
        /// Counter bumped whenever completed/denied tool runs are queued in VMM memory (ADR 0038).
        tool_runs_seq: u32,
    },
}

/// Whether the app reaches a running machine (ADR 0019): one on this
/// computer always; one on a server runs on whether or not its server
/// answers, and shows what it last said meanwhile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MachineReach {
    Local,
    Connected,
    /// Not reached since this moment (seconds since the Unix epoch).
    Unreachable {
        since: u64,
    },
}

/// How a machine's exit stands, as its network says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExitState {
    /// In English, for the command line ("tunnel up", "exit down: …").
    pub text: String,
    /// Why it does not work, while it does not: a code the page words
    /// (`anclav_net::Why::code`); `unknown` from a machine too old to say.
    pub down: Option<String>,
    /// Which hop (`"entry"` or `"exit"`) failed when `down` is set (ADR 0029).
    pub hop: Option<String>,
    /// Active exit pin mismatch while the network is paused fail-closed.
    pub pin_mismatch: Option<PinMismatch>,
}

impl RuntimeStatus {
    /// Why the running machine's exit does not work, when it does not: its
    /// connections cannot leave.
    pub fn exit_down(&self) -> Option<&str> {
        let Self::Running {
            network: Some(state), ..
        } = self
        else {
            return None;
        };
        state.down.as_deref()
    }

    /// Which hop (`"entry"` or `"exit"`) is down, when known.
    pub fn exit_hop(&self) -> Option<&str> {
        let Self::Running {
            network: Some(state), ..
        } = self
        else {
            return None;
        };
        state.hop.as_deref()
    }

    /// Active exit pin mismatch when the network is paused fail-closed.
    pub fn pin_mismatch(&self) -> Option<&PinMismatch> {
        let Self::Running {
            network: Some(state), ..
        } = self
        else {
            return None;
        };
        state.pin_mismatch.as_ref()
    }

    /// What ssh reaches the profile's machine as: the identity it booted with
    /// while it runs, else the one its next start applies.
    pub fn identity(&self, profile: &Profile) -> Identity {
        match self {
            Self::Running {
                identity: Some(booted),
                ..
            } => booted.clone(),
            _ => profile.device.identity(),
        }
    }
}
