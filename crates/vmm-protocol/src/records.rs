//! A machine's records: what it did, kept after it stops (its connections, the
//! agents' requests, its console, its days, its projects' sync state). They are
//! in its run directory unless the spec names a folder of their own
//! ([`crate::VmSpec::records`]): for an encrypted local profile, a folder inside
//! its mounted container, so none of it is readable without the profile's key.
//! Sockets, the spec, the status and the lock stay in the run directory either
//! way (a socket's path must stay short, and the state of a stopped machine is
//! read with its container closed).

use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::{SPEC_FILE, VmSpec, read_json};

pub const CONSOLE_LOG: &str = "console.log";
/// One JSON line per connection the guest opened or was refused; never payloads.
pub const NET_LOG: &str = "net.log";
/// The agents' request journal, one JSON row per line, while it is kept (ADR 0025).
pub const JOURNAL_FILE: &str = "journal.jsonl";
/// Refusals, beside [`NET_LOG`] (the network writes it: `anclav_net::REFUSALS_FILE`).
pub const NET_REFUSED_LOG: &str = "net-refused.log";
/// The machine's days (`anclav_domain::Activity`), kept across its runs (ADR 0020).
pub const ACTIVITY_FILE: &str = "activity.json";
/// In the run directory of a machine whose records are elsewhere: one empty
/// file per project (by its name) whose last sync before a stop did not
/// finish, readable while the records' container is closed.
pub const UNSYNCED_DIR: &str = "unsynced";
/// A project's sync state (the last tree both sides agreed on), by its name.
#[must_use]
pub fn sync_state_file(project: &str) -> String {
    format!("sync-{project}.json")
}

impl VmSpec {
    /// The folder the machine keeps its records in, for a run directory.
    #[must_use]
    pub fn records_in(&self, run_dir: &Path) -> PathBuf {
        self.records.clone().unwrap_or_else(|| run_dir.to_owned())
    }
}

/// Only the field this needs of a spec of any version.
#[derive(Deserialize)]
struct RecordsOf {
    #[serde(default)]
    records: Option<PathBuf>,
}

/// Where the machine of `run_dir` keeps its records, as its last spec says:
/// the run directory itself unless it named a folder of their own. A folder in
/// a container that is closed now simply holds nothing.
#[must_use]
pub fn records_dir(run_dir: &Path) -> PathBuf {
    read_json::<RecordsOf>(&run_dir.join(SPEC_FILE))
        .ok()
        .and_then(|spec| spec.records)
        .unwrap_or_else(|| run_dir.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::write_json_atomic;

    #[test]
    fn records_follow_the_spec_and_stay_in_the_run_directory_without_one() {
        let run = tempfile::tempdir().unwrap();
        assert_eq!(records_dir(run.path()), run.path(), "never started");
        write_json_atomic(&run.path().join(SPEC_FILE), &serde_json::json!({ "name": "p" })).unwrap();
        assert_eq!(records_dir(run.path()), run.path(), "a spec from before");
        let sealed = run.path().join("mnt/run");
        write_json_atomic(
            &run.path().join(SPEC_FILE),
            &serde_json::json!({ "name": "p", "records": sealed }),
        )
        .unwrap();
        assert_eq!(records_dir(run.path()), sealed);
        assert_eq!(sync_state_file("app"), "sync-app.json");
    }
}
