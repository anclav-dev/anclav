//! The machines' connection logs, as a port.

use std::time::Duration;

pub use anclav_domain::Refuser;
use anclav_domain::{Activity, ProfileId};

use super::PortResult;

/// One connection a machine opened or was refused.
#[derive(Debug, Clone, PartialEq)]
pub struct Connection {
    /// Seconds since the Unix epoch.
    pub at: f64,
    /// `host:port` as the guest asked for it (a name when it used one).
    pub dest: String,
    pub outcome: ConnectionOutcome,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConnectionOutcome {
    /// Went out through the exit; `open` until it closed (no byte counts before).
    Allowed { sent: u64, received: u64, open: bool },
    /// Stopped on the host before anything left it.
    Refused(NotOut),
    /// The exit could not connect.
    Failed(NotOut),
}

/// Why a connection did not go out: a code the page words
/// (`anclav_net::Why::code`) and the preset that refused it, if one did;
/// `unknown` from a log too old to say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotOut {
    pub why: String,
    pub preset: Option<String>,
    pub hop: Option<String>,
}

/// The connections the presets and the profile's own list refused over a while.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Blocked {
    pub count: u64,
    /// What refused the most of them; none when nothing was refused.
    pub most: Option<Refuser>,
}

/// The machines' connection logs: which hosts they reached and when, never payloads.
pub trait ConnectionLog {
    /// The newest connections of one machine, at most `limit`, newest first.
    fn recent(&self, id: &ProfileId, limit: usize) -> PortResult<Vec<Connection>>;
    /// The same of its refusals alone.
    fn refused(&self, id: &ProfileId, limit: usize) -> PortResult<Vec<Connection>>;
    /// What the presets and its own list refused since `since` (seconds since
    /// the Unix epoch, on a quarter hour as a local midnight is), counted as
    /// the log is read, never by reading it again.
    fn blocked_since(&self, id: &ProfileId, since: f64) -> PortResult<Blocked>;
    /// The bytes all logs take on disk.
    fn size_bytes(&self) -> PortResult<u64>;
    /// Removes log files last written longer than `age` ago; returns how many.
    fn prune(&self, age: Duration) -> PortResult<usize>;
    /// Empties every machine's log; running machines keep logging.
    fn clear(&self) -> PortResult<()>;
}

/// What the machines did, day by day (ADR 0020).
pub trait ActivityLog {
    /// A machine's days as its VMM last wrote them; empty before it ran.
    fn activity(&self, id: &ProfileId) -> PortResult<Activity>;
}
