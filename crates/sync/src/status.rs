//! What a cycle reads and how a project's sync is shown.

use std::collections::BTreeSet;
use std::fmt;

use crate::tree::Hash;

/// What changed on a side since the last cycle, as its watcher said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Changes {
    Nothing,
    Paths(BTreeSet<String>),
    /// Too much to list, or unknown (a start): read everything.
    All,
}

impl Changes {
    /// Both changes together.
    pub fn add(&mut self, more: Option<Vec<String>>) {
        match (std::mem::replace(self, Self::Nothing), more) {
            (Self::All, _) | (_, None) => *self = Self::All,
            (Self::Nothing, Some(p)) => *self = Self::Paths(p.into_iter().collect()),
            (Self::Paths(mut set), Some(p)) => {
                set.extend(p);
                *self = Self::Paths(set);
            }
        }
    }
}

/// A project's sync as shown to the person.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Status {
    /// Changes still to make (0: in sync).
    pub pending: usize,
    /// Changes set out to make since the sync started; it grows with each
    /// cycle that moved something (the machine is in use then).
    pub made: u64,
    /// Files both sides agree on.
    pub files: usize,
    /// Conflict copies on both sides, relative to the project's folder.
    pub conflicts: Vec<String>,
    /// Files kept on the host because they name it (or hold a key). Files
    /// waiting for review are in `review` only.
    pub held: Vec<String>,
    /// The guest's own versions of what only the host gives (git config,
    /// hooks): they stay in the guest, the host has none.
    pub guest_kept: Vec<String>,
    /// Paths left out: unreadable, or links that point out of the project.
    pub skipped: usize,
    pub too_large: usize,
    /// Guest names the Mac would take for another (case, Unicode form).
    pub clashes: usize,
    /// Folders not removed because they still hold files that were not synced.
    pub kept: usize,
    /// Guest changes that wait for the person to accept them (`.gitmodules` …).
    pub review: Vec<ToReview>,
    /// Hooks the Mac's git runs (they may run project files the guest changed).
    pub mac_hooks: Vec<String>,
    /// The host's-only files the guest changed and got back as the host has them.
    pub put_back: usize,
    pub error: Option<Stop>,
}

/// Why a project's sync does not run as it should: each case the app words
/// apart, the system's own words kept for the log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stop {
    /// The project is over its size limit, in GiB.
    TooLarge { limit_gib: u64 },
    /// This computer's disk is nearly full.
    DiskNearlyFull,
    /// A path that changed differently on both sides, left for the person.
    BothChanged { path: String },
    /// The guest's sync could not be reached.
    Unreachable(String),
    /// The guest's sync broke off mid-cycle.
    Broke(String),
}

impl fmt::Display for Stop {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge { limit_gib } => {
                write!(f, "the project is larger than its limit of {limit_gib} GiB")
            }
            Self::DiskNearlyFull => f.write_str("this computer's disk is nearly full"),
            Self::BothChanged { path } => {
                write!(
                    f,
                    "{path} changed differently on both sides; settle it with git on one side"
                )
            }
            Self::Unreachable(e) => write!(f, "cannot reach the guest: {e}"),
            Self::Broke(e) => write!(f, "the guest's sync stopped: {e}"),
        }
    }
}

/// A guest file waiting for the person, with the content's hash they accept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToReview {
    pub path: String,
    pub hash: Hash,
}

impl fmt::Display for Status {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (&self.error, self.pending) {
            (Some(e), _) => write!(f, "error: {e}")?,
            (None, 0) => f.write_str("synced")?,
            (None, n) => write!(f, "syncing {n}")?,
        }
        for (n, what) in [
            (self.conflicts.len(), "conflicts"),
            (self.held.len(), "held back"),
            (self.guest_kept.len(), "kept in the machine"),
            (self.skipped, "not synced"),
            (self.too_large, "too large"),
            (self.clashes, "name clashes"),
            (self.kept, "kept folders"),
            (self.review.len(), "to review"),
            (self.mac_hooks.len(), "git hooks on this computer"),
            (self.put_back, "put back"),
        ] {
            if n > 0 {
                write!(f, ", {what} {n}")?;
            }
        }
        Ok(())
    }
}
