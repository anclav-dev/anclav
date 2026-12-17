//! Changes to the data that run once per data directory (a newer format of
//! something kept before): each has a name, and a marker file under `done/`
//! says it ran to the end. One that failed runs again next time.

use std::fs;
use std::io;
use std::os::unix::fs::DirBuilderExt;

use crate::Layout;

/// The ending of a marker file under `done/`.
pub(crate) const DONE: &str = ".done";

/// Runs `change` unless `name` already ran to the end in this data directory;
/// true when it ran now.
pub fn run_once<E>(layout: &Layout, name: &str, change: impl FnOnce() -> Result<(), E>) -> io::Result<bool>
where
    E: std::fmt::Display,
{
    let dir = layout.home().join("done");
    let marker = dir.join(format!("{name}{DONE}"));
    if marker.exists() {
        return Ok(false);
    }
    change().map_err(|e| io::Error::other(e.to_string()))?;
    fs::DirBuilder::new().recursive(true).mode(0o700).create(&dir)?;
    fs::write(&marker, b"")?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test fails by panicking")]

    use super::*;

    #[test]
    fn a_change_runs_once_and_again_after_it_failed() {
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path().to_owned());
        let failed = run_once(&layout, "x-1", || Err::<(), _>("no"));
        assert!(failed.is_err());
        let mut ran = 0;
        assert!(
            run_once(&layout, "x-1", || {
                ran += 1;
                Ok::<(), String>(())
            })
            .unwrap()
        );
        assert!(
            !run_once(&layout, "x-1", || {
                ran += 1;
                Ok::<(), String>(())
            })
            .unwrap()
        );
        assert_eq!(ran, 1);
    }
}
