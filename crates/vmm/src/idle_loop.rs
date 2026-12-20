//! Background idle monitor loop, probe tick, and deterministic test steppers.

#[cfg(test)]
use std::sync::Arc;
use std::sync::PoisonError;
use std::time::{Duration, Instant};

use anclav_domain::IdleStatus;
#[cfg(test)]
use anclav_vmm_protocol::IdlePolicy;

use crate::activity_probe::{ActivityProbe, CpuClock, PROBE_INTERVAL};
#[cfg(test)]
use crate::activity_probe::{ProbeOutcome, ProcessCpuClock};

#[cfg(test)]
use super::Clock;
use super::state::{Lifecycle, Next, StopPhase, min_opt};
use super::{Idle, OnIdle};

/// Backoff before retrying a failed idle stop (e.g. guest agent disconnected).
const STOP_RETRY_BACKOFF: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tick {
    Wait { dur: Option<Duration>, rev: u64 },
    GaveBack,
    SleptBrowser,
    Stopped,
    RetryStop,
}

fn emit_updates(on: &impl OnIdle, status: Option<IdleStatus>, activity_changed: bool, active: bool) {
    on.status_changed(status);
    if activity_changed {
        on.activity_changed(active);
    }
}

impl Idle {
    /// Runs the idle monitor and integrated 15-second probes until the machine stops.
    pub fn run_with_probe(&self, on: &impl OnIdle, mut probe: Option<ActivityProbe>) {
        self.run_loop(on, &mut probe, STOP_RETRY_BACKOFF);
    }

    pub(super) fn run_loop(
        &self,
        on: &impl OnIdle,
        probe: &mut Option<ActivityProbe>,
        retry_backoff: Duration,
    ) {
        let mut next_probe = None;
        let mut seen_sleep_gen = 0u64;
        loop {
            match self.tick(on, probe, &mut next_probe, &mut seen_sleep_gen) {
                Tick::Stopped => return,
                Tick::GaveBack | Tick::SleptBrowser => {}
                Tick::RetryStop => {
                    let deadline = Instant::now() + retry_backoff;
                    let mut s = self.lock();
                    while s.lifecycle != Lifecycle::Stopped {
                        if s.lifecycle == Lifecycle::Running && s.grace_end.is_none() {
                            break;
                        }
                        let left = deadline.saturating_duration_since(Instant::now());
                        if left.is_zero() {
                            break;
                        }
                        s = self
                            .woken
                            .wait_timeout(s, left)
                            .unwrap_or_else(PoisonError::into_inner)
                            .0;
                    }
                    if s.lifecycle == Lifecycle::Stopped {
                        return;
                    }
                }
                Tick::Wait { dur, rev } => {
                    let s = self.lock();
                    if s.rev != rev {
                        continue;
                    }
                    match dur {
                        None => drop(self.woken.wait(s)),
                        Some(d) if d.is_zero() => {}
                        Some(d) => drop(self.woken.wait_timeout(s, d)),
                    }
                }
            }
        }
    }

    fn tick<C: CpuClock>(
        &self,
        on: &impl OnIdle,
        probe: &mut Option<ActivityProbe<C>>,
        next_probe: &mut Option<Instant>,
        seen_sleep_gen: &mut u64,
    ) -> Tick {
        let (mono, wall) = (self.clock.now_mono(), self.clock.now_wall());
        let mut s = self.lock();
        s.advance_time(mono, wall, self.grace_duration);
        let slept = s.sleep_gen != *seen_sleep_gen;
        if slept {
            *seen_sleep_gen = s.sleep_gen;
            drop(s);
            on.host_slept();
            s = self.lock();
        }
        if s.lifecycle == Lifecycle::Running
            && let Some(p) = probe.as_mut()
        {
            if slept {
                p.reset(mono);
                *next_probe = Some(mono + PROBE_INTERVAL);
            } else {
                match *next_probe {
                    None => {
                        p.reset(mono);
                        *next_probe = Some(mono + PROBE_INTERVAL);
                    }
                    Some(due) if mono >= due => {
                        s.apply_probe(p.sample(mono));
                        *next_probe = Some(mono + PROBE_INTERVAL);
                    }
                    Some(_) => {}
                }
            }
        }
        let (next, status, active) = s.evaluate(mono, wall, self.grace_duration);
        let activity_changed = active != s.reported_active;
        s.reported_active = active;
        match next {
            Next::Wait(d) => {
                let dur = if s.lifecycle == Lifecycle::Running {
                    min_opt(d, next_probe.map(|due| due.saturating_duration_since(mono)))
                } else {
                    d
                };
                let rev = s.rev;
                drop(s);
                emit_updates(on, status, activity_changed, active);
                Tick::Wait { dur, rev }
            }
            Next::GiveBack => {
                s.gave_back = true;
                drop(s);
                emit_updates(on, status, activity_changed, active);
                on.give_back_memory();
                Tick::GaveBack
            }
            Next::SleepBrowser => {
                s.browser_slept = true;
                let unused = s.browser_idle_elapsed;
                drop(s);
                emit_updates(on, status, activity_changed, active);
                on.sleep_browser(unused);
                Tick::SleptBrowser
            }
            Next::Stopped => {
                drop(s);
                emit_updates(on, status, activity_changed, active);
                Tick::Stopped
            }
            Next::Stop => {
                s.lifecycle = Lifecycle::Stopping;
                drop(s);
                emit_updates(on, status, activity_changed, active);
                let stopped = on.stop();
                let phase = self.stop_gate.lock().unwrap_or_else(PoisonError::into_inner);
                if stopped || *phase == StopPhase::PoweredOff {
                    self.lock().lifecycle = Lifecycle::Stopped;
                    drop(phase);
                    Tick::Stopped
                } else {
                    if *phase == StopPhase::None {
                        self.lock().lifecycle = Lifecycle::Running;
                    }
                    drop(phase);
                    Tick::RetryStop
                }
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn step(&self, on: &impl OnIdle) -> bool {
        let mut no_probe: Option<ActivityProbe<ProcessCpuClock>> = None;
        let mut seen = 0;
        matches!(self.tick(on, &mut no_probe, &mut None, &mut seen), Tick::Stopped)
    }

    #[cfg(test)]
    pub(crate) fn step_with_probe<C: CpuClock>(
        &self,
        on: &impl OnIdle,
        probe: &mut Option<ActivityProbe<C>>,
        next_probe: &mut Option<Instant>,
        seen_sleep_gen: &mut u64,
    ) -> bool {
        matches!(self.tick(on, probe, next_probe, seen_sleep_gen), Tick::Stopped)
    }

    #[cfg(test)]
    pub(crate) fn apply_probe_for_test(&self, outcome: ProbeOutcome) {
        self.change(|s| s.apply_probe(outcome));
    }

    #[cfg(test)]
    pub(crate) fn with_clock_and_grace(policy: IdlePolicy, clock: Arc<dyn Clock>, grace: Duration) -> Self {
        let mut idle = Self::with_clock(policy, clock);
        idle.grace_duration = grace;
        idle
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests fail by panicking")]
mod tests {
    use std::io;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Mutex, mpsc};
    use std::time::{SystemTime, UNIX_EPOCH};

    use anclav_domain::IdleReason;

    use super::*;
    use crate::idle::SystemClock;

    #[derive(Debug)]
    struct StepClock(Mutex<(Instant, SystemTime)>);

    impl StepClock {
        fn new() -> Arc<Self> {
            Arc::new(Self(Mutex::new((
                Instant::now(),
                UNIX_EPOCH + Duration::from_secs(1_800_000_000),
            ))))
        }

        fn advance(&self, d: Duration) {
            let mut g = self.0.lock().unwrap();
            g.0 += d;
            g.1 += d;
        }
    }

    impl Clock for StepClock {
        fn now_mono(&self) -> Instant {
            self.0.lock().unwrap().0
        }
        fn now_wall(&self) -> SystemTime {
            self.0.lock().unwrap().1
        }
    }

    struct FlakyPowerOff {
        idle: Arc<Idle>,
        teardowns: AtomicUsize,
        power_offs: AtomicUsize,
        powered_off_cbs: AtomicUsize,
        succeed_on: usize,
        tx: Option<Mutex<mpsc::Sender<usize>>>,
    }

    impl OnIdle for FlakyPowerOff {
        fn give_back_memory(&self) {}

        fn stop(&self) -> bool {
            let res = self.idle.serialize_stop(
                true,
                || {
                    self.teardowns.fetch_add(1, Ordering::Relaxed);
                },
                || {
                    let n = self.power_offs.fetch_add(1, Ordering::Relaxed) + 1;
                    if let Some(ref tx) = self.tx {
                        let _ = tx.lock().unwrap().send(n);
                    }
                    if n >= self.succeed_on {
                        Ok(())
                    } else {
                        Err(io::Error::new(
                            io::ErrorKind::NotConnected,
                            "guest agent disconnected",
                        ))
                    }
                },
                |_origin_idle| {
                    self.powered_off_cbs.fetch_add(1, Ordering::Relaxed);
                },
            );
            res.is_ok()
        }
    }

    #[test]
    fn torn_down_power_off_failure_retries_without_touch_revival_or_double_teardown() {
        let clock = StepClock::new();
        let idle = Arc::new(Idle::with_clock(
            IdlePolicy {
                stop_after_ms: Some(120_000),
                ..IdlePolicy::default()
            },
            Arc::clone(&clock) as Arc<dyn Clock>,
        ));
        let on = FlakyPowerOff {
            idle: Arc::clone(&idle),
            teardowns: AtomicUsize::new(0),
            power_offs: AtomicUsize::new(0),
            powered_off_cbs: AtomicUsize::new(0),
            succeed_on: 2,
            tx: None,
        };

        idle.ready();
        clock.advance(Duration::from_secs(60));
        assert!(!idle.step(&on));
        clock.advance(Duration::from_secs(60));
        // Attempt 1: teardown runs once, power_off fails -> StopPhase::TornDown, RetryStop.
        assert!(!idle.step(&on));
        assert_eq!(on.teardowns.load(Ordering::Relaxed), 1);
        assert_eq!(on.power_offs.load(Ordering::Relaxed), 1);
        assert_eq!(on.powered_off_cbs.load(Ordering::Relaxed), 0);
        assert_eq!(idle.stop_phase(), StopPhase::TornDown { idle: true });
        assert_eq!(idle.lifecycle(), Lifecycle::Stopping);

        // Incoming activity, snooze, work guard, or ready() must NOT revive Running or cancel retry.
        idle.touch(IdleReason::Terminal);
        idle.snooze(Duration::from_secs(600));
        idle.ready();
        let _guard = idle.hold_work(IdleReason::Install);
        assert_eq!(idle.lifecycle(), Lifecycle::Stopping);
        assert_eq!(idle.status(), None);

        // Attempt 2: skips teardown, retries power_off, reaches PoweredOff and stops the loop.
        assert!(idle.step(&on));
        assert_eq!(on.teardowns.load(Ordering::Relaxed), 1);
        assert_eq!(on.power_offs.load(Ordering::Relaxed), 2);
        assert_eq!(on.powered_off_cbs.load(Ordering::Relaxed), 1);
        assert_eq!(idle.stop_phase(), StopPhase::PoweredOff);
        assert_eq!(idle.lifecycle(), Lifecycle::Stopped);
    }

    #[test]
    fn run_loop_retries_torn_down_power_off_despite_touches_during_backoff() {
        let idle = Arc::new(Idle::with_clock_and_grace(
            IdlePolicy {
                stop_after_ms: Some(15),
                ..IdlePolicy::default()
            },
            Arc::new(SystemClock),
            Duration::from_millis(20),
        ));
        let (tx, rx) = mpsc::channel();
        let on = Arc::new(FlakyPowerOff {
            idle: Arc::clone(&idle),
            teardowns: AtomicUsize::new(0),
            power_offs: AtomicUsize::new(0),
            powered_off_cbs: AtomicUsize::new(0),
            succeed_on: 2,
            tx: Some(Mutex::new(tx)),
        });

        let i = Arc::clone(&idle);
        let o = Arc::clone(&on);
        let handle = std::thread::spawn(move || {
            i.run_loop(&*o, &mut None, Duration::from_millis(30));
        });
        idle.ready();

        assert_eq!(rx.recv_timeout(Duration::from_secs(2)), Ok(1));
        // Touch & ready during backoff must neither revive Running nor cancel the retry.
        idle.touch(IdleReason::Ssh);
        idle.ready();
        assert_eq!(rx.recv_timeout(Duration::from_secs(2)), Ok(2));
        handle.join().unwrap();

        assert_eq!(on.teardowns.load(Ordering::Relaxed), 1);
        assert_eq!(on.power_offs.load(Ordering::Relaxed), 2);
        assert_eq!(on.powered_off_cbs.load(Ordering::Relaxed), 1);
        assert_eq!(idle.stop_phase(), StopPhase::PoweredOff);
        assert_eq!(idle.lifecycle(), Lifecycle::Stopped);
    }
}
