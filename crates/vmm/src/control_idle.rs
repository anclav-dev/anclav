//! Idle timer adapter (`Unused`) and idle control-request handler for `anclav-vmm`.

use std::fs::File;
use std::sync::Arc;
use std::time::Duration;

use anclav_domain::IdleStatus;
use anclav_guest_protocol::BrowserCommand;
use anclav_vmm_protocol::{ControlRequest, ControlResponse};

use crate::idle::OnIdle;

use super::{Machine, SNOOZE_MAX_MS, SNOOZE_MIN_MS, err, stop_machine};

/// The machine as the idle timer acts on it.
#[derive(Debug)]
pub struct Unused {
    pub machine: Machine,
    pub shutdown: Option<Arc<File>>,
}

impl OnIdle for Unused {
    fn give_back_memory(&self) {
        // Counted for the app's events list, which says it as one quiet line.
        if self.machine.link.reclaim() {
            self.machine.board.count_given_back();
        }
    }

    fn sleep_browser(&self, unused: Duration) {
        // Closed for going unused only when it was asked to close; the guest's
        // «stopped» keeps the reason.
        if self.machine.link.browser(BrowserCommand::Close) {
            self.machine.board.set_browser_asleep(unused);
        }
    }

    fn stop(&self) -> bool {
        match stop_machine(&self.machine, self.shutdown.as_deref(), true) {
            Ok(()) => true,
            Err(e) => {
                crate::diag::diag!("stop an unused machine: {e}");
                false
            }
        }
    }

    fn status_changed(&self, status: Option<IdleStatus>) {
        self.machine.board.set_idle(status);
    }

    fn activity_changed(&self, active: bool) {
        self.machine.book.busy(active);
    }

    fn host_slept(&self) {
        self.machine.link.set_clock();
    }
}

pub(super) fn handle_idle(machine: &Machine, req: &ControlRequest) -> ControlResponse {
    let status = |m: &Machine| {
        m.board.set_idle(m.idle.status());
        ControlResponse::Status {
            status: m.board.get(),
        }
    };
    match *req {
        ControlRequest::Idle { policy } => {
            machine.idle.set_policy(policy);
            status(machine)
        }
        ControlRequest::TouchActivity { reason } => {
            machine.idle.touch(reason);
            ControlResponse::Ok
        }
        ControlRequest::BrowserViewer { active } => {
            machine.idle.set_browser_viewer(active);
            ControlResponse::Ok
        }
        ControlRequest::Snooze { duration_ms } => {
            machine.idle.snooze(Duration::from_millis(
                duration_ms.clamp(SNOOZE_MIN_MS, SNOOZE_MAX_MS),
            ));
            status(machine)
        }
        _ => err("not an idle request"),
    }
}
