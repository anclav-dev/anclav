//! One connection log file followed: the network's JSON lines read as they
//! are appended ([`Tail`]), turned into connections, the newest kept.

use std::collections::{HashMap, VecDeque};
use std::io;
use std::path::Path;

use anclav_app::{Connection, ConnectionOutcome, NotOut, Refuser};
use serde_json::Value;

use crate::tail::Tail;
use crate::tally::Tally;

/// The code of a line from a VMM too old to write one.
const UNKNOWN_WHY: &str = "unknown";

/// How much of the end of each file the first read takes: thousands of lines,
/// a fraction of a full file.
const TAIL_BYTES: u64 = 512 * 1024;
/// Rows kept per file between reads: more than anyone is shown (the app's
/// page: 200).
pub const KEPT_ROWS: usize = 1000;

/// A line's code (`why`) and preset; a line of an older VMM has neither.
fn not_out(v: &Value) -> NotOut {
    NotOut {
        why: v["why"].as_str().unwrap_or(UNKNOWN_WHY).to_owned(),
        preset: v["preset"].as_str().map(str::to_owned),
        hop: v["hop"].as_str().map(str::to_owned),
    }
}

fn str_of(v: &Value, key: &str) -> String {
    v[key].as_str().unwrap_or_default().to_owned()
}

/// One log file's rows in the order they were logged, the newest [`KEPT_ROWS`].
#[derive(Debug)]
pub struct LogFile {
    tail: Tail,
    pub rows: VecDeque<Connection>,
    /// The number of the first row kept; every row gets the next number.
    first: u64,
    /// Open connections by their id in the log, to the number of their row.
    open: HashMap<u64, u64>,
    /// What the presets and the profile's own list refused, every line read
    /// counted (not only the rows kept); a file that starts over keeps it.
    pub blocked: Tally,
}

/// What refused a line's connection when the person's settings did: a preset
/// or the profile's own list (the host, without a port).
fn refuser(not: &NotOut, dest: &str) -> Option<Refuser> {
    match not.why.as_str() {
        "blockedByPreset" => not.preset.clone().map(Refuser::Preset),
        "blockedByList" => {
            let host = dest.rsplit_once(':').map_or(dest, |(h, _)| h);
            Some(Refuser::Host(host.to_owned()))
        }
        _ => None,
    }
}

impl LogFile {
    pub fn new() -> Self {
        Self {
            tail: Tail::new(TAIL_BYTES),
            rows: VecDeque::new(),
            first: 0,
            open: HashMap::new(),
            blocked: Tally::default(),
        }
    }

    /// Reads what the file gained; one that started over replaces the rows.
    pub fn follow(&mut self, path: &Path) -> io::Result<()> {
        let piece = self.tail.read(path)?;
        if piece.restarted {
            self.first += self.rows.len() as u64;
            self.rows.clear();
            self.open.clear();
        }
        for line in piece.lines.lines() {
            self.add(line);
        }
        let extra = self.rows.len().saturating_sub(KEPT_ROWS);
        if extra > 0 {
            self.rows.drain(..extra);
            self.first += extra as u64;
            let first = self.first;
            self.open.retain(|_, row| *row >= first);
        }
        Ok(())
    }

    /// A `close` fills in the bytes of the `connect` with its id before it.
    fn add(&mut self, line: &str) {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            return;
        };
        let at = v["time"].as_f64().unwrap_or_default();
        let outcome = match v["event"].as_str() {
            Some("connect") => {
                if let Some(id) = v["id"].as_u64() {
                    self.open.insert(id, self.first + self.rows.len() as u64);
                }
                ConnectionOutcome::Allowed {
                    sent: 0,
                    received: 0,
                    open: true,
                }
            }
            Some("close") => {
                let row = v["id"].as_u64().and_then(|id| self.open.remove(&id));
                if let Some(c) = row
                    .and_then(|n| n.checked_sub(self.first))
                    .and_then(|d| usize::try_from(d).ok())
                    .and_then(|i| self.rows.get_mut(i))
                {
                    c.outcome = ConnectionOutcome::Allowed {
                        sent: v["sent"].as_u64().unwrap_or_default(),
                        received: v["received"].as_u64().unwrap_or_default(),
                        open: false,
                    };
                }
                return;
            }
            Some("fail") => ConnectionOutcome::Failed(not_out(&v)),
            Some("refuse") => ConnectionOutcome::Refused(not_out(&v)),
            _ => return,
        };
        let dest = str_of(&v, "dest");
        if let ConnectionOutcome::Refused(not) = &outcome
            && let Some(by) = refuser(not, &dest)
        {
            self.blocked.add(at, by);
        }
        self.rows.push_back(Connection { at, dest, outcome });
    }
}
