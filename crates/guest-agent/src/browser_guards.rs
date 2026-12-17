//! Guards of a browser run's processes: each is ended and reaped when its
//! guard drops, so a failed start leaves nothing running.

use std::process::{Child, ChildStdout};

use crate::work::kill_group;

/// Owns the browser process group until the exit-watcher thread takes over; kills and
/// reaps the child on drop if any watcher thread spawn fails in `watch_run`.
pub(super) struct ChildGuard {
    pid: u32,
    child: Option<Child>,
}

impl ChildGuard {
    pub(super) fn new(pid: u32, child: Child) -> Self {
        Self {
            pid,
            child: Some(child),
        }
    }

    pub(super) fn take_stdout(&mut self) -> Option<ChildStdout> {
        self.child.as_mut().and_then(|c| c.stdout.take())
    }

    pub(super) fn into_inner(mut self) -> Option<Child> {
        self.child.take()
    }
}

impl Drop for ChildGuard {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            kill_group(self.pid);
            let _ = child.wait();
        }
    }
}

/// Owns the per-run X11 fit watcher child and cleanly terminates/reaps it on drop.
pub(super) struct FitGuard(pub(super) Option<Child>);

impl FitGuard {
    pub(super) fn pid(&self) -> Option<u32> {
        self.0.as_ref().map(Child::id)
    }

    pub(super) fn stop(&mut self) {
        if let Some(mut child) = self.0.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Drop for FitGuard {
    fn drop(&mut self) {
        self.stop();
    }
}
