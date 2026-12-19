//! The connection log: what the machine sent where, so the person can see it. One
//! JSON line per connection opened, closed or failed (`net.log`), and per refusal
//! (`net-refused.log`, limited). Never payloads, never a proxy's credentials.
//! Lines go through a bounded queue to a thread of their own (`writer`), so a slow
//! disk never holds up the network; lines the queue had no room for are counted.

mod writer;

use std::io;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, SyncSender, TrySendError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::why::{Hop, Why};

pub use writer::ROTATE_AT;
use writer::{Files, Msg, Writer};

/// The refusals' file, next to the connections' one.
pub const REFUSALS_FILE: &str = "net-refused.log";
/// Lines waiting for the writer at most.
const QUEUE: usize = 4096;
/// Days the log keeps its lines in tests.
#[cfg(test)]
const DEFAULT_KEEP_DAYS: u32 = 7;
const DAY: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry<'a> {
    /// The exit connected; bytes follow in the matching `close`.
    Connect {
        id: u64,
        proto: &'a str,
        dest: &'a str,
        exit: &'a str,
    },
    /// Something about the exit itself (a tunnel coming up or going down).
    Exit { exit: &'a str, state: &'a str },
    /// Things counted rather than listed (queries, flows over a limit).
    Tally { what: &'a str, count: u64 },
    /// `reset`: the connection ended by a reset (from the guest, the exit, or a
    /// deadline) rather than by both sides closing.
    Close {
        id: u64,
        sent: u64,
        received: u64,
        reset: bool,
    },
    /// Refused here, before anything left the host.
    Refuse {
        proto: &'a str,
        dest: &'a str,
        why: &'a Why,
    },
    /// The exit (or entry hop) could not connect. `reason`: the log's English,
    /// with the system's words.
    Fail {
        dest: &'a str,
        exit: &'a str,
        why: &'a Why,
        reason: &'a str,
        hop: Option<Hop>,
    },
}

impl Entry<'_> {
    fn to_json(&self, time: f64) -> Value {
        match *self {
            Self::Connect {
                id,
                proto,
                dest,
                exit,
            } => {
                json!({"time": time, "event": "connect", "id": id, "proto": proto, "dest": dest, "exit": exit})
            }
            Self::Exit { exit, state } => {
                json!({"time": time, "event": "exit", "exit": exit, "state": state})
            }
            Self::Tally { what, count } => {
                json!({"time": time, "event": "tally", "what": what, "count": count})
            }
            Self::Close {
                id,
                sent,
                received,
                reset,
            } => {
                json!({"time": time, "event": "close", "id": id, "sent": sent, "received": received, "reset": reset})
            }
            Self::Refuse { proto, dest, why } => with_why(
                json!({"time": time, "event": "refuse", "proto": proto, "dest": dest, "reason": why.to_string()}),
                why,
            ),
            Self::Fail {
                dest,
                exit,
                why,
                reason,
                hop,
            } => {
                let mut line = with_why(
                    json!({"time": time, "event": "fail", "dest": dest, "exit": exit, "reason": reason}),
                    why,
                );
                if let Some(hop) = hop.or_else(|| why.hop()) {
                    line["hop"] = json!(hop.as_str());
                }
                line
            }
        }
    }
}

/// Asks the log's thread to write out everything queued so far, and waits.
#[derive(Debug, Clone)]
pub struct LogFlush(SyncSender<Msg>);

impl LogFlush {
    /// True once written; false after `timeout` (or when the log is gone).
    pub fn flush(&self, timeout: Duration) -> bool {
        let (done, wait) = mpsc::channel();
        let deadline = Instant::now() + timeout;
        let mut msg = Msg::Flush(done);
        loop {
            match self.0.try_send(msg) {
                Ok(()) => break,
                Err(TrySendError::Full(m)) if Instant::now() < deadline => {
                    msg = m;
                    std::thread::sleep(Duration::from_millis(1));
                }
                Err(_) => return false,
            }
        }
        wait.recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .is_ok()
    }
}

/// What the log counts as lines come, for a tally kept elsewhere (the
/// machine's days): never where a connection went, except the name a refusal
/// was for.
#[derive(Debug, Clone, Copy)]
pub enum Counted<'a> {
    /// A connection closed after these bytes went out through the exit and came back.
    Closed { sent: u64, received: u64 },
    /// A connection refused here, before anything left the host.
    Refused { dest: &'a str, why: &'a Why },
}

/// Told each [`Counted`] as it is logged, on the network's thread: it must be quick.
pub type CountedSink = Box<dyn Fn(Counted<'_>) + Send + Sync>;

struct Sink(CountedSink);

impl std::fmt::Debug for Sink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CountedSink")
    }
}

#[derive(Debug)]
pub struct ConnLog {
    lines: Option<SyncSender<Msg>>,
    dropped: Arc<AtomicU64>,
    writer: Option<JoinHandle<()>>,
    counted: Option<Sink>,
}

impl ConnLog {
    /// `path` is the connections' file; refusals go to [`REFUSALS_FILE`] beside it.
    #[cfg(test)]
    pub fn open(path: &Path) -> io::Result<Self> {
        Self::with_limit(path, ROTATE_AT, DEFAULT_KEEP_DAYS)
    }

    /// As `open`, keeping lines for `keep_days` (old ones go at start, and at most hourly while lines come).
    #[cfg(test)]
    pub fn open_keeping(path: &Path, keep_days: u32) -> io::Result<Self> {
        Self::with_limit(path, ROTATE_AT, keep_days)
    }

    /// Opens the connection and refusal logs, rotating each file past `rotate_at` bytes
    /// (falling back to [`ROTATE_AT`] when zero) and pruning lines older than `keep_days`.
    pub fn with_limit(path: &Path, rotate_at: u64, keep_days: u32) -> io::Result<Self> {
        let rotate_at = if rotate_at == 0 { ROTATE_AT } else { rotate_at };
        let keep = DAY * keep_days.max(1);
        let files = Files {
            connections: Writer::open(path, rotate_at)?,
            refusals: Writer::open(&path.with_file_name(REFUSALS_FILE), rotate_at)?,
        };
        let (tx, rx) = mpsc::sync_channel(QUEUE);
        let dropped = Arc::new(AtomicU64::new(0));
        let counter = Arc::clone(&dropped);
        let writer = std::thread::Builder::new()
            .name("net-log".into())
            .spawn(move || writer::serve(files, &rx, &counter, keep))?;
        Ok(Self {
            lines: Some(tx),
            dropped,
            writer: Some(writer),
            counted: None,
        })
    }

    /// From now on, tells `sink` what each line counts.
    pub fn count_with(&mut self, sink: CountedSink) {
        self.counted = Some(Sink(sink));
    }

    pub fn flusher(&self) -> Option<LogFlush> {
        self.lines.clone().map(LogFlush)
    }

    pub fn record(&self, entry: &Entry<'_>) {
        if let Some(Sink(sink)) = &self.counted {
            match *entry {
                Entry::Close { sent, received, .. } => sink(Counted::Closed { sent, received }),
                Entry::Refuse { dest, why, .. } => sink(Counted::Refused { dest, why }),
                _ => {}
            }
        }
        let json = entry.to_json(writer::now_s());
        let msg = match entry {
            Entry::Refuse { why, .. } => Msg::Refusal {
                reason: why.to_string(),
                json,
            },
            _ => Msg::Line(json),
        };
        if let Some(tx) = &self.lines
            && tx.try_send(msg).is_err()
        {
            self.dropped.fetch_add(1, Ordering::Relaxed);
        }
    }
}

/// A line with the code the app words (`why`) and the preset that refused it.
fn with_why(mut line: Value, why: &Why) -> Value {
    line["why"] = json!(why.code());
    if let Some(preset) = why.preset() {
        line["preset"] = json!(preset);
    }
    line
}

/// Writes what is queued before the network goes away.
impl Drop for ConnLog {
    fn drop(&mut self) {
        drop(self.lines.take());
        if let Some(w) = self.writer.take() {
            let _ = w.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(path: &Path) -> Vec<Value> {
        std::fs::read_to_string(path)
            .unwrap_or_default()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }

    const PRIVATE: Why = Why::Policy(crate::policy::Refusal::PrivateNetwork);

    fn refuse(dest: &str) -> Entry<'_> {
        Entry::Refuse {
            proto: "tcp",
            dest,
            why: &PRIVATE,
        }
    }

    #[test]
    fn connections_and_refusals_go_to_their_own_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("net.log");
        let log = ConnLog::open(&path).unwrap();
        log.record(&Entry::Connect {
            id: 1,
            proto: "tcp",
            dest: "example.com:443",
            exit: "system",
        });
        log.record(&refuse("169.254.169.254:80"));
        log.record(&Entry::Close {
            id: 1,
            sent: 10,
            received: 20,
            reset: false,
        });
        assert!(log.flusher().unwrap().flush(Duration::from_secs(1)));
        let conns = lines(&path);
        assert_eq!(conns.len(), 2);
        assert_eq!(conns[0]["dest"], "example.com:443");
        assert_eq!(conns[1]["received"], 20);
        assert!(conns[0]["time"].as_f64().unwrap() > 1.0e9);
        let refused = lines(&dir.path().join(REFUSALS_FILE));
        assert_eq!(refused[0]["event"], "refuse");
    }

    #[test]
    fn every_close_and_refusal_is_counted_even_past_the_written_limit() {
        let dir = tempfile::tempdir().unwrap();
        let mut log = ConnLog::open(&dir.path().join("net.log")).unwrap();
        let seen = Arc::new(std::sync::Mutex::new((0_u64, 0_u64)));
        let s = Arc::clone(&seen);
        log.count_with(Box::new(move |c| {
            let mut s = s.lock().unwrap();
            match c {
                Counted::Closed { sent, received } => s.0 += sent + received,
                Counted::Refused { .. } => s.1 += 1,
            }
        }));
        for _ in 0..50 {
            log.record(&refuse("a.lan:80"));
        }
        log.record(&Entry::Close {
            id: 1,
            sent: 3,
            received: 4,
            reset: false,
        });
        assert_eq!(*seen.lock().unwrap(), (7, 50));
    }

    #[test]
    fn a_flood_of_refusals_is_cut_and_counted_whatever_the_names() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("net.log");
        let log = ConnLog::open(&path).unwrap();
        for i in 0..100 {
            // Two names in turn: no line is the same as the one before.
            log.record(&refuse(if i % 2 == 0 { "a.lan:80" } else { "b.lan:80" }));
        }
        log.record(&Entry::Close {
            id: 1,
            sent: 0,
            received: 0,
            reset: false,
        });
        drop(log);
        let refused = lines(&dir.path().join(REFUSALS_FILE));
        assert_eq!(refused.len(), 21, "20 written, then one count");
        assert_eq!(refused[20]["suppressed"], 80);
        assert_eq!(lines(&path).len(), 1, "the close is not pushed out");
    }

    #[test]
    fn a_full_log_moves_aside_once() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("net.log");
        let log = ConnLog::with_limit(&path, 300, DEFAULT_KEEP_DAYS).unwrap();
        for id in 0..20 {
            log.record(&Entry::Close {
                id,
                sent: 1,
                received: 2,
                reset: false,
            });
        }
        drop(log);
        let now = std::fs::metadata(&path).unwrap().len();
        let before = std::fs::metadata(dir.path().join("net.log.1")).unwrap().len();
        assert!(now <= 300 && before <= 300, "{now} {before}");
    }

    #[test]
    fn lines_older_than_the_retention_are_moved_aside_then_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("net.log");
        let old = json!({"time": writer::now_s() - 10.0 * 86_400.0, "event": "close"});
        std::fs::write(&path, format!("{old}\n")).unwrap();
        drop(ConnLog::open(&path).unwrap());
        assert!(dir.path().join("net.log.1").exists(), "the old file moved aside");
        assert!(lines(&path).is_empty());
    }
}
