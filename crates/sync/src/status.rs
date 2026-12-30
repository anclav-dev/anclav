//! What a cycle reads and how a project's sync is shown.

use std::collections::BTreeSet;
use std::fmt;

use crate::mass::MassDeletion;
use crate::objects_hold::ObjectsWaiting;
use crate::retry::Told;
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
    pub external_links: usize,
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
    /// The project folder on this computer is gone, unreadable or empty while
    /// the machine still has its files (emptied on purpose too: removing the
    /// project is how everything goes): nothing is synced (nor deleted) until
    /// it is back.
    FolderGone,
    /// Another folder, holding few of the project's files, is at the project's
    /// path: nothing is synced (nor deleted) until the project's folder is back.
    FolderReplaced,
    /// Many deletions at once on one side, made only once they stood a while.
    MassDeletion(MassDeletion),
    /// Git objects deleted on one side, kept on the other until the objects that
    /// replace them are there.
    ObjectsWaiting(ObjectsWaiting),
    /// A change one side cannot make, waiting to be tried again.
    Refused(Told),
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
            Self::FolderGone => f.write_str(
                "the project folder on this computer is missing, unreadable or empty; \
                 nothing is synced or deleted in the machine until it is back",
            ),
            Self::FolderReplaced => f.write_str(
                "another folder, without most of the project's files, is at the project's path on this \
                 computer; nothing is synced or deleted in the machine until the project's folder is back",
            ),
            Self::MassDeletion(m) => {
                let (deleted, waits) = if m.on_guest {
                    ("on this computer", "the machine")
                } else {
                    ("in the machine", "this computer")
                };
                write!(
                    f,
                    "{} files deleted {deleted} at once are not deleted on {waits} yet; they are if they \
                     stay deleted for {} minutes",
                    m.files,
                    crate::mass::MASS_WAIT.as_secs() / 60
                )
            }
            Self::ObjectsWaiting(o) => {
                let (from, here) = if o.on_guest {
                    ("this computer", "in the machine")
                } else {
                    ("the machine", "on this computer")
                };
                write!(
                    f,
                    "{} from {from} is not {here} yet, so the git objects it replaces are kept {here} until it is",
                    o.path
                )
            }
            Self::Refused(t) => {
                let side = if t.on_guest {
                    "the machine"
                } else {
                    "this computer"
                };
                write!(f, "{} could not be synced to {side}: {}", t.path, t.why)
            }
        }
    }
}

/// A guest file waiting for the person, with the content's hash they accept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToReview {
    pub path: String,
    pub hash: Hash,
}

impl Status {
    /// Older guests cannot identify external links. Treat unknown skips as errors.
    pub fn read_errors(&self) -> usize {
        self.skipped.saturating_sub(self.external_links)
    }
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
            (self.read_errors(), "not synced"),
            (self.external_links, "external links"),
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
