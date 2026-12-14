//! What the projects' sync leaves in a machine's run directory: per project its
//! state (`sync-<name>.json`), which says whether the last sync before a stop
//! finished.

use std::fs;
use std::path::Path;

/// Projects whose last sync before the machine stopped did not finish.
pub fn unsynced(run_dir: &Path) -> Vec<String> {
    let Ok(files) = fs::read_dir(run_dir) else {
        return Vec::new();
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
    names
}
