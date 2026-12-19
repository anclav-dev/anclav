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
                    let s = self.lock();
                    drop(self.woken.wait_timeout(s, retry_backoff));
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
            Next::Stop => {
                s.lifecycle = Lifecycle::Stopped;
                drop(s);
                emit_updates(on, status, activity_changed, active);
                if on.stop()
                    || *self.stop_gate.lock().unwrap_or_else(PoisonError::into_inner) != StopPhase::None
                {
                    Tick::Stopped
                } else {
                    self.lock().lifecycle = Lifecycle::Running;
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
