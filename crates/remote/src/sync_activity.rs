//! Project sync as use of a machine on a server. Its sync runs here, so the
//! server's VMM never sees the files move (its probe counts the exit, forwarded
//! ports, the CPU and ssh): each project's sync tells it, as the local VMM's
//! own sync does, or a machine being worked on through its projects would be
//! stopped as unused.

use std::cell::Cell;
use std::path::Path;
use std::time::{Duration, Instant};

use anclav_domain::{IdleReason, ProfileId};
use anclav_vmm_client::machine::Machine;

/// At most one word to the server per project this often: each goes over ssh,
/// and the VMM's idle window is far longer.
pub(super) const TOUCH_COOLDOWN: Duration = Duration::from_secs(30);

/// One project's sync run: files moved since the last report, and when the
/// server was last told.
pub(super) struct SyncActivity {
    made: Cell<u64>,
    told: Cell<Option<Instant>>,
    cooldown: Duration,
}

impl SyncActivity {
    pub(super) fn new(cooldown: Duration) -> Self {
        Self {
            made: Cell::new(0),
            told: Cell::new(None),
            cooldown,
        }
    }

    /// Whether a report of `made` files moved so far should tell the server:
    /// files moved since the last report and the server was not told lately.
    pub(super) fn moved(&self, made: u64, now: Instant) -> bool {
        if made <= self.made.replace(made) {
            return false;
        }
        if self
            .told
            .get()
            .is_some_and(|at| now.saturating_duration_since(at) < self.cooldown)
        {
            return false;
        }
        self.told.set(Some(now));
        true
    }
}

/// Tells the machine whose control socket is forwarded into `dir` that its
/// projects moved files. A machine that is not reachable now misses one word.
pub(super) fn touch(dir: &Path, id: &ProfileId) {
    let machine = Machine {
        id,
        dir: dir.to_path_buf(),
    };
    let _ = machine.touch_activity(IdleReason::Sync);
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test fails by panicking")]

    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::UnixListener;

    use anclav_vmm_protocol::{CONTROL_SOCKET, ControlRequest, ControlResponse};

    use super::*;

    #[test]
    fn only_a_report_that_moved_files_tells_the_server_at_most_once_per_cooldown() {
        let activity = SyncActivity::new(TOUCH_COOLDOWN);
        let t = Instant::now();
        assert!(!activity.moved(0, t), "nothing moved yet");
        assert!(activity.moved(3, t));
        assert!(!activity.moved(3, t + Duration::from_secs(60)), "unchanged");
        assert!(!activity.moved(5, t + Duration::from_secs(10)), "told lately");
        assert!(activity.moved(6, t + TOUCH_COOLDOWN + Duration::from_secs(1)));
    }

    #[test]
    fn a_touch_reaches_the_forwarded_control_socket_as_sync_activity() {
        let dir = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
        let control = UnixListener::bind(dir.path().join(CONTROL_SOCKET)).unwrap();
        let heard = std::thread::spawn(move || {
            let (c, _) = control.accept().unwrap();
            let mut line = String::new();
            BufReader::new(c.try_clone().unwrap())
                .read_line(&mut line)
                .unwrap();
            let mut out = serde_json::to_vec(&ControlResponse::Ok).unwrap();
            out.push(b'\n');
            (&c).write_all(&out).unwrap();
            serde_json::from_str::<ControlRequest>(&line).unwrap()
        });
        touch(dir.path(), &ProfileId::try_from("work").unwrap());
        assert!(matches!(
            heard.join().unwrap(),
            ControlRequest::TouchActivity {
                reason: IdleReason::Sync
            }
        ));
    }
}
