use std::fs;
use std::os::unix::process::ExitStatusExt;
use std::process::Command;

use anclav_vmm_protocol::PID_FILE;

use super::*;

#[test]
fn the_lock_holders_are_read_from_proc_locks_by_inode() {
    let locks = "1: FLOCK  ADVISORY  WRITE 4242 00:2a:123456 0 EOF\n\
                 1: -> FLOCK  ADVISORY  WRITE 99 00:2a:123456 0 EOF\n\
                 2: POSIX  ADVISORY  WRITE 777 08:01:9 0 EOF\n\
                 3: FLOCK  ADVISORY  WRITE 5151 00:31:123456 0 EOF\n\
                 4: FLOCK  ADVISORY  READ  6262 00:2a:123456 0 EOF\n";
    let raw =
        |pids: Vec<rustix::process::Pid>| pids.iter().map(|p| p.as_raw_nonzero().get()).collect::<Vec<_>>();
    assert_eq!(
        raw(flock_holders(locks, 123_456)),
        vec![4242, 5151],
        "every device (btrfs names the superblock's, not stat's); not one waiting"
    );
    assert!(flock_holders(locks, 9).is_empty(), "a POSIX lock is not ours");
    let me = format!(
        "1: FLOCK  ADVISORY  WRITE {} 00:2a:777 0 EOF\n",
        std::process::id()
    );
    assert!(flock_holders(&me, 777).is_empty(), "never this process");
    assert!(flock_holders(locks, 1).is_empty());
}

/// On btrfs `/proc/locks` and `stat` disagree on the device: the VMM is found
/// all the same, by the inode and the file it has open.
#[cfg(target_os = "linux")]
#[test]
fn the_vmm_is_found_when_proc_locks_names_another_device() {
    let dir = tempfile::tempdir().unwrap();
    let (mut vmm, _lock) = fake_vmm(dir.path());
    let other_device = || -> std::io::Result<String> {
        let text = fs::read_to_string("/proc/locks")?;
        Ok(text
            .lines()
            .map(|line| {
                let mut f: Vec<String> = line.split_whitespace().map(str::to_owned).collect();
                if let Some(id) = f.get_mut(5) {
                    let ino = id.rsplit(':').next().unwrap_or("0").to_owned();
                    *id = format!("ff:7f:{ino}");
                }
                f.join(" ")
            })
            .collect::<Vec<_>>()
            .join("\n"))
    };
    imp::kill_reading(dir.path(), other_device).unwrap();
    assert_eq!(vmm.wait().unwrap().signal(), Some(9));
}

#[test]
fn the_vmm_holding_the_machine_is_killed() {
    let dir = tempfile::tempdir().unwrap();
    let (mut vmm, _lock) = fake_vmm(dir.path());
    fs::write(dir.path().join(PID_FILE), vmm.id().to_string()).unwrap();
    kill_vmm(dir.path()).unwrap();
    assert_eq!(vmm.wait().unwrap().signal(), Some(9));
}

#[test]
fn a_vmm_that_already_ended_is_no_error() {
    let dir = tempfile::tempdir().unwrap();
    let mut gone = Command::new("true").spawn().unwrap();
    fs::write(dir.path().join(PID_FILE), gone.id().to_string()).unwrap();
    gone.wait().unwrap();
    kill_vmm(dir.path()).unwrap();
}

/// macOS goes by the pid file: a process that started after it was written (the
/// VMM that wrote it died, its pid went to another) is never signalled.
#[cfg(not(target_os = "linux"))]
#[test]
fn a_process_started_after_the_pid_file_was_written_is_never_killed() {
    use std::time::{Duration, SystemTime};
    let dir = tempfile::tempdir().unwrap();
    let pid_file = dir.path().join(PID_FILE);
    let mut later = Command::new("sleep").arg("30").spawn().unwrap();
    fs::write(&pid_file, later.id().to_string()).unwrap();
    let long_ago = SystemTime::now() - Duration::from_secs(60);
    fs::File::options()
        .write(true)
        .open(&pid_file)
        .unwrap()
        .set_modified(long_ago)
        .unwrap();
    assert!(kill_vmm(dir.path()).is_err());
    assert!(later.try_wait().unwrap().is_none(), "the unrelated process lives");
    later.kill().unwrap();
    later.wait().unwrap();
}

/// Linux goes by the lock: a pid file naming another live process is not read at all.
#[cfg(target_os = "linux")]
#[test]
fn only_the_lock_holder_is_ever_signalled() {
    let dir = tempfile::tempdir().unwrap();
    let mut other = Command::new("sleep").arg("30").spawn().unwrap();
    fs::write(dir.path().join(PID_FILE), other.id().to_string()).unwrap();
    kill_vmm(dir.path()).unwrap();
    assert!(
        other.try_wait().unwrap().is_none(),
        "no lock holder, nothing signalled"
    );
    other.kill().unwrap();
    other.wait().unwrap();
}
