//! Ending a machine's VMM by force without ever signalling another process.
//!
//! On Linux the VMM is found by the lock it holds on its run folder for its whole
//! life: the kernel names the holder of each `flock` in `/proc/locks`, and the
//! holder must have that very file open. It is pinned with a pidfd and checked
//! again before the signal, so no other process can be hit and no clock is
//! compared.
//!
//! macOS has neither. There the pid file names the VMM that wrote it; once that
//! VMM died its pid may belong to any later process, so a process that started
//! after the file was written is never signalled (both times are the wall clock
//! as it was then, so a later clock step changes neither). The window left is the
//! microseconds between that check and the signal.
//!
//! A VMM that ended meanwhile (it was asked to stop and was just slow) is no
//! error: the caller then sees it stopped.

use std::path::Path;

use crate::Result;

/// Sends SIGKILL to the VMM of the run folder `dir`, if it still runs.
pub(crate) fn kill_vmm(dir: &Path) -> Result<()> {
    imp::kill(dir)
}

#[cfg(target_os = "linux")]
mod imp {
    use std::path::Path;

    use anclav_vmm_protocol::LOCK_FILE;
    use rustix::fs::Stat;
    use rustix::io::Errno;
    use rustix::process::{Pid, PidfdFlags, Signal, pidfd_open, pidfd_send_signal};

    use crate::Result;

    pub(super) fn kill(dir: &Path) -> Result<()> {
        kill_reading(dir, || std::fs::read_to_string("/proc/locks"))
    }

    /// [`kill`] with `/proc/locks` as `locks` reads it.
    pub(super) fn kill_reading(dir: &Path, locks: impl Fn() -> std::io::Result<String>) -> Result<()> {
        let lock = dir.join(LOCK_FILE);
        let Ok(file) = rustix::fs::stat(&lock) else {
            return Ok(());
        };
        // `/proc/locks` names a file by its file system's device, which is not
        // always the one `stat` gives (btrfs gives each subvolume its own): the
        // holders of a lock on this inode number are candidates, and the VMM is
        // the one that has this very file open.
        for pid in super::flock_holders(&locks()?, file.st_ino) {
            let process = match pidfd_open(pid, PidfdFlags::empty()) {
                Err(Errno::SRCH) => continue,
                other => other?,
            };
            // Pinned now: while it lives, `/proc/<pid>` is this process.
            if !has_open(pid, &file) || !super::flock_holders(&locks()?, file.st_ino).contains(&pid) {
                continue;
            }
            return match pidfd_send_signal(&process, Signal::KILL) {
                Err(Errno::SRCH) => Ok(()),
                other => Ok(other?),
            };
        }
        Ok(())
    }

    /// Whether process `pid` has the file `file` open.
    fn has_open(pid: Pid, file: &Stat) -> bool {
        let fds = format!("/proc/{}/fd", pid.as_raw_nonzero());
        std::fs::read_dir(&fds).into_iter().flatten().flatten().any(|fd| {
            rustix::fs::stat(fd.path()).is_ok_and(|s| s.st_dev == file.st_dev && s.st_ino == file.st_ino)
        })
    }
}

#[cfg(not(target_os = "linux"))]
mod imp {
    use std::fs::File;
    use std::io::Read;
    use std::path::Path;
    use std::time::SystemTime;

    use anclav_vmm_protocol::PID_FILE;
    use rustix::process::{Pid, Signal};

    use crate::{Result, process_usage};

    /// A pid file holds a number and a newline at most.
    const PID_FILE_MAX: u64 = 32;

    pub(super) fn kill(dir: &Path) -> Result<()> {
        let (pid, written) = read_pid_file(&dir.join(PID_FILE))?;
        let raw = u32::try_from(pid.as_raw_nonzero().get()).map_err(|_| "not a process id")?;
        let Some(started) = process_usage(raw).and_then(|u| u.started) else {
            return Ok(());
        };
        if started > written {
            return Err("the pid file is stale: its process started after it was written".into());
        }
        match rustix::process::kill_process(pid, Signal::KILL) {
            Err(rustix::io::Errno::SRCH) => Ok(()),
            other => Ok(other?),
        }
    }

    /// The pid in `pid_file` and when it was written, read from one open file.
    fn read_pid_file(pid_file: &Path) -> Result<(Pid, SystemTime)> {
        let file = File::open(pid_file)?;
        let written = file.metadata()?.modified()?;
        let mut text = String::new();
        file.take(PID_FILE_MAX).read_to_string(&mut text)?;
        let pid = text
            .trim()
            .parse::<i32>()
            .ok()
            .and_then(Pid::from_raw)
            .ok_or("the pid file holds no process id")?;
        Ok((pid, written))
    }
}

/// The holders of an exclusive `flock` on a file of inode `ino`, on any device,
/// in `/proc/locks` text (`1: FLOCK  ADVISORY  WRITE 1234 08:01:5678 0 EOF`;
/// waiting locks marked `->`), never this process. Only the VMM holds the lock
/// exclusively; a `READ` holder only looks whether a machine runs (the app
/// itself among them).
#[cfg(any(target_os = "linux", test))]
fn flock_holders(locks: &str, ino: u64) -> Vec<rustix::process::Pid> {
    locks
        .lines()
        .filter_map(|line| {
            let fields: Vec<&str> = line.split_whitespace().collect();
            if fields.get(1) != Some(&"FLOCK") || fields.get(3) != Some(&"WRITE") {
                return None;
            }
            let inode: u64 = fields.get(5)?.rsplit(':').next()?.parse().ok()?;
            (inode == ino)
                .then(|| fields[4].parse().ok().and_then(rustix::process::Pid::from_raw))
                .flatten()
        })
        .filter(|pid| u32::try_from(pid.as_raw_nonzero().get()).ok() != Some(std::process::id()))
        .collect()
}

/// A stand-in VMM for tests: `sleep` holding the run folder's lock as the real one
/// does (on Linux in its own process, so the test runner is never the holder;
/// elsewhere the returned lock holds it until dropped).
#[cfg(test)]
pub(crate) fn fake_vmm(dir: &Path) -> (std::process::Child, Option<anclav_vmm_protocol::lock::FileLock>) {
    use std::process::Command;

    use anclav_vmm_protocol::{LOCK_FILE, lock};
    let lock_path = dir.join(LOCK_FILE);
    if cfg!(target_os = "linux") {
        let child = Command::new("flock")
            .arg("-o")
            .arg(&lock_path)
            .args(["sleep", "60"])
            .spawn()
            .unwrap();
        while !lock::is_held(&lock_path).unwrap() {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        (child, None)
    } else {
        let child = Command::new("sleep").arg("60").spawn().unwrap();
        (child, lock::lock_for_life(&lock_path).unwrap())
    }
}

#[cfg(test)]
#[path = "vmm_kill_tests.rs"]
mod tests;
