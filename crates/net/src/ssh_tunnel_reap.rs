//! Reaping an `SSH` exit tunnel left behind by a `VMM` that died with `SIGKILL`.
//!
//! A tunnel is ours only when its `ps` line is `ssh ... -D <run_dir>/s-*`
//! (or legacy `ssh-exit-*`), its socket in a work directory inside the same run
//! directory as the PID file, so a reused PID never hits another profile's
//! tunnel or the person's own `ssh -D`.

use std::ffi::OsStr;
use std::fs::{self, OpenOptions};
use std::io::Read as _;
use std::os::unix::fs::OpenOptionsExt as _;
use std::path::Path;
use std::process::Stdio;
use std::time::{Duration, Instant};

use rustix::process::{Pid, Signal, kill_process, test_kill_process};

use super::ops::clean_command;

const STOP_GRACE: Duration = Duration::from_millis(500);
const STOP_POLL: Duration = Duration::from_millis(25);
pub(super) const WORK_PREFIX: &str = "s-";
const LEGACY_WORK_PREFIX: &str = "ssh-exit-";

/// Whether a `ps -o args=` line is our tunnel's `ssh` (`-D <socket>`) or its
/// `ssh-agent` (`-a <socket>`), its socket in a work directory in `run_dir`.
pub(super) fn is_ssh_tunnel_args(args: &str, run_dir: &Path) -> bool {
    let Some(program) = args.split_whitespace().next() else {
        return false;
    };
    let matches_prefix = |flag: &str| {
        [WORK_PREFIX, LEGACY_WORK_PREFIX]
            .iter()
            .any(|prefix| args.contains(&format!("{flag} {}/{prefix}", run_dir.to_string_lossy())))
    };
    match Path::new(program).file_name().and_then(|n| n.to_str()) {
        Some("ssh") => matches_prefix("-D"),
        Some("ssh-agent") => matches_prefix("-a"),
        _ => false,
    }
}

pub(super) fn is_ssh_tunnel_process(raw_pid: u32, run_dir: &Path) -> bool {
    let Ok(out) = clean_command(OsStr::new("ps"))
        .args(["-ww", "-p", &raw_pid.to_string(), "-o", "args="])
        .stdin(Stdio::null())
        .output()
    else {
        return false;
    };
    out.status.success() && is_ssh_tunnel_args(&String::from_utf8_lossy(&out.stdout), run_dir)
}

/// The PIDs in `pid_file`: `ssh`'s, and its agent's while it starts.
fn read_pids(pid_file: &Path) -> Vec<u32> {
    let mut text = String::new();
    let Ok(file) = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(pid_file)
    else {
        return Vec::new();
    };
    let _ = file.take(64).read_to_string(&mut text);
    text.lines()
        .take(3)
        .filter_map(|l| l.trim().parse::<u32>().ok().filter(|p| *p > 1))
        .collect()
}

fn terminate(raw_pid: u32, run_dir: &Path) {
    let Some(pid) = i32::try_from(raw_pid).ok().and_then(Pid::from_raw) else {
        return;
    };
    if !is_ssh_tunnel_process(raw_pid, run_dir) {
        return;
    }
    let _ = kill_process(pid, Signal::TERM);
    let deadline = Instant::now() + STOP_GRACE;
    while Instant::now() < deadline {
        if test_kill_process(pid).is_err() || !is_ssh_tunnel_process(raw_pid, run_dir) {
            return;
        }
        std::thread::sleep(STOP_POLL);
    }
    if test_kill_process(pid).is_ok() && is_ssh_tunnel_process(raw_pid, run_dir) {
        let _ = kill_process(pid, Signal::KILL);
    }
}

/// Removes leftover `s-*` (and legacy `ssh-exit-*`) work directories (never following symlinks).
fn remove_stale_work_dirs(run_dir: &Path) {
    let Ok(entries) = fs::read_dir(run_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if entry
            .file_name()
            .to_str()
            .is_some_and(|n| n.starts_with(WORK_PREFIX) || n.starts_with(LEGACY_WORK_PREFIX))
            && fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_dir())
        {
            let _ = fs::remove_dir_all(&path);
        }
    }
}

/// Reaps an orphaned `ssh` exit tunnel (and the agent of a start in progress)
/// tracked by `pid_file` if and only if each live PID still belongs to our
/// `ssh -D <run_dir>/ssh-exit-*` or `ssh-agent -a <run_dir>/ssh-exit-*` next to
/// `pid_file`, then removes `pid_file` and stale `ssh-exit-*` directories.
///
/// Call only while no tunnel of this run directory is running.
pub fn reap_orphan_ssh_tunnel(pid_file: &Path) {
    let run_dir = pid_file.parent().unwrap_or_else(|| Path::new("."));
    for raw_pid in read_pids(pid_file) {
        terminate(raw_pid, run_dir);
    }
    let _ = fs::remove_file(pid_file);
    remove_stale_work_dirs(run_dir);
}
