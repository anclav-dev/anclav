//! Smart activity-based idle monitor with sleep accounting and 60-second grace (ADR 0033).
//!
//! Replaces the legacy binary `guest_busy` gate with host-driven signals:
//! 15-second probes (network bytes, SSH bridge, port forwards, process CPU),
//! explicit activity touches (terminal input, sync, journal), and RAII
//! [`WorkGuard`]s for host-coordinated installs and builds.

#[path = "idle_loop.rs"]
mod run_loop;
#[path = "idle_state.rs"]
mod state;

use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use anclav_domain::{IdleReason, IdleStatus};
use anclav_vmm_protocol::IdlePolicy;

#[cfg(test)]
use crate::activity_probe::{ActivityProbe, CpuClock, ProbeOutcome, ProcessCpuClock};
use state::{Lifecycle, State, StopPhase};

/// Mandatory warning window before an idle auto-stop executes.
pub const GRACE_DURATION: Duration = Duration::from_secs(60);
/// Wall-clock jump above monotonic elapsed time that indicates host sleep.
pub const SLEEP_JUMP_THRESHOLD: Duration = Duration::from_secs(10);
/// How long after a real activity touch the machine remains `IdleState::Active`.
pub const ACTIVE_WINDOW: Duration = Duration::from_secs(30);
/// Lease TTL for an active browser viewport or MCP browser controller (ADR 0033).
pub const BROWSER_VIEWER_LEASE_TTL: Duration = Duration::from_secs(75);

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
    stop_gate: Mutex<StopPhase>,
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
            stop_gate: Mutex::new(StopPhase::None),
        }
    }

    /// Serializes machine teardown and power-off so concurrent stops wait for
    /// in-flight final sync and never reset `Idle` back to `Running`.
    pub(crate) fn serialize_stop(
        &self,
        idle: bool,
        teardown: impl FnOnce(),
        power_off: impl FnOnce() -> std::io::Result<()>,
        on_powered_off: impl FnOnce(bool),
    ) -> std::io::Result<()> {
        let mut phase = self.stop_gate.lock().unwrap_or_else(PoisonError::into_inner);
        let origin_idle = match *phase {
            StopPhase::PoweredOff => return Ok(()),
            StopPhase::None => {
                self.mark_lifecycle(Lifecycle::Stopping);
                *phase = StopPhase::TornDown { idle };
                teardown();
                idle
            }
            StopPhase::TornDown { idle: origin_idle } => {
                self.mark_lifecycle(Lifecycle::Stopping);
                origin_idle
            }
        };
        power_off()?;
        *phase = StopPhase::PoweredOff;
        self.mark_lifecycle(Lifecycle::Stopped);
        on_powered_off(origin_idle);
        Ok(())
    }

    fn mark_lifecycle(&self, lifecycle: Lifecycle) {
        {
            let mut s = self.lock();
            s.lifecycle = lifecycle;
            s.rev = s.rev.wrapping_add(1);
        }
        self.woken.notify_all();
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
            if !matches!(s.lifecycle, Lifecycle::Stopping | Lifecycle::Stopped) {
                s.lifecycle = Lifecycle::Running;
                (s.idle_elapsed, s.grace_end, s.gave_back) = (Duration::ZERO, None, false);
            }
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
            (s.idle_elapsed, s.grace_end, s.gave_back, s.last_reason) =
                (Duration::ZERO, None, false, Some(reason));
        });
        WorkGuard {
            idle: Arc::clone(self),
        }
    }

    fn release_work(&self) {
        self.change(|s| {
            s.work_guards = s.work_guards.saturating_sub(1);
            if s.work_guards == 0 {
                (s.idle_elapsed, s.gave_back) = (Duration::ZERO, false);
            }
        });
    }

    /// Cancels `Grace` and postpones auto-stop for at least `max(stop_after, duration)`.
    pub fn snooze(&self, duration: Duration) {
        self.change(|s| {
            (s.idle_elapsed, s.grace_end, s.gave_back, s.last_reason) =
                (Duration::ZERO, None, false, Some(IdleReason::Snooze));
            s.snooze_remaining = Some(s.snooze_remaining.map_or(duration, |cur| cur.max(duration)));
        });
    }

    /// Updates the idle policy live; cancels `Grace` if auto-stop is disabled or extended.
    pub fn set_policy(&self, policy: IdlePolicy) {
        let grace = self.grace_duration;
        self.change(|s| {
            if s.policy.browser_sleep_after_ms.is_none() && policy.browser_sleep_after_ms.is_some() {
                (s.browser_idle_elapsed, s.browser_slept) = (Duration::ZERO, false);
            }
            s.policy = policy;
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
            if !running || !s.browser_running {
                (s.browser_running, s.browser_slept, s.browser_idle_elapsed) =
                    (running, false, Duration::ZERO);
            }
        });
    }

    /// Records a host-initiated `BrowserCommand::Open`, resetting the browser idle countdown.
    pub fn note_browser_open(&self) {
        self.change(|s| {
            (s.browser_running, s.browser_slept, s.browser_idle_elapsed) = (true, false, Duration::ZERO);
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

    #[cfg(test)]
    pub(crate) fn stop_phase(&self) -> StopPhase {
        *self.stop_gate.lock().unwrap_or_else(PoisonError::into_inner)
    }

    #[cfg(test)]
    pub(crate) fn lifecycle(&self) -> Lifecycle {
        self.lock().lifecycle
    }
}

#[cfg(test)]
#[path = "idle_tests.rs"]
mod tests;
