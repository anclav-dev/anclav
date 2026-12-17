//! Why a machine, or a project's sync, stopped working: a code the app words in
//! the person's language, with the values it needs. The English the log keeps
//! travels beside it, never in place of it, so no core sentence reaches a page.

use std::fmt;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "code", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Fault {
    /// The machine could not be set up: its runner, its disks or its settings.
    Setup,
    /// The machine's network stopped: nothing it sends gets out.
    NetworkStopped,
    /// The process that runs the machine crashed.
    Crashed,
    /// The machine's agent did not answer as it should as the machine started,
    /// or the link to it broke.
    AgentSilent,
    /// The machine's image speaks another version of Anclav.
    AgentProtocol,
    /// The system in the machine could not start what Anclav needs (its
    /// words, the guest's, are the log's only).
    AgentFailed,
    /// The machine stopped while it started, without saying why.
    BootStopped,
    /// How the machine stands could not be read.
    Unreadable,
    /// A project is larger than its limit.
    TooLarge { limit_gib: u64 },
    /// This computer's disk is nearly full: the sync waits for space.
    DiskNearlyFull,
    /// A file changed differently on both sides and is left for the person.
    BothChanged { path: String },
    /// The sync could not reach the machine.
    SyncUnreachable,
    /// The sync with the machine broke off; it tries again.
    SyncBroke,
    /// The sync could not run (it could not start, or it crashed).
    SyncFailed,
    /// The project folder on this computer is gone, unreadable or empty while
    /// the machine still has its files: nothing is synced, or deleted in the
    /// machine, until it is back.
    ProjectFolderGone,
    /// Another folder, without most of the project's files, is at the project's
    /// path on this computer: nothing is synced, or deleted in the machine,
    /// until the project's folder is back.
    ProjectFolderReplaced,
    /// Many files deleted at once on one side wait before the other side
    /// follows (`on_machine`: they wait to be deleted in the machine).
    MassDeletion { files: u64, on_machine: bool },
    /// Git objects deleted on one side are kept on the other until `path` (an
    /// object or pack replacing them) is there too (`on_machine`: they wait to be
    /// deleted in the machine).
    GitObjectsWaiting { path: String, on_machine: bool },
    /// A change one side cannot make (`on_machine`: the machine's side); it is
    /// tried again, less and less often, and at once when the file changes.
    SyncRefused {
        path: String,
        why: SyncRefusal,
        on_machine: bool,
    },
    /// The person's account on this computer could not be read, so nothing is
    /// synced (the files would be checked against nothing).
    NoAccount,
    /// Said by a machine too old to give a code, in words only.
    #[serde(other)]
    Unknown,
}

/// Why one side could not take a change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SyncRefusal {
    /// Its disk is full.
    DiskFull,
    /// The name is longer than its file system holds.
    NameTooLong,
    /// It may not write there.
    NotWritable,
    /// This computer's copies of what the machine changed recently are full:
    /// the machine may not delete or replace more there yet.
    RecoveryFull,
    /// The file is larger than this computer's copies of what the machine
    /// changes may be: the machine may not delete or replace it there.
    TooLargeToKeep,
    /// Anything else: the log has the words.
    Other,
}

/// A fault with the log's English: what the person may copy, never what a page
/// shows as its words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    pub fault: Fault,
    pub detail: String,
}

impl Failure {
    pub fn new(fault: Fault, detail: impl Into<String>) -> Self {
        Self {
            fault,
            detail: detail.into(),
        }
    }

    /// As a machine or a report keeps it: the code when it gave one, its words
    /// always. `None` when it says neither.
    pub fn of(fault: Option<Fault>, detail: Option<String>) -> Option<Self> {
        match (fault, detail) {
            (None, None) => None,
            (fault, detail) => Some(Self::new(
                fault.unwrap_or(Fault::Unknown),
                detail.unwrap_or_default(),
            )),
        }
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.detail)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fault_reads_back_and_one_from_a_newer_machine_is_unknown() {
        let f = Fault::TooLarge { limit_gib: 4 };
        let json = serde_json::to_string(&f).unwrap();
        assert_eq!(json, r#"{"code":"tooLarge","limitGib":4}"#);
        assert_eq!(serde_json::from_str::<Fault>(&json).unwrap(), f);
        let later: Fault = serde_json::from_str(r#"{"code":"somethingNew","x":1}"#).unwrap();
        assert_eq!(later, Fault::Unknown);
    }

    #[test]
    fn words_alone_are_an_unknown_fault_and_nothing_is_none() {
        assert_eq!(Failure::of(None, None), None);
        let old = Failure::of(None, Some("bad locale".into())).unwrap();
        assert_eq!((old.fault, old.detail.as_str()), (Fault::Unknown, "bad locale"));
        assert_eq!(Failure::of(Some(Fault::Crashed), None).unwrap().to_string(), "");
    }
}
