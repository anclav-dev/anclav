//! Transient start-source marker (`<run_dir>/start-source`) used to pass the
//! wake origin (`ssh` or `cli`) from the CLI to the desktop event watcher
//! without symlinks or world-readable permissions.

use std::fs::{self, OpenOptions};
use std::io::{self, Read};
use std::os::unix::fs::OpenOptionsExt;

use anclav_domain::ProfileId;

use crate::json;
use crate::layout::Layout;

/// File name inside a profile's run directory carrying the wake origin.
pub const START_SOURCE_FILE: &str = "start-source";
/// Marker value written by `anclav proxy` when waking a local machine on SSH.
pub const START_SOURCE_SSH: &str = "ssh";
/// Marker value written by CLI commands (`anclav start`, `anclav run`, `anclav restart`).
pub const START_SOURCE_CLI: &str = "cli";

const MAX_START_SOURCE_BYTES: u64 = 32;

/// Returns the canonical static source label if `raw` is allowlisted (`ssh` or `cli`).
#[must_use]
pub fn normalize_start_source(raw: &str) -> Option<&'static str> {
    match raw {
        START_SOURCE_SSH => Some(START_SOURCE_SSH),
        START_SOURCE_CLI => Some(START_SOURCE_CLI),
        _ => None,
    }
}

/// Writes an allowlisted start-source marker (`ssh` or `cli`) to `<run_dir>/start-source`
/// with mode `0o600`, refusing symlinks on either the run directory or marker path.
pub fn write_start_source(layout: &Layout, id: &ProfileId, source: &str) -> io::Result<()> {
    let Some(normalized) = normalize_start_source(source) else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "unsupported start source",
        ));
    };
    let run_dir = layout.run(id);
    if let Ok(meta) = fs::symlink_metadata(&run_dir)
        && meta.file_type().is_symlink()
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "refusing symlink run directory",
        ));
    }
    json::private_dir(&run_dir)?;
    let path = layout.start_source(id);
    if let Ok(meta) = fs::symlink_metadata(&path)
        && meta.file_type().is_symlink()
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "refusing symlink start-source",
        ));
    }
    json::write_durable(&path, normalized.as_bytes())
}

/// Atomically reads and removes `<run_dir>/start-source`, ignoring symlinks and
/// any non-allowlisted content.
#[must_use]
pub fn take_start_source(layout: &Layout, id: &ProfileId) -> Option<&'static str> {
    let path = layout.start_source(id);
    let mut file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(&path)
        .ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() {
        return None;
    }
    let parsed = if meta.len() <= MAX_START_SOURCE_BYTES {
        let mut buf = String::new();
        file.by_ref()
            .take(MAX_START_SOURCE_BYTES)
            .read_to_string(&mut buf)
            .ok()
            .and_then(|_| normalize_start_source(buf.trim()))
    } else {
        None
    };
    drop(file);
    clear_start_source(layout, id);
    parsed
}

/// Removes `<run_dir>/start-source` if it is a regular file (never follows symlinks).
pub fn clear_start_source(layout: &Layout, id: &ProfileId) {
    let path = layout.start_source(id);
    if let Ok(meta) = fs::symlink_metadata(&path)
        && meta.file_type().is_file()
    {
        let _ = fs::remove_file(&path);
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::{PermissionsExt, symlink};

    use super::*;

    #[test]
    fn write_take_and_clear_round_trip_allowlisted_sources_with_0600_mode() {
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        let id = ProfileId::try_from("work").unwrap();

        write_start_source(&layout, &id, START_SOURCE_SSH).unwrap();
        let path = layout.start_source(&id);
        let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        assert_eq!(take_start_source(&layout, &id), Some(START_SOURCE_SSH));
        assert!(!path.exists());
        assert_eq!(take_start_source(&layout, &id), None);

        write_start_source(&layout, &id, START_SOURCE_CLI).unwrap();
        assert_eq!(take_start_source(&layout, &id), Some(START_SOURCE_CLI));

        write_start_source(&layout, &id, START_SOURCE_SSH).unwrap();
        clear_start_source(&layout, &id);
        assert!(!path.exists());
    }

    #[test]
    fn rejects_unknown_sources_and_cleans_up_invalid_files() {
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        let id = ProfileId::try_from("work").unwrap();

        for bad in ["", "outside", "you", "ssh\n", "CLI"] {
            assert!(write_start_source(&layout, &id, bad).is_err(), "{bad:?}");
        }

        fs::create_dir_all(layout.run(&id)).unwrap();
        let path = layout.start_source(&id);
        fs::write(&path, "bogus").unwrap();
        assert_eq!(take_start_source(&layout, &id), None);
        assert!(!path.exists(), "invalid regular marker must be removed");
    }

    #[test]
    fn refuses_symlinks_for_write_take_and_clear() {
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        let id = ProfileId::try_from("work").unwrap();
        fs::create_dir_all(layout.run(&id)).unwrap();

        let target = dir.path().join("outside-target");
        fs::write(&target, START_SOURCE_SSH).unwrap();
        let marker = layout.start_source(&id);
        symlink(&target, &marker).unwrap();

        assert!(write_start_source(&layout, &id, START_SOURCE_CLI).is_err());
        assert_eq!(take_start_source(&layout, &id), None);
        clear_start_source(&layout, &id);
        assert!(fs::symlink_metadata(&marker).is_ok());
        assert_eq!(fs::read_to_string(&target).unwrap(), START_SOURCE_SSH);
    }
}
