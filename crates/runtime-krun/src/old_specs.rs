//! Earlier versions wrote a machine's spec with the exit's secrets in it (and
//! readable by others, 0644). Those files go once nothing runs from them.

use std::fs;
use std::path::Path;

use anclav_vmm_protocol::{LOCK_FILE, lock};
use serde_json::Value;

/// Fields of an exit that only an older spec holds.
const SECRET_FIELDS: [&str; 3] = ["password", "private_key", "preshared_key"];

fn holds_secrets(spec: &Path) -> bool {
    let Ok(bytes) = fs::read(spec) else { return false };
    let Ok(v) = serde_json::from_slice::<Value>(&bytes) else {
        return false;
    };
    let exit = &v["network"]["exit"];
    SECRET_FIELDS.iter().any(|f| exit.get(f).is_some())
}

/// Removes spec files holding secrets from the run directories under `runs`, except
/// in a machine that is running (its VMM still uses the file; the next call after
/// it stopped removes it). Returns how many went.
pub fn remove_secret_specs(runs: &Path) -> usize {
    let Ok(dirs) = fs::read_dir(runs) else { return 0 };
    let mut removed = 0;
    for dir in dirs.flatten().map(|d| d.path()) {
        if lock::is_held(&dir.join(LOCK_FILE)).unwrap_or(true) {
            continue;
        }
        let Ok(files) = fs::read_dir(&dir) else { continue };
        for f in files.flatten().map(|f| f.path()) {
            let name = f
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            if name.starts_with("spec")
                && f.extension().is_some_and(|e| e == "json")
                && holds_secrets(&f)
                && fs::remove_file(&f).is_ok()
            {
                removed += 1;
            }
        }
    }
    removed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn specs_with_secrets_go_unless_their_machine_runs() {
        let runs = tempfile::tempdir().unwrap();
        let old = r#"{"network":{"exit":{"kind":"http","host":"h","port":1,"user":"u","password":"pw"}}}"#;
        let new = r#"{"network":{"exit":{"kind":"http","host":"h","port":1,"user":"u"}}}"#;
        for m in ["stopped", "running"] {
            let d = runs.path().join(m);
            fs::create_dir_all(&d).unwrap();
            fs::write(d.join("spec.json"), old).unwrap();
            fs::write(d.join("spec-12-3.json"), old).unwrap();
            fs::write(d.join("status.json"), old).unwrap();
        }
        fs::write(runs.path().join("stopped/spec-new.json"), new).unwrap();
        let _held = lock::lock_for_life(&runs.path().join("running").join(LOCK_FILE))
            .unwrap()
            .unwrap();
        assert_eq!(remove_secret_specs(runs.path()), 2);
        let left = |m: &str| fs::read_dir(runs.path().join(m)).unwrap().count();
        assert_eq!(
            left("stopped"),
            2,
            "status.json and the spec without secrets stay"
        );
        assert!(runs.path().join("running/spec.json").exists());
    }
}
