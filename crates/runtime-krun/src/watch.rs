//! For a caller that follows many machines (the app): where each machine's
//! changes show, so it can wait for them in the kernel, and what the machine
//! last reported, read from its run directory without asking (and waking) its
//! VMM.

use std::fs;
use std::path::{Path, PathBuf};

use anclav_app::RuntimeStatus;
use anclav_domain::ProfileId;
use anclav_vmm_client::control;
use anclav_vmm_protocol::{
    ControlRequest, NET_LOG, NET_REFUSED_LOG, PID_FILE, STATUS_FILE, VmStatus, read_json, records_dir,
};

use crate::{KrunRuntime, Result, running, setting_up};

/// Where a machine's changes show, for a caller that waits for them (kqueue)
/// instead of asking every machine on a timer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MachineWatch {
    /// The run directory. Its entries change with every status change (the VMM
    /// replaces `status.json`, never writes it in place), a start, and a log
    /// that starts over.
    pub dir: PathBuf,
    /// The connection logs (connections, refusals), appended to while the
    /// machine runs.
    pub logs: Vec<PathBuf>,
    /// The VMM's process while the machine runs. Its end is the stop, which
    /// leaves no trace in the files (the guest powered off, or the process died).
    pub process: Option<u32>,
}

fn pid_in(dir: &Path) -> Option<u32> {
    fs::read_to_string(dir.join(PID_FILE))
        .ok()
        .and_then(|t| t.trim().parse().ok())
}

impl KrunRuntime {
    /// What to watch to hear of the machine's changes instead of asking for them.
    pub fn watch_points(&self, id: &ProfileId) -> MachineWatch {
        let dir = self.dir(id);
        let process = if self.alive(id).unwrap_or(false) {
            pid_in(&dir)
        } else {
            None
        };
        MachineWatch {
            logs: [NET_LOG, NET_REFUSED_LOG]
                .map(|log| records_dir(&dir).join(log))
                .into(),
            dir,
            process,
        }
    }

    /// The VMM mirrors every change of its status into `status.json` (replaced
    /// whole), so a live machine's file says what its control socket would. A
    /// status naming another process than `vmm.pid` was left by an earlier VMM:
    /// this one is still setting up.
    pub(crate) fn reported(&self, id: &ProfileId) -> Result<RuntimeStatus> {
        if !self.alive(id)? {
            return Ok(self.stopped_status(id));
        }
        let dir = self.dir(id);
        match read_json::<VmStatus>(&dir.join(STATUS_FILE)) {
            Ok(s) if pid_in(&dir) == Some(s.pid) => {
                // `pin_mismatch` holds public exit IPs and stays in VMM memory only;
                // fetch it from the control socket only while a pin mismatch is active.
                let s = if s.exit_why.as_deref() == Some("exitPinMismatch")
                    && let Ok(Some(live)) = control::request(&dir, &ControlRequest::Status)
                {
                    live
                } else {
                    s
                };
                Ok(running(s, &dir))
            }
            _ => Ok(setting_up(&dir)),
        }
    }
}
