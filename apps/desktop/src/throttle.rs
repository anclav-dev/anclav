//! At most one word per key in a while: a busy machine's connection log grows
//! many times a second, and each word makes the page read the list again. A
//! change within the wait is told once when the wait is over, never lost.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

#[derive(Debug)]
pub struct Throttle {
    every: Duration,
    /// When each key was last told, while that is less than `every` ago.
    told: HashMap<String, Instant>,
    /// Keys that changed again within their wait.
    waiting: HashSet<String>,
}

impl Throttle {
    pub fn new(every: Duration) -> Self {
        Self {
            every,
            told: HashMap::new(),
            waiting: HashSet::new(),
        }
    }

    /// `key` changed at `now`: whether to tell it now (else it waits).
    pub fn note(&mut self, key: &str, now: Instant) -> bool {
        match self.told.get(key) {
            Some(at) if now.duration_since(*at) < self.every => {
                self.waiting.insert(key.to_owned());
                false
            }
            _ => {
                self.told.insert(key.to_owned(), now);
                true
            }
        }
    }

    /// Keys whose wait is over at `now`: to tell now.
    pub fn due(&mut self, now: Instant) -> Vec<String> {
        let every = self.every;
        self.told.retain(|_, at| now.duration_since(*at) < every);
        let due: Vec<String> = self
            .waiting
            .iter()
            .filter(|k| !self.told.contains_key(*k))
            .cloned()
            .collect();
        for key in &due {
            self.waiting.remove(key);
            self.told.insert(key.clone(), now);
        }
        due
    }

    /// When the next waiting key is due.
    pub fn next(&self) -> Option<Instant> {
        self.waiting
            .iter()
            .filter_map(|k| self.told.get(k))
            .min()
            .map(|at| *at + self.every)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EVERY: Duration = Duration::from_secs(1);

    #[test]
    fn a_key_is_told_at_most_once_a_while_and_the_last_change_is_never_lost() {
        let t0 = Instant::now();
        let mut t = Throttle::new(EVERY);
        assert!(t.note("work", t0));
        assert!(t.note("other", t0), "keys wait on their own");
        for ms in [10, 200, 900] {
            assert!(!t.note("work", t0 + Duration::from_millis(ms)));
        }
        assert_eq!(t.next(), Some(t0 + EVERY));
        assert!(t.due(t0 + Duration::from_millis(999)).is_empty());
        assert_eq!(t.due(t0 + EVERY), ["work"], "three changes, one word");
        assert_eq!(t.next(), None);
        assert!(t.due(t0 + EVERY * 3).is_empty(), "nothing waits");
        assert!(t.note("work", t0 + EVERY * 3));
    }
}
