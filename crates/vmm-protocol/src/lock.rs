//! Who owns a machine: the `anclav-vmm` process holding an exclusive lock on the run
//! directory's [`crate::LOCK_FILE`] (and on each writable disk) for its whole life. The
//! OS drops the lock when the process ends, however it ends, so "locked" means "a VMM
//! of this machine is alive" without trusting pid files or sockets. Its [`FileLock`]
//! is how a process here holds any lock file of anclav it may let go of while it runs.

use std::fs::{File, OpenOptions, TryLockError};
use std::io;
use std::path::Path;
use std::time::{Duration, Instant};

/// A checker holds a shared lock for an instant; a VMM taking its exclusive lock
/// tries again for this long before it believes another VMM holds it.
const PATIENCE: Duration = Duration::from_millis(200);
const RETRY: Duration = Duration::from_millis(5);

/// A lock (`flock`) on a file, held until this is dropped or the process ends.
///
/// Dropping it lets go of the lock itself before the file closes. Closing alone
/// is not enough: a program this process starts just then holds a copy of every
/// open file until it runs its own code (`O_CLOEXEC` closes them only then), and
/// the lock stays with that copy, so for that moment another holder would find
/// the lock taken by no one alive.
#[derive(Debug)]
#[must_use = "the lock is let go when this is dropped"]
pub struct FileLock(File);

impl FileLock {
    /// The exclusive lock on `file`; `None`, at once, while another holder keeps it.
    pub fn try_exclusive(file: File) -> io::Result<Option<Self>> {
        Self::try_with(file, File::try_lock)
    }

    /// A shared lock on `file`; `None`, at once, while an exclusive holder keeps it.
    pub fn try_shared(file: File) -> io::Result<Option<Self>> {
        Self::try_with(file, File::try_lock_shared)
    }

    /// Waits for, then holds, the exclusive lock on `file`.
    pub fn exclusive(file: File) -> io::Result<Self> {
        file.lock()?;
        Ok(Self(file))
    }

    fn try_with(file: File, take: fn(&File) -> Result<(), TryLockError>) -> io::Result<Option<Self>> {
        match take(&file) {
            Ok(()) => Ok(Some(Self(file))),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(e)) => Err(e),
        }
    }
}

impl Drop for FileLock {
    fn drop(&mut self) {
        // Fails only for a file that is not open, and closing it lets go anyway.
        let _ = self.0.unlock();
    }
}

/// Takes the exclusive lock on `path` (created if missing), trying again for a
/// moment, since a checker ([`is_held`]) may hold it shared just then. `None` when
/// another holder keeps it.
pub fn lock_for_life(path: &Path) -> io::Result<Option<FileLock>> {
    let start = Instant::now();
    loop {
        match try_lock(path)? {
            Some(held) => return Ok(Some(held)),
            None if start.elapsed() < PATIENCE => std::thread::sleep(RETRY),
            None => return Ok(None),
        }
    }
}

/// Takes the lock on `path` (created if missing). `None` when another holder has it.
pub fn try_lock(path: &Path) -> io::Result<Option<FileLock>> {
    let f = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path)?;
    FileLock::try_exclusive(f)
}

/// Takes the lock on an existing file (a disk) without creating or truncating it.
pub fn try_lock_existing(path: &Path) -> io::Result<Option<FileLock>> {
    FileLock::try_exclusive(File::open(path)?)
}

/// Whether a VMM holds the lock on `path` right now. Checks with a shared lock, so
/// two checkers never make each other (or a starting VMM) see "running".
pub fn is_held(path: &Path) -> io::Result<bool> {
    let f = match File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    };
    Ok(FileLock::try_shared(f)?.is_none())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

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
        let checker = FileLock::try_shared(File::open(&p).unwrap()).unwrap().unwrap();
        let release = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            drop(checker);
        });
        assert!(lock_for_life(&p).unwrap().is_some());
        release.join().unwrap();
        assert!(!is_held(&dir.path().join("missing")).unwrap());
    }

    /// Programs started all the while hold copies of the lock files of the
    /// moment until they run: a lock dropped (the VMM's, a checker's) is free
    /// at once all the same.
    #[test]
    fn a_dropped_lock_is_free_at_once_while_programs_start() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("vmm.lock");
        let stop = Arc::new(AtomicBool::new(false));
        let started = Arc::new(AtomicUsize::new(0));
        let spawner = {
            let (stop, started) = (Arc::clone(&stop), Arc::clone(&started));
            std::thread::spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    std::process::Command::new("/bin/sh")
                        .args(["-c", ":"])
                        .status()
                        .unwrap();
                    started.fetch_add(1, Ordering::Relaxed);
                }
            })
        };
        let mut busy = 0;
        while started.load(Ordering::Relaxed) < 300 {
            if is_held(&p).unwrap() {
                busy += 1;
            }
            match try_lock(&p).unwrap() {
                Some(held) => drop(held),
                None => busy += 1,
            }
        }
        stop.store(true, Ordering::Relaxed);
        spawner.join().unwrap();
        assert_eq!(busy, 0, "a dropped lock was still held");
    }

    #[test]
    fn two_checkers_see_a_free_machine_as_free() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("vmm.lock");
        std::fs::write(&p, b"").unwrap();
        let _other = FileLock::try_shared(File::open(&p).unwrap()).unwrap().unwrap();
        assert!(!is_held(&p).unwrap());
    }
}
