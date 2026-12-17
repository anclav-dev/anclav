//! Small files written durably: a crash at any point leaves the old file or the
//! new one, whole (temporary file, `fsync`, rename, directory `fsync`).

use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use rand::RngCore;
use serde::Serialize;
use serde::de::DeserializeOwned;

/// Data directories are the person's alone (they hold keys and disks), even when
/// `ANCLAV_HOME` points somewhere shared.
pub const PRIVATE_DIR: u32 = 0o700;
pub const PRIVATE_FILE: u32 = 0o600;

pub fn private_dir(dir: &Path) -> io::Result<()> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(PRIVATE_DIR)
        .create(dir)
}

/// Each write's own temporary name: two processes (the app, the command line) or
/// threads writing one file never write into each other's, and one left by a
/// crashed process (whose id was reused since) never stands in the way.
fn temporary(path: &Path) -> std::path::PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("file");
    let nonce = rand::rng().next_u64();
    path.with_extension(format!("{ext}.{}.{n}.{nonce:016x}.tmp", std::process::id()))
}

/// Makes a rename (or a removal) in `dir` durable.
pub fn sync_dir(dir: &Path) -> io::Result<()> {
    fs::File::open(dir)?.sync_all()
}

/// Writes `bytes` to `path`, readable by the person only (0600), so that a crash
/// at any point leaves either the old file or the new one, whole: a temporary
/// file of its own (`O_EXCL`, `O_NOFOLLOW`), synced, `prepare`d (e.g. kept out
/// of backups), renamed over `path`, then the directory synced. The temporary
/// file never outlives a failure.
pub fn write_durable_with(path: &Path, bytes: &[u8], prepare: impl FnOnce(&Path)) -> io::Result<()> {
    let tmp = temporary(path);
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(PRIVATE_FILE)
        .custom_flags(libc::O_NOFOLLOW)
        .open(&tmp)?;
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    let placed = written.and_then(|()| {
        prepare(&tmp);
        fs::rename(&tmp, path)
    });
    if let Err(e) = placed {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    match path.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => sync_dir(dir),
        _ => sync_dir(Path::new(".")),
    }
}

/// [`write_durable_with`] with nothing to prepare.
pub fn write_durable(path: &Path, bytes: &[u8]) -> io::Result<()> {
    write_durable_with(path, bytes, |_| {})
}

/// How often a lock held by another is tried again ([`hold_within`]).
const LOCK_RETRY: Duration = Duration::from_millis(50);

fn lock_file(path: &Path) -> io::Result<fs::File> {
    if let Some(dir) = path.parent() {
        private_dir(dir)?;
    }
    fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .mode(PRIVATE_FILE)
        .open(path)
}

/// A lock every process takes on `path` (`flock`), held until the file is
/// dropped: `shared` for many holders at once, else alone. The file stays.
pub fn hold(path: &Path, shared: bool) -> io::Result<fs::File> {
    let file = lock_file(path)?;
    if shared {
        file.lock_shared()?;
    } else {
        file.lock()?;
    }
    Ok(file)
}

/// [`hold`], waiting at most `wait` for another holder: `None` when it kept
/// the lock all that time.
pub fn hold_within(path: &Path, shared: bool, wait: Duration) -> io::Result<Option<fs::File>> {
    let file = lock_file(path)?;
    let deadline = Instant::now() + wait;
    loop {
        let got = if shared {
            file.try_lock_shared()
        } else {
            file.try_lock()
        };
        match got {
            Ok(()) => return Ok(Some(file)),
            Err(fs::TryLockError::WouldBlock) => {}
            Err(fs::TryLockError::Error(e)) => return Err(e),
        }
        if Instant::now() >= deadline {
            return Ok(None);
        }
        std::thread::sleep(LOCK_RETRY);
    }
}

/// JSON written durably, readable by the person only (0600).
pub fn write<T: Serialize>(path: &Path, value: &T) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        private_dir(dir)?;
    }
    write_durable(path, &serde_json::to_vec_pretty(value)?)
}

/// Text written durably, readable by the person only.
pub fn write_text(path: &Path, text: &str) -> io::Result<()> {
    write_durable(path, text.as_bytes())
}

/// `None` when the file does not exist.
pub fn read<T: DeserializeOwned>(path: &Path) -> io::Result<Option<T>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(serde_json::from_slice(&bytes)?)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    fn names(dir: &Path) -> Vec<String> {
        let mut out: Vec<String> = fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        out.sort();
        out
    }

    #[test]
    fn durable_writes_replace_whole_files_privately_and_leave_no_temporary_on_failure() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("current");
        write_text(&path, "one").unwrap();
        write_text(&path, "two").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "two");
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            PRIVATE_FILE
        );
        write(&d.path().join("state.json"), &serde_json::json!({ "a": 1 })).unwrap();
        assert_eq!(names(d.path()), ["current", "state.json"]);

        // A rename that cannot happen (the target is a directory that is not
        // empty): the old state stays and no temporary file is left behind.
        let blocked = d.path().join("blocked");
        fs::create_dir(&blocked).unwrap();
        fs::write(blocked.join("inside"), "x").unwrap();
        assert!(write_text(&blocked, "new").is_err());
        assert_eq!(names(d.path()), ["blocked", "current", "state.json"]);
    }
}
