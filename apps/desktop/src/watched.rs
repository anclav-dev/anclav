//! What the app watches and what it hears: the words between the follower
//! ([`crate::follow`]) and the watch ([`crate::watch`]). Every target carries
//! the profile it belongs to, so a change names the profiles it touched.

use std::collections::HashSet;
use std::path::PathBuf;

/// What to watch now, each with the profile it belongs to. The caller lists
/// it again after a change, so new profiles, run directories and processes
/// are picked up.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Targets {
    /// Folders whose entries changing means a profile or machine changed;
    /// `None`: the data directory's own (profiles made or removed).
    pub folders: Vec<(PathBuf, Option<String>)>,
    /// Connection logs.
    pub logs: Vec<(PathBuf, String)>,
    /// The running machines' VMM processes.
    pub processes: Vec<(u32, String)>,
}

impl Targets {
    pub fn extend(&mut self, other: &Targets) {
        self.folders.extend(other.folders.iter().cloned());
        self.logs.extend(other.logs.iter().cloned());
        self.processes.extend(other.processes.iter().cloned());
    }
}

/// What changes touched.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Changes {
    /// Profiles or run directories made or removed: everything is listed again.
    pub listing: bool,
    /// Profiles whose folder, run directory or machine's process changed.
    pub machines: HashSet<String>,
    /// Profiles whose connection logs changed.
    pub connections: HashSet<String>,
}

impl Changes {
    pub fn everything() -> Self {
        Self {
            listing: true,
            ..Self::default()
        }
    }

    pub fn is_empty(&self) -> bool {
        !self.listing && self.machines.is_empty() && self.connections.is_empty()
    }

    pub fn merge(&mut self, other: Changes) {
        self.listing |= other.listing;
        self.machines.extend(other.machines);
        self.connections.extend(other.connections);
    }

    pub(crate) fn touch(&mut self, owner: Option<&String>, log: bool) {
        match (owner, log) {
            (None, _) => self.listing = true,
            (Some(id), true) => {
                self.connections.insert(id.clone());
            }
            (Some(id), false) => {
                self.machines.insert(id.clone());
            }
        }
    }
}
