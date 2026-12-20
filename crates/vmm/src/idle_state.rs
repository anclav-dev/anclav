//! Pure sleep-aware state machine for [`crate::idle::Idle`] (ADR 0033).

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anclav_domain::{IdleReason, IdleState, IdleStatus};
use anclav_vmm_protocol::IdlePolicy;

use crate::activity_probe::{CPU_ACTIVE_PERCENT, ProbeOutcome};
use crate::idle::{ACTIVE_WINDOW, BROWSER_VIEWER_LEASE_TTL, SLEEP_JUMP_THRESHOLD};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StopPhase {
    #[default]
    None,
    TornDown {
        idle: bool,
    },
    PoweredOff,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Lifecycle {
    Booting,
    Running,
    Stopping,
    Stopped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Next {
    Wait(Option<Duration>),
    GiveBack,
    SleepBrowser,
    Stop,
    Stopped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StopAction {
    Wait(Duration),
    Stop,
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "independent idle and browser sleep state flags"
)]
#[derive(Debug)]
pub(crate) struct State {
    pub(crate) policy: IdlePolicy,
    pub(crate) lifecycle: Lifecycle,
    pub(crate) work_guards: usize,
    pub(crate) idle_elapsed: Duration,
    pub(crate) snooze_remaining: Option<Duration>,
    pub(crate) grace_end: Option<Instant>,
    pub(crate) last_reason: Option<IdleReason>,
    pub(crate) cpu_percent: Option<u8>,
    pub(crate) gave_back: bool,
    pub(crate) browser_running: bool,
    pub(crate) browser_slept: bool,
    pub(crate) browser_idle_elapsed: Duration,
    pub(crate) browser_viewer_lease_until: Option<Instant>,
    pub(crate) reported_active: bool,
    pub(crate) last_mono: Instant,
    pub(crate) last_wall: SystemTime,
    pub(crate) rev: u64,
    pub(crate) sleep_gen: u64,
}

pub(crate) fn min_opt(a: Option<Duration>, b: Option<Duration>) -> Option<Duration> {
    match (a, b) {
        (Some(x), Some(y)) => Some(x.min(y)),
        (Some(x), None) | (None, Some(x)) => Some(x),
        (None, None) => None,
    }
}

fn unix_secs(wall: SystemTime) -> u64 {
    wall.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

impl State {
    pub(crate) fn new(policy: IdlePolicy, last_mono: Instant, last_wall: SystemTime) -> Self {
        Self {
            policy,
            lifecycle: Lifecycle::Booting,
            work_guards: 0,
            idle_elapsed: Duration::ZERO,
            snooze_remaining: None,
            grace_end: None,
            last_reason: None,
            cpu_percent: None,
            gave_back: false,
            browser_running: false,
            browser_slept: false,
            browser_idle_elapsed: Duration::ZERO,
            browser_viewer_lease_until: None,
            reported_active: false,
            last_mono,
            last_wall,
            rev: 0,
            sleep_gen: 0,
        }
    }

    pub(crate) fn advance_time(&mut self, mono: Instant, wall: SystemTime, grace: Duration) {
        let prev_mono = self.last_mono;
        let mono_delta = mono.saturating_duration_since(prev_mono);
        // If wall went backwards (e.g. NTP step), treat wall_delta as mono_delta.
        let wall_delta = wall.duration_since(self.last_wall).unwrap_or(mono_delta);
        let sleep_delta = if wall_delta > mono_delta.saturating_add(SLEEP_JUMP_THRESHOLD) {
            wall_delta.saturating_sub(mono_delta)
        } else {
            Duration::ZERO
        };
        let effective_delta = mono_delta.saturating_add(sleep_delta);
        self.last_mono = mono;
        self.last_wall = wall;
        if !sleep_delta.is_zero() {
            self.sleep_gen = self.sleep_gen.wrapping_add(1);
        }

        if self.lifecycle != Lifecycle::Running {
            return;
        }
        self.advance_browser_idle(prev_mono, mono, effective_delta, sleep_delta);
        if let Some(snooze) = self.snooze_remaining {
            let left = snooze.saturating_sub(effective_delta);
            self.snooze_remaining = (!left.is_zero()).then_some(left);
        }
        if self.work_guards > 0 {
            self.idle_elapsed = Duration::ZERO;
            self.grace_end = None;
            return;
        }
        self.idle_elapsed = self.idle_elapsed.saturating_add(effective_delta);
        // Never instant-stop on wake if the host slept while already inside Grace.
        if !sleep_delta.is_zero() && self.grace_end.is_some() {
            self.grace_end = Some(mono + grace);
        }
    }

    fn advance_browser_idle(
        &mut self,
        prev_mono: Instant,
        mono: Instant,
        effective_delta: Duration,
        sleep_delta: Duration,
    ) {
        if !sleep_delta.is_zero() && self.browser_viewer_lease_until.is_some() {
            // An active viewer cannot renew its lease while the host is asleep:
            // grant a post-wake lease grace window and do not count sleep time.
            self.browser_viewer_lease_until = Some(mono + BROWSER_VIEWER_LEASE_TTL);
            self.browser_idle_elapsed = Duration::ZERO;
            return;
        }
        if !self.browser_running || self.work_guards > 0 {
            if let Some(until) = self.browser_viewer_lease_until {
                let lease_left = until.saturating_duration_since(prev_mono);
                if effective_delta >= lease_left {
                    self.browser_viewer_lease_until = None;
                } else if !sleep_delta.is_zero() {
                    self.browser_viewer_lease_until = until.checked_sub(sleep_delta);
                }
            }
            self.browser_idle_elapsed = Duration::ZERO;
            return;
        }
        if let Some(until) = self.browser_viewer_lease_until {
            let lease_left = until.saturating_duration_since(prev_mono);
            if effective_delta < lease_left {
                if !sleep_delta.is_zero() {
                    self.browser_viewer_lease_until = until.checked_sub(sleep_delta);
                }
                self.browser_idle_elapsed = Duration::ZERO;
            } else {
                self.browser_viewer_lease_until = None;
                let unviewed = effective_delta.saturating_sub(lease_left);
                self.browser_idle_elapsed = self.browser_idle_elapsed.saturating_add(unviewed);
            }
        } else {
            self.browser_idle_elapsed = self.browser_idle_elapsed.saturating_add(effective_delta);
        }
    }

    fn browser_sleep_timing(&self, mono: Instant) -> (bool, Option<Duration>) {
        if !self.browser_running || self.browser_slept || self.work_guards > 0 {
            return (false, None);
        }
        let Some(limit_ms) = self.policy.browser_sleep_after_ms else {
            return (false, None);
        };
        let limit = Duration::from_millis(limit_ms);
        if let Some(until) = self.browser_viewer_lease_until {
            let lease_left = until.saturating_duration_since(mono);
            if !lease_left.is_zero() {
                return (false, Some(lease_left.saturating_add(limit)));
            }
        }
        let left = limit.saturating_sub(self.browser_idle_elapsed);
        if left.is_zero() {
            (true, None)
        } else {
            (false, Some(left))
        }
    }

    pub(crate) fn remaining_until_stop(&self) -> Option<Duration> {
        if self.policy.keep_awake || self.work_guards > 0 {
            return None;
        }
        let stop_ms = self.policy.stop_after_ms?;
        let base_left = Duration::from_millis(stop_ms).saturating_sub(self.idle_elapsed);
        let snooze_left = self.snooze_remaining.unwrap_or(Duration::ZERO);
        Some(base_left.max(snooze_left))
    }

    pub(crate) fn touch_locked(&mut self, reason: IdleReason) {
        if self.lifecycle != Lifecycle::Running {
            return;
        }
        self.idle_elapsed = Duration::ZERO;
        self.grace_end = None;
        self.gave_back = false;
        self.last_reason = Some(reason);
    }

    pub(crate) fn apply_probe(&mut self, outcome: ProbeOutcome) {
        self.cpu_percent = Some(outcome.cpu_percent);
        if let Some(reason) = outcome.active_reason {
            self.touch_locked(reason);
        }
    }

    fn evaluate_stop(
        &mut self,
        mono: Instant,
        wall: SystemTime,
        grace: Duration,
        is_active: bool,
    ) -> (IdleState, Option<u64>, Option<StopAction>) {
        if self.policy.keep_awake {
            self.grace_end = None;
            return (IdleState::KeepAwake, None, None);
        }
        if self.policy.stop_after_ms.is_none() {
            self.grace_end = None;
            return (IdleState::Disabled, None, None);
        }
        if self.work_guards > 0 {
            self.grace_end = None;
            return (IdleState::Active, None, None);
        }
        if let Some(end) = self.grace_end {
            let left = end.saturating_duration_since(mono);
            return if left.is_zero() {
                (IdleState::Grace, Some(unix_secs(wall)), Some(StopAction::Stop))
            } else {
                (
                    IdleState::Grace,
                    Some(unix_secs(wall + left)),
                    Some(StopAction::Wait(left)),
                )
            };
        }
        let remaining = self.remaining_until_stop().unwrap_or(Duration::ZERO);
        if is_active {
            let wait = ACTIVE_WINDOW.saturating_sub(self.idle_elapsed);
            let deadline = remaining.max(wait.saturating_add(grace));
            return (
                IdleState::Active,
                Some(unix_secs(wall + deadline)),
                Some(StopAction::Wait(wait)),
            );
        }
        if remaining <= grace {
            self.grace_end = Some(mono + grace);
            (
                IdleState::Grace,
                Some(unix_secs(wall + grace)),
                Some(StopAction::Wait(grace)),
            )
        } else {
            let wait = remaining.saturating_sub(grace);
            (
                IdleState::Idle,
                Some(unix_secs(wall + remaining)),
                Some(StopAction::Wait(wait)),
            )
        }
    }

    pub(crate) fn evaluate(
        &mut self,
        mono: Instant,
        wall: SystemTime,
        grace: Duration,
    ) -> (Next, Option<IdleStatus>, bool) {
        match self.lifecycle {
            Lifecycle::Booting => return (Next::Wait(None), None, false),
            Lifecycle::Stopping => return (Next::Stop, None, false),
            Lifecycle::Stopped => return (Next::Stopped, None, false),
            Lifecycle::Running => {}
        }
        let is_active = self.work_guards > 0
            || (self.last_reason.is_some_and(|r| r != IdleReason::Snooze)
                && self.idle_elapsed < ACTIVE_WINDOW);
        let reclaim_left = (self.work_guards == 0 && !self.gave_back)
            .then_some(self.policy.reclaim_after_ms)
            .flatten()
            .map(|ms| Duration::from_millis(ms).saturating_sub(self.idle_elapsed));
        let (browser_sleep_due, browser_sleep_wait) = self.browser_sleep_timing(mono);
        let (idle_state, stop_at_s, stop_action) = self.evaluate_stop(mono, wall, grace, is_active);

        let next = if matches!(stop_action, Some(StopAction::Stop)) {
            Next::Stop
        } else if browser_sleep_due {
            Next::SleepBrowser
        } else if reclaim_left == Some(Duration::ZERO) {
            Next::GiveBack
        } else {
            let stop_wait = match stop_action {
                Some(StopAction::Wait(d)) => Some(d),
                Some(StopAction::Stop) | None => None,
            };
            let active_wait =
                (is_active && self.work_guards == 0).then(|| ACTIVE_WINDOW.saturating_sub(self.idle_elapsed));
            Next::Wait(min_opt(
                min_opt(stop_wait, reclaim_left),
                min_opt(active_wait, browser_sleep_wait),
            ))
        };
        let cpu_percent = self.cpu_percent.filter(|&pct| {
            idle_state == IdleState::Active
                && (self.last_reason == Some(IdleReason::Cpu) || pct >= CPU_ACTIVE_PERCENT)
        });
        let status = Some(IdleStatus {
            state: idle_state,
            last_reason: self.last_reason,
            stop_at_s,
            cpu_percent,
        });
        (next, status, is_active)
    }
}

#[cfg(test)]
#[path = "idle_state_tests.rs"]
mod sleep_browser_tests;
