//! Smart activity-based idle monitor with sleep accounting and 60-second grace (ADR 0033).
//!
//! Replaces the legacy binary `guest_busy` gate with host-driven signals:
//! 15-second probes (network bytes, SSH bridge, port forwards, process CPU),
//! explicit activity touches (terminal input, sync, journal), and RAII
//! [`WorkGuard`]s for host-coordinated installs and builds.

#[path = "idle_state.rs"]
mod state;

use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use anclav_domain::{IdleReason, IdleStatus};
use anclav_vmm_protocol::IdlePolicy;

use crate::activity_probe::{ActivityProbe, CpuClock, PROBE_INTERVAL};
#[cfg(test)]
use crate::activity_probe::{ProbeOutcome, ProcessCpuClock};
use state::{Lifecycle, Next, State, min_opt};

/// Mandatory warning window before an idle auto-stop executes.
pub const GRACE_DURATION: Duration = Duration::from_secs(60);
/// Wall-clock jump above monotonic elapsed time that indicates host sleep.
pub const SLEEP_JUMP_THRESHOLD: Duration = Duration::from_secs(10);
/// How long after a real activity touch the machine remains `IdleState::Active`.
pub const ACTIVE_WINDOW: Duration = Duration::from_secs(30);
/// Lease TTL for an active browser viewport or MCP browser controller (ADR 0033).
pub const BROWSER_VIEWER_LEASE_TTL: Duration = Duration::from_secs(75);
/// Backoff before retrying a failed idle stop (e.g. guest agent disconnected).
const STOP_RETRY_BACKOFF: Duration = Duration::from_secs(5);

/// Monotonic and wall clock source (abstracted for deterministic tests).
pub trait Clock: Send + Sync + std::fmt::Debug {
    fn now_mono(&self) -> Instant;
    fn now_wall(&self) -> SystemTime;
}

/// Default production clock backed by `Instant::now` and `SystemTime::now`.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now_mono(&self) -> Instant {
        Instant::now()
    }

    fn now_wall(&self) -> SystemTime {
        SystemTime::now()
    }
}

/// What the idle timer acts on.
pub trait OnIdle {
    /// Asks the guest to give the host back what it can of its memory.
    fn give_back_memory(&self);
    /// Gracefully closes an unviewed idle browser to reclaim guest RAM (ADR 0033);
    /// `unused`: how long nothing used it.
    fn sleep_browser(&self, _unused: Duration) {}
    /// Stops the machine the orderly way; returns `false` to retry after backoff.
    fn stop(&self) -> bool;
    /// Publishes the latest idle monitor snapshot to `StatusBoard`.
    fn status_changed(&self, _status: Option<IdleStatus>) {}
    /// Updates daily activity tracking (`Book::busy`) on active/idle transitions.
    fn activity_changed(&self, _active: bool) {}
    /// This computer woke from sleep: the machine's clock stood still meanwhile.
    fn host_slept(&self) {}
}

/// RAII busy guard held during host-coordinated operations (`Install`, `HostBuild`, etc.).
#[derive(Debug)]
pub struct WorkGuard {
    idle: Arc<Idle>,
}

impl Drop for WorkGuard {
    fn drop(&mut self) {
        self.idle.release_work();
    }
}

#[derive(Debug)]
pub struct Idle {
    clock: Arc<dyn Clock>,
    grace_duration: Duration,
    state: Mutex<State>,
    woken: Condvar,
}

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
    pub fn new(policy: IdlePolicy) -> Self {
        Self::with_clock(policy, Arc::new(SystemClock))
    }

    pub fn with_clock(policy: IdlePolicy, clock: Arc<dyn Clock>) -> Self {
        let (last_mono, last_wall) = (clock.now_mono(), clock.now_wall());
        Self {
            clock,
            grace_duration: GRACE_DURATION,
            state: Mutex::new(State::new(policy, last_mono, last_wall)),
            woken: Condvar::new(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn change(&self, f: impl FnOnce(&mut State)) {
        let (mono, wall) = (self.clock.now_mono(), self.clock.now_wall());
        let mut s = self.lock();
        s.advance_time(mono, wall, self.grace_duration);
        f(&mut s);
        s.rev = s.rev.wrapping_add(1);
        drop(s);
        self.woken.notify_all();
    }

    /// The machine is ready: idle monitoring and probes start from now.
    pub fn ready(&self) {
        self.change(|s| {
            s.lifecycle = Lifecycle::Running;
            s.idle_elapsed = Duration::ZERO;
            s.grace_end = None;
            s.gave_back = false;
        });
    }

    /// Marks real activity for `reason`, cancelling any active `Grace` immediately.
    pub fn touch(&self, reason: IdleReason) {
        self.change(|s| s.touch_locked(reason));
    }

    /// Acquires an RAII work guard for host-coordinated operations (`Install`, `HostBuild`).
    pub fn hold_work(self: &Arc<Self>, reason: IdleReason) -> WorkGuard {
        self.change(|s| {
            s.work_guards = s.work_guards.saturating_add(1);
            s.idle_elapsed = Duration::ZERO;
            s.grace_end = None;
            s.gave_back = false;
            s.last_reason = Some(reason);
        });
        WorkGuard {
            idle: Arc::clone(self),
        }
    }

    fn release_work(&self) {
        self.change(|s| {
            s.work_guards = s.work_guards.saturating_sub(1);
            if s.work_guards == 0 {
                s.idle_elapsed = Duration::ZERO;
                s.gave_back = false;
            }
        });
    }

    /// Cancels `Grace` and postpones auto-stop for at least `max(stop_after, duration)`.
    pub fn snooze(&self, duration: Duration) {
        self.change(|s| {
            s.idle_elapsed = Duration::ZERO;
            s.grace_end = None;
            s.gave_back = false;
            s.last_reason = Some(IdleReason::Snooze);
            let extended = s.snooze_remaining.map_or(duration, |cur| cur.max(duration));
            s.snooze_remaining = Some(extended);
        });
    }

    /// Updates the idle policy live; cancels `Grace` if auto-stop is disabled or extended.
    pub fn set_policy(&self, policy: IdlePolicy) {
        let grace = self.grace_duration;
        self.change(|s| {
            let enabled_browser_sleep =
                s.policy.browser_sleep_after_ms.is_none() && policy.browser_sleep_after_ms.is_some();
            s.policy = policy;
            if enabled_browser_sleep {
                s.browser_idle_elapsed = Duration::ZERO;
                s.browser_slept = false;
            }
            if policy.keep_awake
                || policy.stop_after_ms.is_none()
                || s.remaining_until_stop().is_some_and(|rem| rem > grace)
            {
                s.grace_end = None;
            }
        });
    }

    /// Updates whether the guest browser is currently running (from guest reports).
    pub fn set_browser_running(&self, running: bool) {
        self.change(|s| {
            if running {
                if !s.browser_running {
                    s.browser_running = true;
                    s.browser_slept = false;
                    s.browser_idle_elapsed = Duration::ZERO;
                }
            } else {
                s.browser_running = false;
                s.browser_slept = false;
                s.browser_idle_elapsed = Duration::ZERO;
            }
        });
    }

    /// Records a host-initiated `BrowserCommand::Open`, resetting the browser idle countdown.
    pub fn note_browser_open(&self) {
        self.change(|s| {
            s.browser_running = true;
            s.browser_slept = false;
            s.browser_idle_elapsed = Duration::ZERO;
        });
    }

    /// Renews or clears the browser viewer lease (`ControlRequest::BrowserViewer`).
    pub fn set_browser_viewer(&self, active: bool) {
        self.change(|s| {
            if active {
                s.browser_viewer_lease_until = Some(s.last_mono + BROWSER_VIEWER_LEASE_TTL);
                s.browser_idle_elapsed = Duration::ZERO;
                s.touch_locked(IdleReason::Browser);
            } else {
                s.browser_viewer_lease_until = None;
            }
        });
    }

    /// Returns the current `IdleStatus` snapshot for immediate control-socket responses.
    pub fn status(&self) -> Option<IdleStatus> {
        let (mono, wall) = (self.clock.now_mono(), self.clock.now_wall());
        let mut s = self.lock();
        s.advance_time(mono, wall, self.grace_duration);
        s.evaluate(mono, wall, self.grace_duration).1
    }

    /// Runs the idle monitor and integrated 15-second probes until the machine stops.
    pub fn run_with_probe(&self, on: &impl OnIdle, mut probe: Option<ActivityProbe>) {
        self.run_loop(on, &mut probe, STOP_RETRY_BACKOFF);
    }

    fn run_loop(&self, on: &impl OnIdle, probe: &mut Option<ActivityProbe>, retry_backoff: Duration) {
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
                if on.stop() {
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

#[cfg(test)]
#[path = "idle_tests.rs"]
mod tests;
