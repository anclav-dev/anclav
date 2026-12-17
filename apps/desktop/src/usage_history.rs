//! Each running machine's recent use, kept by the app — not by the page — so a
//! chart opened now shows the past minutes at once instead of filling up from
//! empty. Fed by the readings the pages already ask for (`usage`, every two
//! seconds while one shows them, each second while a live chart is open): no
//! reading of its own. Kept for [`KEPT_MS`], in memory only; a machine that
//! starts again (a new VMM process) starts a new history, and one no longer
//! running is forgotten. The running machines' sum is kept the same way, for
//! the Overview's charts. Samples are ordered and aged on the monotonic clock,
//! so a change of the computer's clock neither drops readings nor wipes the
//! history; the wall-clock time a chart draws is worked out when it is read.

use std::collections::{HashMap, VecDeque};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde::Serialize;

use super::UseView;

/// How far back a machine's use is kept: 15 minutes.
pub const KEPT_MS: u64 = 15 * 60 * 1000;
/// The most samples kept for one machine: a reading each second for all of [`KEPT_MS`].
const MOST: usize = 900;

/// One reading of a machine, as a chart draws it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageSample {
    /// When, in milliseconds since 1970.
    pub at: u64,
    /// Percent of this computer's total CPU; none on the meter's first reading.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cpu: Option<f64>,
    /// Its memory footprint, in bytes.
    pub memory: u64,
}

/// A reading's moment on both clocks: the monotonic one orders and ages the
/// samples; the wall clock tells a sleep of the computer (the monotonic clock
/// stands still through it).
#[derive(Debug, Clone, Copy)]
pub struct When {
    pub mono: Instant,
    /// Milliseconds since 1970.
    pub wall_ms: u64,
}

/// Readings closer together than this are one (two windows asking at once):
/// the [`MOST`] cap then always holds the whole span.
pub(crate) const MIN_STEP: Duration = Duration::from_millis(900);
/// The wall clock moving this much further than the monotonic one between two
/// readings means the computer slept: what came before is not the last minutes.
const SLEEP_GAP_MS: u64 = 5_000;

/// One reading as kept: when, and what.
#[derive(Debug, Clone, Copy)]
struct Kept {
    at: Instant,
    wall_ms: u64,
    cpu: Option<f64>,
    memory: u64,
}

/// One bounded run of readings: oldest first, at most [`MOST`], none older than [`KEPT_MS`].
#[derive(Debug, Default)]
struct Ring(VecDeque<Kept>);

impl Ring {
    fn push(&mut self, one: UseView, when: When) {
        let at = when.mono;
        if let Some(last) = self.0.back() {
            let step = at.saturating_duration_since(last.at);
            if at <= last.at || step < MIN_STEP {
                return;
            }
            let step_ms = u64::try_from(step.as_millis()).unwrap_or(u64::MAX);
            if when.wall_ms.saturating_sub(last.wall_ms) > step_ms.saturating_add(SLEEP_GAP_MS) {
                self.0.clear();
            }
        }
        self.0.push_back(Kept {
            at,
            wall_ms: when.wall_ms,
            cpu: one.cpu,
            memory: one.memory,
        });
        while self.0.len() > MOST
            || self
                .0
                .front()
                .is_some_and(|first| at.saturating_duration_since(first.at) > KEPT)
        {
            self.0.pop_front();
        }
    }

    /// The readings, each timed on the wall clock as `now_ms` (ms since 1970)
    /// less its age at `now`. Pre-sleep samples are withheld right after wake.
    fn samples(&self, now: Instant, now_ms: u64) -> Vec<UsageSample> {
        if let Some(last) = self.0.back()
            && now_ms.saturating_sub(last.wall_ms) > age_ms(now, last.at).saturating_add(SLEEP_GAP_MS)
        {
            return Vec::new();
        }
        self.0
            .iter()
            .map(|k| UsageSample {
                at: now_ms.saturating_sub(age_ms(now, k.at)),
                cpu: k.cpu,
                memory: k.memory,
            })
            .collect()
    }
}

#[derive(Debug)]
struct History {
    /// The VMM process the samples are of.
    pid: u32,
    ring: Ring,
}

const KEPT: Duration = Duration::from_millis(KEPT_MS);

/// The machines' histories, by profile id, and the running machines' sum.
#[derive(Debug, Default)]
pub struct Histories {
    machines: Mutex<HashMap<String, History>>,
    /// All running machines together, at each reading (none running: zero).
    totals: Mutex<Ring>,
}

impl Histories {
    /// Adds machine `id`'s reading `one` of process `pid`, taken `when`.
    pub fn record(&self, id: &str, pid: u32, one: UseView, when: When) {
        let mut all = self.machines.lock().unwrap_or_else(PoisonError::into_inner);
        let history = all.entry(id.to_owned()).or_insert_with(|| History {
            pid,
            ring: Ring::default(),
        });
        if history.pid != pid {
            // The machine started again: its history starts again too.
            history.pid = pid;
            history.ring = Ring::default();
        }
        history.ring.push(one, when);
    }

    /// Adds the sum of the `running` machines at a reading (the Overview's
    /// charts). None running: nothing uses the processor — a zero, as the page
    /// shows it live, not a missing share.
    pub fn record_totals(&self, mut sum: UseView, running: usize, when: When) {
        if running == 0 {
            sum.cpu = Some(0.0);
        }
        self.totals
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(sum, when);
    }

    /// Forgets the machines not among `running`.
    pub fn keep_only(&self, running: &[String]) {
        self.machines
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|id, _| running.contains(id));
    }

    /// Machine `id`'s samples (none when it is not running), or with no `id`
    /// the running machines' sum; oldest first, timed on the wall clock.
    pub fn of(&self, id: Option<&str>, now: Instant, now_ms: u64) -> Vec<UsageSample> {
        match id {
            Some(id) => self
                .machines
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .get(id)
                .map(|h| h.ring.samples(now, now_ms))
                .unwrap_or_default(),
            None => self
                .totals
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .samples(now, now_ms),
        }
    }
}

fn age_ms(now: Instant, at: Instant) -> u64 {
    u64::try_from(now.saturating_duration_since(at).as_millis()).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A moment `ms` after `t0` on both clocks (no sleep).
    fn when(t0: Instant, ms: u64) -> When {
        When {
            mono: t0 + Duration::from_millis(ms),
            wall_ms: 1_000_000 + ms,
        }
    }

    fn reading(memory: u64) -> UseView {
        UseView {
            memory,
            cpu: Some(1.0),
            up: None,
        }
    }

    #[test]
    fn keeps_fifteen_minutes_and_restarts_with_the_machine() {
        let (h, t0) = (Histories::default(), Instant::now());
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        h.record("a", 7, reading(1), when(t0, 1_000));
        h.record("a", 7, reading(2), when(t0, 1_000));
        h.record("a", 7, reading(3), when(t0, 3_000));
        assert_eq!(
            h.of(Some("a"), at(3_000), 10_000).len(),
            2,
            "one sample per moment"
        );
        h.record("a", 7, reading(4), when(t0, 3_000 + KEPT_MS));
        let kept = h.of(Some("a"), at(3_000 + KEPT_MS), 1_000_000);
        assert_eq!(
            kept.iter().map(|s| s.memory).collect::<Vec<_>>(),
            [3, 4],
            "older than the span goes"
        );
        assert_eq!(
            kept.last().map(|s| s.at),
            Some(1_000_000),
            "timed on the wall clock when read"
        );
        assert_eq!(kept[0].at, 1_000_000 - KEPT_MS, "by its age");
        h.record("a", 8, reading(5), when(t0, 4_000 + KEPT_MS));
        assert_eq!(
            h.of(Some("a"), at(4_000 + KEPT_MS), 0).len(),
            1,
            "a new process starts a new history"
        );
        h.keep_only(&[]);
        assert!(
            h.of(Some("a"), at(5_000 + KEPT_MS), 0).is_empty(),
            "a machine that stopped is forgotten"
        );
    }

    #[test]
    fn keeps_the_running_machines_sum_the_same_way() {
        let (h, t0) = (Histories::default(), Instant::now());
        h.record_totals(reading(10), 1, when(t0, 0));
        h.record_totals(reading(20), 1, when(t0, 2_000));
        let last = when(t0, 2_000 + KEPT_MS);
        h.record_totals(reading(30), 1, last);
        let sums = h.of(None, last.mono, last.wall_ms);
        assert_eq!(sums.iter().map(|s| s.memory).collect::<Vec<_>>(), [20, 30]);
        assert!(h.of(Some("a"), t0, 0).is_empty(), "the sum is not a machine");
    }

    #[test]
    fn none_running_is_a_zero_not_a_gap() {
        let (h, t0) = (Histories::default(), Instant::now());
        let idle = UseView {
            memory: 0,
            cpu: None,
            up: None,
        };
        h.record_totals(idle, 0, when(t0, 0));
        assert_eq!(h.of(None, t0, 0)[0].cpu, Some(0.0));
    }

    #[test]
    fn never_holds_more_than_a_reading_a_second() {
        let (h, t0) = (Histories::default(), Instant::now());
        for i in 0..2_000u64 {
            h.record("a", 1, reading(i), when(t0, i * 1_000));
        }
        assert_eq!(h.of(Some("a"), t0 + Duration::from_secs(2_000), 0).len(), MOST);
    }

    #[test]
    fn two_windows_asking_at_once_make_one_reading() {
        let (h, t0) = (Histories::default(), Instant::now());
        h.record("a", 1, reading(1), when(t0, 0));
        h.record("a", 1, reading(2), when(t0, 300));
        h.record("a", 1, reading(3), when(t0, 1_000));
        assert_eq!(h.of(Some("a"), t0 + Duration::from_secs(1), 0).len(), 2);
    }

    #[test]
    fn a_sleep_of_the_computer_starts_the_history_again() {
        let (h, t0) = (Histories::default(), Instant::now());
        h.record("a", 1, reading(1), when(t0, 0));
        h.record("a", 1, reading(2), when(t0, 2_000));
        // Two seconds on the monotonic clock, an hour on the wall: it slept.
        let woke = When {
            mono: t0 + Duration::from_secs(4),
            wall_ms: 1_000_000 + 2_000 + 3_600_000,
        };
        h.record("a", 1, reading(3), woke);
        let kept = h.of(Some("a"), woke.mono, woke.wall_ms);
        assert_eq!(kept.iter().map(|s| s.memory).collect::<Vec<_>>(), [3]);
    }

    #[test]
    fn pre_sleep_samples_are_not_returned_right_after_wake() {
        let (h, t0) = (Histories::default(), Instant::now());
        let before = when(t0, 2_000);
        h.record("a", 1, reading(1), when(t0, 0));
        h.record("a", 1, reading(2), before);
        h.record_totals(reading(2), 1, before);
        // Right after waking from a 1-hour sleep, before the next sample arrives:
        // monotonic clock moved only 1 s while wall clock jumped an hour.
        let woke_mono = before.mono + Duration::from_secs(1);
        let woke_wall = before.wall_ms + 3_600_000;
        assert!(h.of(Some("a"), woke_mono, woke_wall).is_empty());
        assert!(h.of(None, woke_mono, woke_wall).is_empty());
    }
}
