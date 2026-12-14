//! Whether anything in the machine is in use: an ssh session (its shell still
//! runs), the browser, an install. The host is told each time that changes as a
//! whole: it times how long the machine has been unused (to give memory back,
//! then to stop it), so nothing here keeps time or wakes on its own.
//!
//! A session is its login shell's process: the session shell asks the agent
//! for its keys (`session`), the agent takes the asker's pid from the socket
//! and waits for that process to end on a pidfd. The shell execs bash in the
//! same process, so the pid is the session's for its whole life.

use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex, PoisonError};

use rustix::event::{PollFd, PollFlags, poll};
use rustix::io::Errno;
use rustix::process::{PidfdFlags, pidfd_open};

/// A thread per open session only waits: a small stack is plenty.
const WAITER_STACK: usize = 64 * 1024;

/// Tells the host whether the machine is in use now.
pub type Report = Box<dyn Fn(bool) + Send + Sync>;

pub struct Activity {
    counts: Mutex<Counts>,
    report: Report,
}

#[derive(Debug, Default)]
struct Counts {
    sessions: u32,
    works: u32,
    browser: bool,
    busy: bool,
}

impl Counts {
    fn busy(&self) -> bool {
        self.sessions > 0 || self.works > 0 || self.browser
    }
}

/// An install or a removal under way; ends when dropped.
pub struct Work(Arc<Activity>);

impl Drop for Work {
    fn drop(&mut self) {
        self.0.change(|c| c.works = c.works.saturating_sub(1));
    }
}

impl Activity {
    pub fn new(report: Report) -> Arc<Self> {
        Arc::new(Self {
            counts: Mutex::new(Counts::default()),
            report,
        })
    }

    /// Changes the counts, and tells the host when the machine went from used to
    /// unused or back. Told under the lock, so two changes reach it in order.
    fn change(&self, f: impl FnOnce(&mut Counts)) {
        let mut c = self.counts.lock().unwrap_or_else(PoisonError::into_inner);
        f(&mut c);
        let busy = c.busy();
        if busy != c.busy {
            c.busy = busy;
            (self.report)(busy);
        }
    }

    pub fn browser(&self, running: bool) {
        self.change(|c| c.browser = running);
    }

    pub fn work(self: &Arc<Self>) -> Work {
        self.change(|c| c.works += 1);
        Work(Arc::clone(self))
    }

    /// The process at the other end of `asker` (a session's shell) is a session
    /// until it ends. One that cannot be followed is not counted.
    pub fn session(self: &Arc<Self>, asker: &UnixStream) {
        let Some(pidfd) = rustix::net::sockopt::socket_peercred(asker)
            .ok()
            .and_then(|cred| pidfd_open(cred.pid, PidfdFlags::empty()).ok())
        else {
            return;
        };
        self.follow(pidfd);
    }

    /// A session until the process behind `pidfd` ends.
    fn follow(self: &Arc<Self>, pidfd: OwnedFd) {
        self.change(|c| c.sessions += 1);
        let me = Arc::clone(self);
        let waiter = std::thread::Builder::new()
            .name("session".into())
            .stack_size(WAITER_STACK)
            .spawn(move || {
                wait_for_exit(&pidfd);
                me.change(|c| c.sessions = c.sessions.saturating_sub(1));
            });
        if waiter.is_err() {
            self.change(|c| c.sessions = c.sessions.saturating_sub(1));
        }
    }
}

/// Returns once the process behind `pidfd` has ended (its pidfd turns readable).
fn wait_for_exit(pidfd: &OwnedFd) {
    loop {
        let mut fds = [PollFd::new(pidfd, PollFlags::IN)];
        match poll(&mut fds, None) {
            Err(Errno::INTR) => {}
            _ => return,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;
    use std::sync::mpsc;
    use std::time::Duration;

    fn watched() -> (Arc<Activity>, mpsc::Receiver<bool>) {
        let (tx, rx) = mpsc::channel();
        let tx = Mutex::new(tx);
        let a = Activity::new(Box::new(move |busy| {
            let _ = tx.lock().unwrap().send(busy);
        }));
        (a, rx)
    }

    #[test]
    fn the_host_hears_only_when_use_starts_or_ends() {
        let (a, rx) = watched();
        a.browser(true);
        let w = a.work();
        a.browser(false);
        assert_eq!(rx.try_recv(), Ok(true));
        assert!(rx.try_recv().is_err(), "still in use: no word");
        drop(w);
        assert_eq!(rx.try_recv(), Ok(false));
    }

    #[test]
    fn a_session_lasts_as_long_as_its_process() {
        let (a, rx) = watched();
        // A child stands for the session's shell.
        let mut child = Command::new("sleep").arg("0.3").spawn().unwrap();
        let pidfd = pidfd_open(rustix::process::Pid::from_child(&child), PidfdFlags::empty()).unwrap();
        a.follow(pidfd);
        assert_eq!(rx.recv_timeout(Duration::from_secs(1)), Ok(true));
        child.wait().unwrap();
        assert_eq!(rx.recv_timeout(Duration::from_secs(2)), Ok(false));
    }
}
