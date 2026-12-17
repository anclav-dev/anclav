//! A profile's locks: files under `locks/`, held with `flock`, so threads of one
//! process wait for each other as the app and the command line do. Whoever waits
//! makes the file and whoever lets go removes it, so it is there only while it is
//! held or waited for. Who gets a lock checks that its file is still the one
//! there: if not, the holder before was done and removed it, and the lock is
//! taken again on the file there now.

use std::fs::{self, File, TryLockError};
use std::io;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use anclav_app::ProfileLock;

use crate::json;

/// A held lock: its file goes first, then the lock with the file's closing.
struct Held {
    path: PathBuf,
    file: File,
}

impl Drop for Held {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
        let _ = self.file.unlock();
    }
}

/// Waits for, then holds, the lock at `path` (in `dir`).
pub(crate) fn wait_for(dir: &Path, path: &Path) -> io::Result<ProfileLock> {
    loop {
        if let Some(held) = take(dir, path, true)? {
            return Ok(held);
        }
    }
}

/// Holds the lock at `path` (in `dir`) when no one else does; `None`, without
/// waiting, while someone holds it.
pub(crate) fn try_take(dir: &Path, path: &Path) -> io::Result<Option<ProfileLock>> {
    loop {
        match take(dir, path, false) {
            Ok(Some(held)) => return Ok(Some(held)),
            Ok(None) => {}
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Ok(None),
            Err(e) => return Err(e),
        }
    }
}

/// One try: `None` when the file was replaced while it was being locked (try
/// again); a `WouldBlock` error when `wait` is off and someone holds it.
fn take(dir: &Path, path: &Path, wait: bool) -> io::Result<Option<ProfileLock>> {
    json::private_dir(dir)?;
    let file = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .mode(json::PRIVATE_FILE)
        .open(path)?;
    if wait {
        file.lock()?;
    } else {
        match file.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => return Err(io::ErrorKind::WouldBlock.into()),
            Err(TryLockError::Error(e)) => return Err(e),
        }
    }
    let held = file.metadata()?;
    match fs::metadata(path) {
        Ok(now) if (now.dev(), now.ino()) == (held.dev(), held.ino()) => Ok(Some(ProfileLock::new(Held {
            path: path.to_path_buf(),
            file,
        }))),
        Ok(_) => Ok(None),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}
