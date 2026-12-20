//! The app's own log (`app.log` in the data directory): what went wrong in a
//! command beyond what the page says, so a calm message never hides the cause.
//! The page writes a line for every failure that carries the core's words or
//! that Tauri refused (`web/src/shared/api.ts`). One file and the one before it,
//! each at most [`MAX_BYTES`].

use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::Path;
use std::sync::{Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::AppHandle;

use crate::error::CommandResult;
use crate::off_main;

/// A full file moves aside to `app.log.1`, replacing the one there.
const MAX_BYTES: u64 = 256 * 1024;
/// Longest detail kept per line; a core error is a sentence or two.
const MAX_DETAIL: usize = 2000;
/// Error details stay readable and writable by the owner only.
const LOG_MODE: u32 = 0o600;

/// Tightens a pre-existing regular log file's mode to [`LOG_MODE`] via its open
/// descriptor (`fchmod`, without following symlinks) before rotating it aside.
fn tighten_before_rotate(path: &Path) -> io::Result<()> {
    let mut opts = OpenOptions::new();
    opts.read(true);
    #[cfg(target_os = "macos")]
    opts.custom_flags(libc::O_NOFOLLOW);
    let existing = opts.open(path)?;
    let meta = existing.metadata()?;
    if !meta.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "app log is not a regular file",
        ));
    }
    if meta.permissions().mode() & 0o777 != LOG_MODE {
        existing.set_permissions(fs::Permissions::from_mode(LOG_MODE))?;
    }
    Ok(())
}

/// Appends one line: seconds since 1970, the command, what happened (one line).
pub fn append(path: &Path, command: &str, detail: &str) -> io::Result<()> {
    if let Ok(meta) = fs::symlink_metadata(path) {
        if meta.file_type().is_symlink() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "refusing to follow symlink for app log",
            ));
        }
        if meta.is_file() && meta.len() >= MAX_BYTES {
            tighten_before_rotate(path)?;
            let mut old = path.as_os_str().to_owned();
            old.push(".1");
            fs::rename(path, old)?;
        }
    }
    let at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let one_line = |s: &str| {
        s.chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .take(MAX_DETAIL)
            .collect::<String>()
    };
    let mut opts = OpenOptions::new();
    opts.create(true).append(true).mode(LOG_MODE);
    #[cfg(target_os = "macos")]
    opts.custom_flags(libc::O_NOFOLLOW);
    let mut file = opts.open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "app log is not a regular file",
        ));
    }
    if meta.permissions().mode() & 0o777 != LOG_MODE {
        file.set_permissions(fs::Permissions::from_mode(LOG_MODE))?;
    }
    writeln!(file, "{at} {}: {}", one_line(command), one_line(detail))
}

/// What machines and their syncs say of their failures, each written once: a
/// status read again keeps saying the same.
#[derive(Debug, Default)]
pub struct Failures(Mutex<HashMap<String, String>>);

impl Failures {
    /// Writes `detail` under `key` when it is new; `None`: that failure is over.
    pub fn note(&self, path: &Path, key: &str, detail: Option<&str>) {
        let mut said = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        match detail {
            Some(d) if said.get(key).map(String::as_str) != Some(d) => {
                let _ = append(path, key, d);
                said.insert(key.to_owned(), d.to_owned());
            }
            Some(_) => {}
            None => {
                said.remove(key);
            }
        }
    }
}

/// What the page reports of a failed command.
#[tauri::command]
pub async fn log_error(app: AppHandle, command: String, detail: String) -> CommandResult<()> {
    off_main::run(app, move |_, shared| {
        append(&shared.core.layout.app_log(), &command, &detail).map_err(Into::into)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_per_failure_and_a_full_file_moves_aside() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("app.log");
        append(&log, "harnesses", "Command harnesses not allowed\nby ACL").unwrap();
        let text = fs::read_to_string(&log).unwrap();
        assert!(
            text.ends_with(" harnesses: Command harnesses not allowed by ACL\n"),
            "{text}"
        );
        fs::write(&log, vec![b'x'; usize::try_from(MAX_BYTES).unwrap()]).unwrap();
        append(&log, "list_profiles", "disk full").unwrap();
        assert!(dir.path().join("app.log.1").exists());
        assert!(
            fs::read_to_string(&log)
                .unwrap()
                .contains("list_profiles: disk full")
        );
    }

    #[test]
    fn a_machines_failure_is_written_once_while_it_lasts() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("app.log");
        let f = Failures::default();
        for _ in 0..3 {
            f.note(&log, "work", Some("network stopped: reset"));
        }
        f.note(&log, "work/app", Some("cannot reach the guest"));
        f.note(&log, "work", None);
        f.note(&log, "work", Some("network stopped: reset"));
        let text = fs::read_to_string(&log).unwrap();
        assert_eq!(text.matches("work: network stopped").count(), 2, "{text}");
        assert_eq!(text.matches("work/app: cannot reach").count(), 1, "{text}");
    }

    #[test]
    fn log_file_uses_private_mode_and_refuses_symlinks() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("app.log");
        let mode = |p: &Path| fs::symlink_metadata(p).unwrap().permissions().mode() & 0o777;

        append(&log, "start_machine", "first").unwrap();
        assert_eq!(mode(&log), LOG_MODE);

        // Existing regular log with wider permissions is tightened to 0o600.
        fs::set_permissions(&log, fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(mode(&log), 0o644);
        append(&log, "start_machine", "second").unwrap();
        assert_eq!(mode(&log), LOG_MODE);

        // Symlink at app.log is refused without touching or chmodding the target.
        let target = dir.path().join("outside.txt");
        fs::write(&target, "untouched\n").unwrap();
        fs::set_permissions(&target, fs::Permissions::from_mode(0o644)).unwrap();
        let link = dir.path().join("symlink.log");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert!(append(&link, "start_machine", "third").is_err());
        assert_eq!(fs::read_to_string(&target).unwrap(), "untouched\n");
        assert_eq!(mode(&target), 0o644);
    }

    #[test]
    fn rotating_wide_mode_log_tightens_backup_to_private_mode() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("app.log");
        let rotated = dir.path().join("app.log.1");
        let mode = |p: &Path| fs::symlink_metadata(p).unwrap().permissions().mode() & 0o777;

        fs::write(&log, vec![b'x'; usize::try_from(MAX_BYTES).unwrap()]).unwrap();
        fs::set_permissions(&log, fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(mode(&log), 0o644);

        append(&log, "start_machine", "after rotation").unwrap();
        assert!(rotated.exists());
        assert_eq!(mode(&rotated), LOG_MODE, "rotated app.log.1 must be 0o600");
        assert_eq!(mode(&log), LOG_MODE, "fresh app.log must be 0o600");
    }
}
