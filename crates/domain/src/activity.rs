//! What a machine did, day by day (ADR 0020): how long something in it was in
//! use, what went out through its exit and how many requests the person's
//! settings kept from leaving. Counts only, never where anything went: what
//! refused is named (a preset's harness, a host of the profile's own list) for
//! the last [`NAMED_DAYS`] days, at most [`NAMED_PER_DAY`] a day, then only
//! counted. [`KEPT_DAYS`] days are kept, so the record stays small.

use serde::{Deserialize, Serialize};

/// Days of history kept.
pub const KEPT_DAYS: u32 = 90;
/// Days whose refusals keep what refused them (a week, for «the most blocked»).
pub const NAMED_DAYS: u32 = 7;
/// What refused, named per day at most; the rest count in the day's total.
pub const NAMED_PER_DAY: usize = 8;

/// A local calendar day: days since 1970-01-01 in the host's time zone.
pub type DayNumber = u32;

/// What refused a connection nobody wanted made: a preset (its harness's id)
/// or the profile's own list (the host it refused).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Refuser {
    Preset(String),
    Host(String),
}

impl Refuser {
    /// The preset's harness id or the host.
    pub fn name(&self) -> &str {
        match self {
            Self::Preset(s) | Self::Host(s) => s,
        }
    }
}

/// How many requests one refuser kept from leaving in a day.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RefusedBy {
    pub by: Refuser,
    pub count: u64,
}

/// One day's totals.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Day {
    pub day: DayNumber,
    /// Seconds something in the machine was in use (a session, the browser,
    /// an install).
    #[serde(default)]
    pub active_s: u64,
    /// Bytes the machine sent and received through its exit.
    #[serde(default)]
    pub sent: u64,
    #[serde(default)]
    pub received: u64,
    /// Requests the presets and the profile's own list refused.
    #[serde(default)]
    pub blocked: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blocked_by: Vec<RefusedBy>,
}

/// A machine's days, oldest first.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Activity {
    #[serde(default)]
    pub days: Vec<Day>,
    /// In use since then (seconds since the Unix epoch), while it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub busy_since: Option<u64>,
    /// When something in it was last in use (seconds since the Unix epoch).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_used: Option<u64>,
}

impl Activity {
    /// `day`'s totals, made when missing; none for a day already past what is
    /// kept. A newer day drops what falls out of the window.
    fn day(&mut self, day: DayNumber) -> Option<&mut Day> {
        let newest = self.days.last().map_or(day, |d| d.day.max(day));
        if day + KEPT_DAYS <= newest {
            return None;
        }
        let at = match self.days.binary_search_by_key(&day, |d| d.day) {
            Ok(at) => at,
            Err(at) => {
                self.days.insert(
                    at,
                    Day {
                        day,
                        ..Day::default()
                    },
                );
                self.trim(newest);
                // Trimming removes only days before `day`, which is kept.
                self.days.binary_search_by_key(&day, |d| d.day).ok()?
            }
        };
        self.days.get_mut(at)
    }

    /// Drops the days past [`KEPT_DAYS`] and the names past [`NAMED_DAYS`].
    fn trim(&mut self, newest: DayNumber) {
        self.days.retain(|d| d.day + KEPT_DAYS > newest);
        for d in &mut self.days {
            if d.day + NAMED_DAYS <= newest {
                d.blocked_by.clear();
            }
        }
    }

    pub fn add_active(&mut self, day: DayNumber, seconds: u64) {
        if let Some(d) = self.day(day) {
            d.active_s += seconds;
        }
    }

    pub fn add_traffic(&mut self, day: DayNumber, sent: u64, received: u64) {
        if let Some(d) = self.day(day) {
            d.sent += sent;
            d.received += received;
        }
    }

    pub fn add_blocked(&mut self, day: DayNumber, by: Refuser) {
        let Some(d) = self.day(day) else { return };
        d.blocked += 1;
        if let Some(named) = d.blocked_by.iter_mut().find(|r| r.by == by) {
            named.count += 1;
        } else if d.blocked_by.len() < NAMED_PER_DAY {
            d.blocked_by.push(RefusedBy { by, count: 1 });
        }
    }

    /// The days from `first` on.
    pub fn since(&self, first: DayNumber) -> impl Iterator<Item = &Day> {
        self.days.iter().filter(move |d| d.day >= first)
    }
}

#[cfg(test)]
#[path = "activity_tests.rs"]
mod tests;
