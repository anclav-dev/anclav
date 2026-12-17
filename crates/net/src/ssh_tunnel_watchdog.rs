//! Takes the tunnel's `ssh` (and its `ssh-agent`) down with the process that
//! started it (ADR 0035). When the guest powers itself off, libkrun ends the VMM
//! without running its destructors; a tiny shell per process waits on a pipe only
//! the VMM holds the other end of, and when that end closes (the VMM is gone, or
//! the tunnel let go of the process) it stops it if that PID is still ours: `ssh
//! -D <socket>`, `ssh-agent -a <socket>`.

use std::ffi::OsStr;
use std::io;
use std::process::{Child, Stdio};

use super::ops::clean_command;

/// `$1`: the PID; `$2`: what its command line must hold to be ours.
const WATCH: &str = r#"read -r _; ps -ww -p "$1" -o args= | grep -qF -- "$2" && kill -TERM "$1"; exit 0"#;

#[derive(Debug)]
pub(super) struct Watchdog {
    child: Child,
}

impl Watchdog {
    /// Watches `pid`, whose command line holds `marker` (`-D <socket>`, `-a <socket>`).
    pub(super) fn start(pid: u32, marker: &str) -> io::Result<Self> {
        let child = clean_command(OsStr::new("sh"))
            .arg("-c")
            .arg(WATCH)
            .arg("anclav-tunnel-watch")
            .arg(pid.to_string())
            .arg(marker)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        Ok(Self { child })
    }

    /// Closes the pipe, as the end of the VMM does: the watchdog stops its process
    /// if that is still running, and ends.
    pub(super) fn sever(&mut self) {
        drop(self.child.stdin.take());
    }
}

impl Drop for Watchdog {
    fn drop(&mut self) {
        drop(self.child.stdin.take());
        let _ = self.child.wait();
    }
}
