//! What the presets and the profile's own list refused, counted as the log is
//! read (each line once, when it is appended): by quarter hour, so «today» in any
//! time zone is a sum of whole buckets (every zone's midnight falls on a quarter
//! hour), the last two days kept.

use std::collections::{BTreeMap, HashMap};

use anclav_app::{Blocked, Refuser};

const BUCKET_S: f64 = 15.0 * 60.0;
/// Two days and the bucket that runs.
const KEPT: u64 = 2 * 24 * 4;

#[derive(Debug, Default)]
pub struct Tally(BTreeMap<u64, HashMap<Refuser, u64>>);

fn bucket(at: f64) -> u64 {
    // Seconds since the epoch: never negative, far from u64's end.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a time of the log, floored to its quarter hour"
    )]
    let b = (at.max(0.0) / BUCKET_S).floor() as u64;
    b
}

impl Tally {
    pub fn add(&mut self, at: f64, by: Refuser) {
        *self.0.entry(bucket(at)).or_default().entry(by).or_default() += 1;
        let newest = self.0.keys().next_back().copied().unwrap_or_default();
        while self.0.first_key_value().is_some_and(|(&b, _)| b + KEPT < newest) {
            self.0.pop_first();
        }
    }

    pub fn since(&self, since: f64) -> Blocked {
        let mut all: HashMap<&Refuser, u64> = HashMap::new();
        for counts in self.0.range(bucket(since)..).map(|(_, c)| c) {
            for (by, n) in counts {
                *all.entry(by).or_default() += n;
            }
        }
        // The most; between equals, the first by name, so it does not flicker.
        let most = all
            .iter()
            .max_by(|a, b| a.1.cmp(b.1).then_with(|| b.0.name().cmp(a.0.name())))
            .map(|(by, _)| (*by).clone());
        Blocked {
            count: all.values().sum(),
            most,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: f64 = 86_400.0;

    #[test]
    fn today_sums_its_quarter_hours_and_names_the_most() {
        let mut t = Tally::default();
        let midnight = 20_000.0 * DAY - 2.0 * 3600.0; // a zone two hours ahead
        t.add(midnight - 1.0, Refuser::Preset("codex".into()));
        for _ in 0..3 {
            t.add(midnight + 60.0, Refuser::Preset("claude-code".into()));
        }
        t.add(midnight + 7200.0, Refuser::Host("ads.example".into()));
        let today = t.since(midnight);
        assert_eq!(today.count, 4);
        assert_eq!(today.most, Some(Refuser::Preset("claude-code".into())));
        assert_eq!(t.since(midnight - DAY).count, 5);
        assert_eq!(Tally::default().since(midnight), Blocked::default());
    }

    #[test]
    fn only_two_days_are_kept() {
        let mut t = Tally::default();
        t.add(0.0, Refuser::Host("old.example".into()));
        t.add(3.0 * DAY, Refuser::Host("new.example".into()));
        assert_eq!(t.since(0.0).count, 1);
        assert_eq!(t.0.len(), 1);
    }
}
