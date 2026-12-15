//! A machine nobody uses gives its memory back, and later stops.
//!
//! In use means: an ssh session is open, the browser runs or an install works
//! (the guest agent says when that changes as a whole), or a project's sync
//! moved files (the sync here says). Each such moment starts the idle time
//! again; one thread waits for the next deadline (memory back, then stop) and
//! is woken only by those moments and by a new policy, never on a tick.

use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use anclav_vmm_protocol::IdlePolicy;

/// Backoff before retrying a failed idle stop (e.g. guest agent disconnected).
const STOP_RETRY_BACKOFF: Duration = Duration::from_secs(5);

/// What the idle timer acts on.
pub trait OnIdle {
    /// Asks the guest to give the host back what it can of its memory.
    fn give_back_memory(&self);
    /// Stops the machine the orderly way, as the person's stop does.
    /// Returns `true` if stop was signalled, or `false` to retry after a backoff.
    fn stop(&self) -> bool;
}

#[derive(Debug)]
pub struct Idle {
    state: Mutex<State>,
    woken: Condvar,
}

#[derive(Debug)]
struct State {
    policy: IdlePolicy,
    /// The guest runs a session, the browser or an install.
    busy: bool,
    /// Counted from here; none before the machine is ready.
    since: Option<Instant>,
    /// The memory was given back in this idle stretch.
    gave_back: bool,
    stopped: bool,
}

/// What the timer does next, and when.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Next {
    Wait(Option<Duration>),
    GiveBack,
    Stop,
}

impl State {
    fn next(&self, now: Instant) -> Next {
        let Some(since) = self.since.filter(|_| !self.busy && !self.stopped) else {
            return Next::Wait(None);
        };
        let idle = now.saturating_duration_since(since);
        let due = |after_ms: Option<u64>| after_ms.map(|ms| Duration::from_millis(ms).saturating_sub(idle));
        if let Some(left) = due(self.policy.stop_after_ms) {
            if left.is_zero() {
                return Next::Stop;
            }
            if let Some(give) = due(self.policy.reclaim_after_ms).filter(|_| !self.gave_back) {
                return if give.is_zero() {
                    Next::GiveBack
                } else {
                    Next::Wait(Some(give.min(left)))
                };
            }
            return Next::Wait(Some(left));
        }
        match due(self.policy.reclaim_after_ms).filter(|_| !self.gave_back) {
            Some(give) if give.is_zero() => Next::GiveBack,
            give => Next::Wait(give),
        }
    }
}

impl Idle {
    pub fn new(policy: IdlePolicy) -> Self {
        Self {
            state: Mutex::new(State {
                policy,
                busy: false,
                since: None,
                gave_back: false,
                stopped: false,
            }),
            woken: Condvar::new(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn change(&self, f: impl FnOnce(&mut State)) {
        f(&mut self.lock());
        self.woken.notify_all();
    }

    /// The machine is ready: the idle time starts.
    pub fn ready(&self) {
        self.used();
    }

    /// Something was used just now (a sync moved files): the idle time starts again.
    pub fn used(&self) {
        self.change(|s| {
            s.since = Some(Instant::now());
            s.gave_back = false;
        });
    }

    /// The guest's sessions, browser and installs: whether any of them is on.
    pub fn guest_busy(&self, busy: bool) {
        self.change(|s| {
            s.busy = busy;
            if s.since.is_some() {
                s.since = Some(Instant::now());
                s.gave_back = false;
            }
        });
    }

    /// Times from now on with `policy`; the idle time so far counts.
    pub fn set_policy(&self, policy: IdlePolicy) {
        self.change(|s| s.policy = policy);
    }

    /// Waits for each deadline and acts on it; returns once it stopped the machine.
    pub fn run(&self, on: &impl OnIdle) {
        self.run_with_backoff(on, STOP_RETRY_BACKOFF);
    }

    fn run_with_backoff(&self, on: &impl OnIdle, retry_backoff: Duration) {
        let mut s = self.lock();
        loop {
            match s.next(Instant::now()) {
                Next::Wait(None) => s = self.woken.wait(s).unwrap_or_else(PoisonError::into_inner),
                Next::Wait(Some(d)) => {
                    s = self
                        .woken
                        .wait_timeout(s, d)
                        .unwrap_or_else(PoisonError::into_inner)
                        .0;
                }
                Next::GiveBack => {
                    s.gave_back = true;
                    drop(s);
                    on.give_back_memory();
                    s = self.lock();
                }
                Next::Stop => {
                    s.stopped = true;
                    drop(s);
                    if on.stop() {
                        return;
                    }
                    s = self.lock();
                    s.stopped = false;
                    s = self
                        .woken
                        .wait_timeout(s, retry_backoff)
                        .unwrap_or_else(PoisonError::into_inner)
                        .0;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc::{self, Sender};

    const SHORT: Duration = Duration::from_millis(60);

    struct Told(Mutex<Sender<&'static str>>);

    impl OnIdle for Told {
        fn give_back_memory(&self) {
            let _ = self.0.lock().unwrap().send("give back");
        }
        fn stop(&self) -> bool {
            let _ = self.0.lock().unwrap().send("stop");
            true
        }
    }

    fn policy(reclaim_ms: u64, stop_ms: u64) -> IdlePolicy {
        IdlePolicy {
            reclaim_after_ms: Some(reclaim_ms),
            stop_after_ms: Some(stop_ms),
        }
    }

    fn running(policy: IdlePolicy) -> (Arc<Idle>, mpsc::Receiver<&'static str>) {
        let idle = Arc::new(Idle::new(policy));
        let (tx, rx) = mpsc::channel();
        let i = Arc::clone(&idle);
        std::thread::spawn(move || i.run(&Told(Mutex::new(tx))));
        (idle, rx)
    }

    #[test]
    fn an_unused_machine_gives_memory_back_then_stops() {
        // The stop comes well after the give-back: a loaded test host that wakes the
        // thread late must not see both deadlines pass at once (then only the stop
        // is due, rightly).
        let (idle, rx) = running(policy(20, 1000));
        assert!(rx.recv_timeout(SHORT * 2).is_err(), "nothing before it is ready");
        let t = Instant::now();
        idle.ready();
        assert_eq!(rx.recv_timeout(SHORT * 10), Ok("give back"));
        assert_eq!(rx.recv_timeout(Duration::from_secs(3)), Ok("stop"));
        assert!(t.elapsed() >= Duration::from_millis(1000));
    }

    #[test]
    fn nothing_happens_while_the_guest_is_busy_and_the_time_starts_again_after() {
        let (idle, rx) = running(policy(500, 100));
        idle.ready();
        idle.guest_busy(true);
        assert!(rx.recv_timeout(SHORT * 4).is_err(), "busy: it does not stop");
        let t = Instant::now();
        idle.guest_busy(false);
        assert_eq!(rx.recv_timeout(SHORT * 10), Ok("stop"));
        assert!(
            t.elapsed() >= Duration::from_millis(100),
            "counted from the end of use"
        );
    }

    #[test]
    fn use_starts_the_time_again_and_no_policy_means_never() {
        let (idle, rx) = running(IdlePolicy::default());
        idle.ready();
        assert!(rx.recv_timeout(SHORT * 2).is_err());
        idle.used();
        let t = Instant::now();
        idle.set_policy(policy(1_000, 150));
        assert_eq!(rx.recv_timeout(SHORT * 10), Ok("stop"));
        assert!(t.elapsed() >= Duration::from_millis(140));
    }

    #[test]
    fn memory_is_given_back_once_per_idle_stretch() {
        let (idle, rx) = running(IdlePolicy {
            reclaim_after_ms: Some(20),
            stop_after_ms: None,
        });
        idle.ready();
        assert_eq!(rx.recv_timeout(SHORT * 10), Ok("give back"));
        assert!(rx.recv_timeout(SHORT * 2).is_err(), "once");
        idle.used();
        assert_eq!(rx.recv_timeout(SHORT * 10), Ok("give back"), "again after use");
    }

    #[test]
    fn failed_stop_clears_stopped_and_retries_after_backoff() {
        struct FlakyStop {
            attempts: AtomicUsize,
            tx: Mutex<Sender<usize>>,
        }
        impl OnIdle for FlakyStop {
            fn give_back_memory(&self) {}
            fn stop(&self) -> bool {
                let n = self.attempts.fetch_add(1, Ordering::Relaxed) + 1;
                let _ = self.tx.lock().unwrap().send(n);
                n >= 2
            }
        }

        let idle = Arc::new(Idle::new(IdlePolicy {
            reclaim_after_ms: None,
            stop_after_ms: Some(20),
        }));
        let (tx, rx) = mpsc::channel();
        let i = Arc::clone(&idle);
        let handle = std::thread::spawn(move || {
            i.run_with_backoff(
                &FlakyStop {
                    attempts: AtomicUsize::new(0),
                    tx: Mutex::new(tx),
                },
                Duration::from_millis(30),
            );
        });
        idle.ready();
        assert_eq!(rx.recv_timeout(SHORT * 10), Ok(1));
        assert_eq!(rx.recv_timeout(SHORT * 10), Ok(2));
        handle.join().unwrap();
    }
}
