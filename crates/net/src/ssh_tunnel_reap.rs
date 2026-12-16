//! Reaping an `SSH` exit tunnel left behind by a `VMM` that died with `SIGKILL`.
//!
//! A tunnel is ours only when its `ps` line is `ssh ... -D 127.0.0.1:...` and
//! names a work directory inside the same run directory as the PID file
//! (`<run_dir>/ssh-exit-*`), so a reused PID never hits another profile's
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
pub(super) const WORK_PREFIX: &str = "ssh-exit-";

/// Whether a `ps -o args=` line is our tunnel with its work directory in `run_dir`.
pub(super) fn is_ssh_tunnel_args(args: &str, run_dir: &Path) -> bool {
    let Some(program) = args.split_whitespace().next() else {
        return false;
    };
    let is_ssh = Path::new(program).file_name().is_some_and(|n| n == "ssh");
    let scope = format!("{}/{WORK_PREFIX}", run_dir.to_string_lossy().replace('%', "%%"));
    is_ssh && args.contains("-D 127.0.0.1:") && args.contains(&scope)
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

fn read_pid(pid_file: &Path) -> Option<u32> {
    let mut text = String::new();
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(pid_file)
        .ok()?;
    let _ = file.take(64).read_to_string(&mut text);
    text.lines().next()?.trim().parse::<u32>().ok().filter(|p| *p > 1)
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

/// Removes leftover `ssh-exit-*` work directories (never following symlinks).
fn remove_stale_work_dirs(run_dir: &Path) {
    let Ok(entries) = fs::read_dir(run_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if entry
            .file_name()
            .to_str()
            .is_some_and(|n| n.starts_with(WORK_PREFIX))
            && fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_dir())
        {
            let _ = fs::remove_dir_all(&path);
        }
    }
}

/// Reaps an orphaned `ssh` exit tunnel tracked by `pid_file` if and only if the
/// live PID still belongs to our `ssh -D 127.0.0.1:...` with its work directory
/// next to `pid_file`, then removes `pid_file` and stale `ssh-exit-*` directories.
///
/// Call only while no tunnel of this run directory is running.
pub fn reap_orphan_ssh_tunnel(pid_file: &Path) {
    let run_dir = pid_file.parent().unwrap_or_else(|| Path::new("."));
    if let Some(raw_pid) = read_pid(pid_file) {
        terminate(raw_pid, run_dir);
    }
    let _ = fs::remove_file(pid_file);
    remove_stale_work_dirs(run_dir);
}
