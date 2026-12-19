//! Which cage this computer can give a run of its tools ([ADR 0037] point 6):
//! macOS's Seatbelt, Linux's bubblewrap, or none. With none, only «ask every
//! time» is offered. Cheap enough to ask when the section opens; the caller
//! keeps the answer (the computer does not change while the app runs).
//!
//! [ADR 0037]: ../../docs/adr/0037-computer-tools.md

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::bwrap::{probe_args, system_layout};
use crate::runner::DEFAULT_SANDBOX_EXEC;

/// Where bubblewrap is looked for: fixed system places only, never `PATH`
/// (a folder there may be the person's or anyone's).
pub const BWRAP_PATHS: &[&str] = &["/usr/bin/bwrap", "/bin/bwrap"];
/// What the probe runs inside the cage.
const PROBE_PROGRAM: &str = "/usr/bin/true";
/// How long the probe may take before it counts as failed.
const PROBE_DEADLINE: Duration = Duration::from_secs(5);
const PROBE_POLL: Duration = Duration::from_millis(10);
/// Any execute bit.
const EXEC_BITS: u32 = 0o111;

/// The cage a run of the computer's tools gets here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Cage {
    /// macOS `sandbox-exec`.
    Seatbelt,
    /// Linux bubblewrap, with Landlock where the kernel has it.
    Bubblewrap,
    /// No cage on this computer.
    None,
}

/// The cage this computer can give: on macOS whether `sandbox-exec` is there;
/// on Linux whether bubblewrap is at a fixed place AND can really make the
/// namespaces a run needs (a user namespace included: one tiny probe run).
pub fn detect_cage() -> Cage {
    if cfg!(target_os = "macos") {
        if Path::new(DEFAULT_SANDBOX_EXEC).is_file() {
            Cage::Seatbelt
        } else {
            Cage::None
        }
    } else if cfg!(target_os = "linux") && find_bwrap().is_some_and(|bwrap| bwrap_works(&bwrap)) {
        Cage::Bubblewrap
    } else {
        Cage::None
    }
}

/// Bubblewrap at one of [`BWRAP_PATHS`], if any.
pub fn find_bwrap() -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    BWRAP_PATHS.iter().map(PathBuf::from).find(|path| {
        std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & EXEC_BITS != 0)
    })
}

/// Whether `bwrap` runs [`PROBE_PROGRAM`] in fresh namespaces within [`PROBE_DEADLINE`].
fn bwrap_works(bwrap: &Path) -> bool {
    let Ok(args) = probe_args(&system_layout(), Path::new(PROBE_PROGRAM)) else {
        return false;
    };
    let spawned = Command::new(bwrap)
        .args(args)
        .env_clear()
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut probe) = spawned else {
        return false;
    };
    let until = Instant::now() + PROBE_DEADLINE;
    loop {
        match probe.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) if Instant::now() < until => thread::sleep(PROBE_POLL),
            _ => {
                let _ = probe.kill();
                let _ = probe.wait();
                return false;
            }
        }
    }
}

#[cfg(test)]
#[path = "cage_tests.rs"]
mod tests;
