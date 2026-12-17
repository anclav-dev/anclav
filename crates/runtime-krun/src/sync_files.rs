//! What the projects' sync leaves in a machine's records: per project its
//! state (`sync-<name>.json`), which says whether the last sync before a stop
//! finished.

use std::fs;
use std::path::Path;

use anclav_app::SyncStateSealed;
use anclav_vmm_protocol::UNSYNCED_DIR;

/// Projects whose last sync before the machine stopped did not finish;
/// [`SyncStateSealed`] when the state is in an encrypted container that is
/// closed now (its records folder is elsewhere and not there).
pub fn unsynced(run_dir: &Path) -> Result<Vec<String>, SyncStateSealed> {
    let records = anclav_vmm_protocol::records_dir(run_dir);
    let Ok(files) = fs::read_dir(&records) else {
        if records == run_dir {
            return Ok(Vec::new());
        }
        // The container is closed: the names the VMM kept beside, if it kept them.
        let Ok(marked) = fs::read_dir(run_dir.join(UNSYNCED_DIR)) else {
            return Err(SyncStateSealed);
        };
        let mut names: Vec<String> = marked
            .flatten()
            .map(|f| f.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        return Ok(names);
    };
    let mut names = Vec::new();
    for f in files.flatten() {
        let file = f.file_name().to_string_lossy().into_owned();
        let Some(name) = file.strip_prefix("sync-").and_then(|n| n.strip_suffix(".json")) else {
            continue;
        };
        let state: Option<serde_json::Value> = fs::read(f.path())
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok());
        if state.is_some_and(|s| s["last_sync_complete"] == serde_json::Value::Bool(false)) {
            names.push(name.to_owned());
        }
    }
    names.sort();
    Ok(names)
}

#[cfg(test)]
mod tests {
    use anclav_vmm_protocol::{SPEC_FILE, write_json_atomic};

    use super::*;

    #[test]
    fn a_sync_state_in_a_closed_container_is_unknown_never_all_synced() {
        let root = tempfile::tempdir().unwrap();
        let run = root.path().join("run");
        fs::create_dir_all(&run).unwrap();
        assert_eq!(
            unsynced(&run).unwrap(),
            Vec::<String>::new(),
            "plain, never started"
        );
        let sealed = root.path().join("mnt/run");
        write_json_atomic(&run.join(SPEC_FILE), &serde_json::json!({ "records": sealed })).unwrap();
        assert!(unsynced(&run).is_err(), "container closed, no names kept beside");
        // A start prepares both; the VMM marks an unfinished last sync beside.
        crate::records::prepare(&run, Some(&sealed)).unwrap();
        fs::write(sealed.join("sync-app.json"), r#"{"last_sync_complete":false}"#).unwrap();
        fs::write(run.join(UNSYNCED_DIR).join("app"), "").unwrap();
        assert_eq!(unsynced(&run).unwrap(), ["app"], "container open");
        // The stop detaches the container: the plain names still answer.
        fs::remove_dir_all(root.path().join("mnt")).unwrap();
        assert_eq!(unsynced(&run).unwrap(), ["app"], "container closed");
        fs::remove_file(run.join(UNSYNCED_DIR).join("app")).unwrap();
        assert!(unsynced(&run).unwrap().is_empty(), "closed, all synced");
    }
}
