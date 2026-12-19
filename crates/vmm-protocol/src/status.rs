//! What a VMM says of its machine: kept in its memory for the control socket
//! and mirrored to [`crate::STATUS_FILE`].

use anclav_domain::{Fault, IdleStatus, InstallProgress, PinMismatch, PortStatus};
use anclav_guest_protocol::BrowserState;
use serde::{Deserialize, Serialize};

use crate::ProjectStatus;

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
    /// The [`crate::CONTROL_VERSION`] of the VMM that writes it; 0 from one made before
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
    /// How many times the browser's open tabs changed since the machine
    /// booted: the list itself stays in the VMM's memory, never in the
    /// status file, and is asked for ([`crate::ControlRequest::BrowserTabs`])
    /// when this moves.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub browser_tabs: u32,
    /// The idle policy closed the browser (ADR 0033), not the person, after
    /// nothing used it for this many milliseconds; until it runs again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub browser_unused_ms: Option<u64>,
    /// Counter bumped whenever open computer-tool asks change in VMM memory
    /// (ADR 0038); fetched via [`crate::ControlRequest::ToolAsks`] when this moves.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub tool_asks_seq: u32,
    /// Counter bumped whenever completed/denied tool runs are queued in VMM memory
    /// (ADR 0038); drained via [`crate::ControlRequest::DrainToolRuns`] when this moves.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub tool_runs_seq: u32,
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde passes the field by reference"
)]
const fn is_zero(n: &u32) -> bool {
    *n == 0
}
