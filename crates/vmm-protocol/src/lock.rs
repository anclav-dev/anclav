//! Who owns a machine: the `anclav-vmm` process holding an exclusive lock on the run
//! directory's [`crate::LOCK_FILE`] (and on each writable disk) for its whole life. The
//! OS drops the lock when the process ends, however it ends, so "locked" means "a VMM
//! of this machine is alive" without trusting pid files or sockets.

use std::fs::{File, OpenOptions, TryLockError};
use std::io;
use std::path::Path;
use std::time::{Duration, Instant};

/// A checker holds a shared lock for an instant; a VMM taking its exclusive lock
/// tries again for this long before it believes another VMM holds it.
const PATIENCE: Duration = Duration::from_millis(200);
const RETRY: Duration = Duration::from_millis(5);

/// Takes the exclusive lock on `path` (created if missing), trying again for a
/// moment, since a checker ([`is_held`]) may hold it shared just then. `None` when
/// another holder keeps it.
pub fn lock_for_life(path: &Path) -> io::Result<Option<File>> {
    let start = Instant::now();
    loop {
        match try_lock(path)? {
            Some(f) => return Ok(Some(f)),
            None if start.elapsed() < PATIENCE => std::thread::sleep(RETRY),
            None => return Ok(None),
        }
    }
}

/// Takes the lock on `path` (created if missing). `None` when another holder has it.
pub fn try_lock(path: &Path) -> io::Result<Option<File>> {
    let f = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path)?;
    match f.try_lock() {
        Ok(()) => Ok(Some(f)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(e)) => Err(e),
    }
}

/// Takes the lock on an existing file (a disk) without creating or truncating it.
pub fn try_lock_existing(path: &Path) -> io::Result<Option<File>> {
    let f = File::open(path)?;
    match f.try_lock() {
        Ok(()) => Ok(Some(f)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(e)) => Err(e),
    }
}

/// Whether a VMM holds the lock on `path` right now. Checks with a shared lock, so
/// two checkers never make each other (or a starting VMM) see "running".
pub fn is_held(path: &Path) -> io::Result<bool> {
    let f = match File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    };
    match f.try_lock_shared() {
        Ok(()) => Ok(false),
        Err(TryLockError::WouldBlock) => Ok(true),
        Err(TryLockError::Error(e)) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lock_excludes_a_second_holder_until_it_is_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("vmm.lock");
        assert!(!is_held(&p).unwrap());
        let first = try_lock(&p).unwrap().unwrap();
        assert!(try_lock(&p).unwrap().is_none());
        assert!(is_held(&p).unwrap());
        drop(first);
        // Sibling tests in this crate spawn `/bin/sh` and `/bin/ps` concurrently; on macOS
        // a forked/spawned child can briefly keep the O_CLOEXEC fd (and its flock) until exec.
        let deadline = Instant::now() + PATIENCE;
        while is_held(&p).unwrap() && Instant::now() < deadline {
            std::thread::sleep(RETRY);
        }
        assert!(!is_held(&p).unwrap());
        assert!(try_lock(&p).unwrap().is_some());
    }

    #[test]
    fn disks_are_locked_in_place() {
        let dir = tempfile::tempdir().unwrap();
        let disk = dir.path().join("disk.raw");
        std::fs::write(&disk, b"data").unwrap();
        let held = try_lock_existing(&disk).unwrap().unwrap();
        assert!(try_lock_existing(&disk).unwrap().is_none());
        drop(held);
        assert_eq!(std::fs::read(&disk).unwrap(), b"data");
        assert!(try_lock_existing(&dir.path().join("missing")).is_err());
    }

    #[test]
    fn a_checker_never_keeps_a_vmm_from_its_lock() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("vmm.lock");
        std::fs::write(&p, b"").unwrap();
        // A checker that holds its shared lock a little longer than usual.
        let checker = File::open(&p).unwrap();
        checker.try_lock_shared().unwrap();
        let release = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            drop(checker);
        });
        assert!(lock_for_life(&p).unwrap().is_some());
        release.join().unwrap();
        assert!(!is_held(&dir.path().join("missing")).unwrap());
    }

    #[test]
    fn two_checkers_see_a_free_machine_as_free() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("vmm.lock");
        std::fs::write(&p, b"").unwrap();
        let other = File::open(&p).unwrap();
        other.try_lock_shared().unwrap();
        assert!(!is_held(&p).unwrap());
    }
}
