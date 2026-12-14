//! Opening a server's connection again after it dropped (ADR 0019, Phase 3):
//! never sooner than the back-off allows (1, 2, 5, 10, 30 s, then every 30 s),
//! so a server that is away is not knocked on at every status read; and the
//! forwarded sockets set again on the new connection, the same way.

use std::path::PathBuf;
use std::time::{Duration, Instant};

/// The waits after the 1st, 2nd, … failed attempt in a row; the last repeats.
const BACKOFF_S: [u64; 5] = [1, 2, 5, 10, 30];

/// How long to wait after `failures` failed attempts in a row.
pub fn backoff(failures: u32) -> Duration {
    let i = usize::try_from(failures.saturating_sub(1)).unwrap_or(usize::MAX);
    Duration::from_secs(BACKOFF_S[i.min(BACKOFF_S.len() - 1)])
}

/// One server's connection as the app last saw it.
#[derive(Debug, Default)]
pub struct Link {
    /// Failed attempts in a row, and when the next may be made.
    failures: u32,
    next_try: Option<Instant>,
    /// What the last failure said (which part, why), told again while waiting.
    pub last_error: Option<(anclav_domain::ServerHop, String)>,
    /// Sockets forwarded from the server: (here, there). Set again on every
    /// new connection.
    pub forwards: Vec<(PathBuf, String)>,
    /// Bumped each time the connection is opened anew, so a forward is set
    /// once per connection.
    pub generation: u64,
    /// The generation each forward was last set on.
    pub forwarded_on: Vec<u64>,
}

impl Link {
    /// How long until another attempt may be made; `None`: now.
    pub fn wait(&self, now: Instant) -> Option<Duration> {
        self.next_try
            .and_then(|t| t.checked_duration_since(now))
            .filter(|d| !d.is_zero())
    }

    pub fn failed(&mut self, now: Instant, why: (anclav_domain::ServerHop, String)) {
        self.failures = self.failures.saturating_add(1);
        self.next_try = Some(now + backoff(self.failures));
        self.last_error = Some(why);
    }

    /// The next attempt may be made at once (the person asked).
    pub fn try_now(&mut self) {
        self.next_try = None;
    }

    pub fn opened(&mut self) {
        self.failures = 0;
        self.next_try = None;
        self.last_error = None;
        self.generation += 1;
    }

    /// Remembers a forward; true when it must be set on this connection.
    pub fn want(&mut self, local: PathBuf, remote: String) -> bool {
        match self.forwards.iter().position(|(l, _)| *l == local) {
            Some(i) if self.forwards[i].1 == remote => self.forwarded_on[i] != self.generation,
            Some(i) => {
                self.forwards[i].1 = remote;
                self.forwarded_on[i] = 0;
                true
            }
            None => {
                self.forwards.push((local, remote));
                self.forwarded_on.push(0);
                true
            }
        }
    }

    pub fn set(&mut self, local: &std::path::Path) {
        if let Some(i) = self.forwards.iter().position(|(l, _)| l == local) {
            self.forwarded_on[i] = self.generation;
        }
    }

    /// The forwards not yet set on this connection.
    pub fn pending(&self) -> Vec<(PathBuf, String)> {
        self.forwards
            .iter()
            .zip(&self.forwarded_on)
            .filter(|(_, on)| **on != self.generation)
            .map(|(f, _)| f.clone())
            .collect()
    }

    /// Removes every tracked forward whose local socket lives under `dir` and
    /// returns the removed `(local, remote)` pairs.
    pub fn forget_under(&mut self, dir: &std::path::Path) -> Vec<(PathBuf, String)> {
        let mut removed = Vec::new();
        let mut i = 0;
        while i < self.forwards.len() {
            if self.forwards[i].0.starts_with(dir) {
                removed.push(self.forwards.remove(i));
                self.forwarded_on.remove(i);
            } else {
                i += 1;
            }
        }
        removed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anclav_domain::ServerHop;

    #[test]
    fn retries_back_off_to_every_thirty_seconds() {
        let waits: Vec<u64> = (1..=7).map(|n| backoff(n).as_secs()).collect();
        assert_eq!(waits, [1, 2, 5, 10, 30, 30, 30]);
    }

    #[test]
    fn a_failed_link_waits_then_forgets_on_success_and_sets_its_forwards_again() {
        let t = Instant::now();
        let mut link = Link::default();
        link.opened();
        assert!(link.want("/l/control.sock".into(), "/r/control.sock".into()));
        link.set(std::path::Path::new("/l/control.sock"));
        assert!(
            !link.want("/l/control.sock".into(), "/r/control.sock".into()),
            "set already"
        );
        link.failed(t, (ServerHop::Server, "gone".into()));
        link.failed(t, (ServerHop::Server, "gone".into()));
        assert_eq!(link.wait(t), Some(Duration::from_secs(2)));
        assert_eq!(link.wait(t + Duration::from_secs(3)), None);
        link.opened();
        assert_eq!(link.wait(t), None);
        assert_eq!(
            link.pending().len(),
            1,
            "a new connection needs its forwards again"
        );
        let removed = link.forget_under(std::path::Path::new("/l"));
        assert_eq!(removed.len(), 1);
        assert!(link.pending().is_empty());
    }
}
