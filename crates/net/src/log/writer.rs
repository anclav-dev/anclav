//! The log's own thread: two files, each rotated, and a limit on refusals.
//!
//! Connections (connect, close, fail, the exit's state) and refusals go to separate
//! files, so a guest that hammers a refused address can never push the record of
//! its real connections out. Refusals are limited per reason; beyond the limit they
//! are counted and the count written when the window ends.
//!
//! The thread sleeps until a line comes: a timer runs only while a window of
//! refusals is open, so an idle machine's log never wakes the host.

use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

/// Past this size a file moves to `<name>.1` (replacing the one before) and starts
/// again, so each never takes more than twice this.
pub const ROTATE_AT: u64 = 5 * 1024 * 1024;
/// Refusals of one reason written per window; the rest are counted.
const REFUSALS_PER_WINDOW: u32 = 20;
const WINDOW: Duration = Duration::from_secs(10);
/// How often old lines are looked for while lines are written (and at start).
const PRUNE_EVERY: Duration = Duration::from_secs(60 * 60);

pub enum Msg {
    Line(Value),
    Refusal {
        reason: String,
        json: Value,
    },
    /// Answered once everything sent before it is written.
    Flush(Sender<()>),
}

/// One file: appends, and rotates when full.
#[derive(Debug)]
pub struct Writer {
    path: PathBuf,
    file: File,
    size: u64,
    rotate_at: u64,
}

fn open_append(path: &Path) -> io::Result<File> {
    OpenOptions::new().create(true).append(true).open(path)
}

impl Writer {
    pub fn open(path: &Path, rotate_at: u64) -> io::Result<Self> {
        let file = open_append(path)?;
        Ok(Self {
            size: file.metadata()?.len(),
            path: path.to_owned(),
            file,
            rotate_at,
        })
    }

    fn older_path(&self) -> PathBuf {
        let mut old = self.path.clone().into_os_string();
        old.push(".1");
        PathBuf::from(old)
    }

    /// Keeps lines for about `keep`: the previous file goes once its newest line is
    /// older; the current one moves aside once its oldest line is.
    pub fn prune(&mut self, keep: Duration) {
        let older = self.older_path();
        let stale = |p: &Path| {
            std::fs::metadata(p)
                .and_then(|m| m.modified())
                .is_ok_and(|t| t.elapsed().is_ok_and(|age| age > keep))
        };
        if stale(&older) {
            let _ = std::fs::remove_file(&older);
        }
        let first_line_time = File::open(&self.path)
            .ok()
            .and_then(|file| {
                let mut reader = BufReader::new(file.take(64 * 1024));
                let mut first = String::new();
                let n = reader.read_line(&mut first).ok()?;
                (n > 0).then_some(first)
            })
            .and_then(|l| serde_json::from_str::<Value>(l.trim_end()).ok())
            .and_then(|v| v["time"].as_f64());
        if first_line_time.is_some_and(|t| now_s() - t > keep.as_secs_f64()) {
            let _ = self.rotate();
        }
    }

    fn rotate(&mut self) -> io::Result<()> {
        std::fs::rename(&self.path, self.older_path())?;
        self.file = open_append(&self.path)?;
        self.size = 0;
        Ok(())
    }

    /// A full disk must not take the network down, so a failed write is dropped.
    pub fn write(&mut self, json: &Value) {
        let mut line = json.to_string();
        line.push('\n');
        if self.size + line.len() as u64 > self.rotate_at && self.rotate().is_err() {
            return;
        }
        if self.file.write_all(line.as_bytes()).is_ok() {
            self.size += line.len() as u64;
        }
    }
}

pub fn now_s() -> f64 {
    let since_epoch = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    // Milliseconds are enough to order the lines.
    (since_epoch.as_secs_f64() * 1000.0).round() / 1000.0
}

/// Refusals of one reason in the current window.
#[derive(Default)]
struct Budget {
    written: u32,
    suppressed: u64,
}

pub struct Files {
    pub connections: Writer,
    pub refusals: Writer,
}

/// Writes until every sender is gone. `dropped` counts lines the queue had no room
/// for; they are reported in the connections file.
pub fn serve(mut f: Files, lines: &Receiver<Msg>, dropped: &Arc<AtomicU64>, keep: Duration) {
    let mut budgets: HashMap<String, Budget> = HashMap::new();
    let mut window = Instant::now();
    let mut pruned = Instant::now();
    f.connections.prune(keep);
    f.refusals.prune(keep);
    loop {
        // A window is open while it has refusals; only then is there a deadline.
        let msg = if budgets.is_empty() {
            lines.recv().map_err(|_| RecvTimeoutError::Disconnected)
        } else {
            lines.recv_timeout((window + WINDOW).saturating_duration_since(Instant::now()))
        };
        if pruned.elapsed() >= PRUNE_EVERY {
            pruned = Instant::now();
            f.connections.prune(keep);
            f.refusals.prune(keep);
        }
        let lost = dropped.swap(0, Ordering::Relaxed);
        if lost > 0 {
            f.connections
                .write(&json!({"time": now_s(), "event": "dropped", "lines": lost}));
        }
        if !budgets.is_empty() && window.elapsed() >= WINDOW {
            close_window(&mut f.refusals, &mut budgets);
        }
        match msg {
            Ok(Msg::Line(json)) => f.connections.write(&json),
            Ok(Msg::Refusal { reason, json }) => {
                if budgets.is_empty() {
                    window = Instant::now();
                }
                let b = budgets.entry(reason).or_default();
                if b.written < REFUSALS_PER_WINDOW {
                    b.written += 1;
                    f.refusals.write(&json);
                } else {
                    b.suppressed += 1;
                }
            }
            Ok(Msg::Flush(done)) => {
                close_window(&mut f.refusals, &mut budgets);
                let _ = done.send(());
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                close_window(&mut f.refusals, &mut budgets);
                return;
            }
        }
    }
}

fn close_window(w: &mut Writer, budgets: &mut HashMap<String, Budget>) {
    for (reason, b) in budgets.drain() {
        if b.suppressed > 0 {
            w.write(
                &json!({"time": now_s(), "event": "refuse", "reason": reason, "suppressed": b.suppressed}),
            );
        }
    }
}
