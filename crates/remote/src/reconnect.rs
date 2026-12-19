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

pub use crate::reverse::ReverseForward;

/// A tracked TCP `-L 127.0.0.1:<local_port>:127.0.0.1:<guest_port>` forward
/// scoped to a profile's local run `dir`, restored on SSH reconnect and cleaned up
/// by `unforward_dir` (ADR 0032).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TcpForward {
    pub dir: PathBuf,
    pub local_port: u16,
    pub guest_port: u16,
    pub forwarded_on: u64,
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
    /// Reverse forwards (VPS -> host `vault_proxy`), restored automatically on reconnect.
    pub reverse_forwards: Vec<ReverseForward>,
    /// Active TCP `-L` port forwards for `DirectHost` profiles, restored on reconnect.
    pub tcp_forwards: Vec<TcpForward>,
    /// PID of the currently verified `ControlMaster` `ssh` process, if known.
    pub master_pid: Option<u32>,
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
        self.master_pid = None;
    }

    /// The next attempt may be made at once (the person asked).
    pub fn try_now(&mut self) {
        self.next_try = None;
    }

    pub(crate) fn is_unopened(&self) -> bool {
        self.generation == 0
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
            Some(i) if self.forwards[i].1 == remote => {
                if self.forwarded_on[i] != self.generation || !local.exists() {
                    self.forwarded_on[i] = 0;
                    true
                } else {
                    false
                }
            }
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

    /// The forwards not yet set on this connection (or whose local socket vanished).
    pub fn pending(&self) -> Vec<(PathBuf, String)> {
        self.forwards
            .iter()
            .zip(&self.forwarded_on)
            .filter(|((local, _), on)| **on != self.generation || !local.exists())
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

    /// Remembers a reverse forward (`api-proxy`); true when it must be set on this connection.
    #[cfg(test)]
    pub fn want_reverse(&mut self, local: PathBuf, remote_run: String) -> bool {
        self.want_reverse_named(local, remote_run, crate::reverse::API_PROXY_NAME.to_owned())
    }

    /// Remembers a named reverse forward keyed by `(remote_run, name)`; true when it
    /// must be set on this connection.
    pub fn want_reverse_named(&mut self, local: PathBuf, remote_run: String, name: String) -> bool {
        match self
            .reverse_forwards
            .iter_mut()
            .find(|r| r.remote_run == remote_run && r.name == name)
        {
            Some(entry) if entry.local == local => entry.forwarded_on != self.generation,
            Some(entry) => {
                entry.local = local;
                entry.forwarded_on = 0;
                true
            }
            None => {
                self.reverse_forwards.push(ReverseForward {
                    name,
                    local,
                    remote_run,
                    active_remote: None,
                    active_local: None,
                    forwarded_on: 0,
                    sock_gen: 0,
                });
                true
            }
        }
    }

    /// Reverse forwards not yet attached on the current `ControlMaster` generation.
    pub fn pending_reverse(&self) -> Vec<ReverseForward> {
        self.reverse_forwards
            .iter()
            .filter(|r| r.forwarded_on != self.generation)
            .cloned()
            .collect()
    }

    pub fn set_reverse(
        &mut self,
        remote_run: &str,
        name: &str,
        active_remote: String,
        active_local: PathBuf,
        sock_gen: u64,
    ) {
        if let Some(entry) = self
            .reverse_forwards
            .iter_mut()
            .find(|r| r.remote_run == remote_run && r.name == name)
        {
            entry.active_remote = Some(active_remote);
            entry.active_local = Some(active_local);
            entry.forwarded_on = self.generation;
            entry.sock_gen = sock_gen;
        }
    }

    pub fn forget_reverse_named(&mut self, remote_run: &str, name: &str) -> Option<ReverseForward> {
        self.reverse_forwards
            .iter()
            .position(|r| r.remote_run == remote_run && r.name == name)
            .map(|i| self.reverse_forwards.remove(i))
    }

    pub fn forget_reverse_under(&mut self, dir: &std::path::Path) -> Vec<ReverseForward> {
        let mut removed = Vec::new();
        let mut i = 0;
        while i < self.reverse_forwards.len() {
            if self.reverse_forwards[i].local.starts_with(dir) {
                removed.push(self.reverse_forwards.remove(i));
            } else {
                i += 1;
            }
        }
        removed
    }

    /// Remembers a TCP `-L` port forward; returns `(needs_forward, replaced_local_port)`.
    pub fn want_tcp(&mut self, dir: PathBuf, local_port: u16, guest_port: u16) -> (bool, Option<u16>) {
        match self
            .tcp_forwards
            .iter_mut()
            .find(|t| t.dir == dir && t.guest_port == guest_port)
        {
            Some(entry) if entry.local_port == local_port => (entry.forwarded_on != self.generation, None),
            Some(entry) => {
                let old = entry.local_port;
                entry.local_port = local_port;
                entry.forwarded_on = 0;
                (true, Some(old))
            }
            None => {
                self.tcp_forwards.push(TcpForward {
                    dir,
                    local_port,
                    guest_port,
                    forwarded_on: 0,
                });
                (true, None)
            }
        }
    }

    /// TCP forwards not yet set on the current `ControlMaster` generation.
    pub fn pending_tcp(&self) -> Vec<(PathBuf, u16, u16)> {
        self.tcp_forwards
            .iter()
            .filter(|t| t.forwarded_on != self.generation)
            .map(|t| (t.dir.clone(), t.local_port, t.guest_port))
            .collect()
    }

    pub fn set_tcp(&mut self, dir: &std::path::Path, guest_port: u16) {
        if let Some(entry) = self
            .tcp_forwards
            .iter_mut()
            .find(|t| t.dir == dir && t.guest_port == guest_port)
        {
            entry.forwarded_on = self.generation;
        }
    }

    pub fn forget_tcp(&mut self, dir: &std::path::Path, guest_port: u16) -> Option<TcpForward> {
        self.tcp_forwards
            .iter()
            .position(|t| t.dir == dir && t.guest_port == guest_port)
            .map(|i| self.tcp_forwards.remove(i))
    }

    pub fn forget_tcp_under(&mut self, dir: &std::path::Path) -> Vec<TcpForward> {
        let mut removed = Vec::new();
        let mut i = 0;
        while i < self.tcp_forwards.len() {
            if self.tcp_forwards[i].dir.starts_with(dir) {
                removed.push(self.tcp_forwards.remove(i));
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
    fn a_failed_link_waits_then_forgets_on_success_and_sets_its_forwards_again() -> std::io::Result<()> {
        let dir = tempfile::tempdir()?;
        let local = dir.path().join("control.sock");
        std::fs::write(&local, b"")?;

        let t = Instant::now();
        let mut link = Link::default();
        link.opened();
        assert!(link.want(local.clone(), "/r/control.sock".into()));
        link.set(&local);
        assert!(!link.want(local.clone(), "/r/control.sock".into()), "set already");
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
        let removed = link.forget_under(dir.path());
        assert_eq!(removed.len(), 1);
        assert!(link.pending().is_empty());
        Ok(())
    }

    #[test]
    fn unopened_link_exposes_all_forwards_after_opened() -> std::io::Result<()> {
        let dir = tempfile::tempdir()?;
        let before = dir.path().join("before.sock");
        let after = dir.path().join("after.sock");
        std::fs::write(&before, b"")?;
        std::fs::write(&after, b"")?;

        let mut link = Link::default();
        assert!(link.is_unopened());
        assert!(link.want(before.clone(), "/r/before.sock".into()));
        assert!(link.want_reverse(dir.path().join("vault.sock"), "/r/run".into()));
        assert_eq!(link.want_tcp(dir.path().to_path_buf(), 8080, 3000), (true, None));

        link.opened();
        assert!(!link.is_unopened());
        assert!(link.want(after.clone(), "/r/after.sock".into()));

        assert_eq!(
            link.pending(),
            vec![(before, "/r/before.sock".into()), (after, "/r/after.sock".into()),]
        );
        assert_eq!(link.pending_reverse().len(), 1);
        assert_eq!(link.pending_tcp(), vec![(dir.path().to_path_buf(), 8080, 3000)]);
        Ok(())
    }

    #[test]
    fn missing_local_forward_reenters_pending_after_set() -> std::io::Result<()> {
        let dir = tempfile::tempdir()?;
        let local = dir.path().join("control.sock");
        std::fs::write(&local, b"")?;

        let mut link = Link::default();
        link.opened();
        assert!(link.want(local.clone(), "/r/control.sock".into()));
        link.set(&local);
        assert!(link.pending().is_empty());
        assert!(!link.want(local.clone(), "/r/control.sock".into()));

        std::fs::remove_file(&local)?;
        assert_eq!(link.pending(), vec![(local.clone(), "/r/control.sock".into())]);
        assert!(link.want(local, "/r/control.sock".into()));
        Ok(())
    }

    #[test]
    fn tcp_forwards_are_restored_on_reconnect_and_cleaned_by_forget_under() {
        let mut link = Link::default();
        link.opened();
        let dir = PathBuf::from("/run/m-abc");
        assert_eq!(link.want_tcp(dir.clone(), 8080, 3000), (true, None));
        link.set_tcp(&dir, 3000);
        assert!(link.pending_tcp().is_empty());

        // Overwriting local_port returns the old port so caller cancels it.
        assert_eq!(link.want_tcp(dir.clone(), 9090, 3000), (true, Some(8080)));
        link.set_tcp(&dir, 3000);
        // New SSH connection generation marks tracked TCP forwards pending again.
        link.opened();
        assert_eq!(link.pending_tcp(), vec![(dir.clone(), 9090, 3000)]);
        link.set_tcp(&dir, 3000);
        let removed = link.forget_tcp_under(&dir);
        assert_eq!(removed.len(), 1);
        assert_eq!(removed[0].local_port, 9090);
        assert!(link.pending_tcp().is_empty());
    }
}
