//! Every process a run started, so all of it ends with the run ([ADR 0030]).
//!
//! A run gets its own process group, killed as a whole. A program may leave that
//! group (`setpgid`, a shell's job control, `setsid`), so the run's descendants are
//! also followed through the process table while it runs (parent by parent,
//! about once a second, and once more at its end) and killed with the group. Each
//! is remembered with its start time and killed only while that still matches,
//! so a process number reused by something else is never touched. A process that
//! leaves its parent between two looks is not followed: this ends what an honest
//! build leaves behind, it does not contain a program that means to stay. One
//! that keeps the run's output open is found through the pipes instead
//! ([`crate::runner_drain`]).

use std::collections::HashMap;
use std::process::{Command, Stdio};

use rustix::process::{Pid, Signal, kill_process, kill_process_group};

/// The process table: number, parent, group and start time of every process.
const PS: &str = "/bin/ps";
const PS_ARGS: [&str; 3] = ["-A", "-o", "pid=,ppid=,pgid=,lstart="];

/// One row of the process table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Row {
    pub(crate) pid: i32,
    pub(crate) ppid: i32,
    pub(crate) pgid: i32,
    pub(crate) started: String,
}

/// The processes one run started, by number with their start time.
#[derive(Debug)]
pub(crate) struct Descendants {
    root: i32,
    known: HashMap<i32, String>,
}

impl Descendants {
    /// Follows what the process `root` (a group leader) starts.
    pub(crate) fn of(root: u32) -> Self {
        Self {
            root: i32::try_from(root).unwrap_or(i32::MAX),
            known: HashMap::new(),
        }
    }

    /// Looks at the process table and remembers the run's new descendants.
    pub(crate) fn observe(&mut self) {
        if let Some(rows) = table() {
            self.learn(&rows);
        }
    }

    /// Kills the run's group and every descendant still running (looked up once more first).
    pub(crate) fn kill_all(&mut self) {
        let rows = table().unwrap_or_default();
        self.learn(&rows);
        kill_group(self.root);
        for row in &rows {
            if row.pid != self.root && self.known.get(&row.pid) == Some(&row.started) {
                if let Some(pid) = Pid::from_raw(row.pid) {
                    let _ = kill_process(pid, Signal::KILL);
                }
                kill_group(row.pgid_of_own_group());
            }
        }
    }

    /// Adds every row in the run's group or whose parent is the run or a known descendant.
    pub(crate) fn learn(&mut self, rows: &[Row]) {
        loop {
            let mut grew = false;
            for row in rows {
                let ours =
                    row.pgid == self.root || row.ppid == self.root || self.known.contains_key(&row.ppid);
                if ours && row.pid != self.root && !self.known.contains_key(&row.pid) {
                    self.known.insert(row.pid, row.started.clone());
                    grew = true;
                }
            }
            if !grew {
                return;
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn knows(&self, pid: i32) -> bool {
        self.known.contains_key(&pid)
    }
}

impl Row {
    /// The group this process leads, if it leads one (a descendant that made its own).
    fn pgid_of_own_group(&self) -> i32 {
        if self.pgid == self.pid { self.pid } else { 0 }
    }
}

fn kill_group(pgid: i32) {
    if pgid > 1
        && let Some(pgid) = Pid::from_raw(pgid)
    {
        let _ = kill_process_group(pgid, Signal::KILL);
    }
}

/// Comparable UTC start timestamp (Unix seconds) parsed from `ps -o lstart=`
/// (`LC_ALL=C`, `TZ=UTC`): `Www Mmm DD HH:MM:SS YYYY`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct StartTime(i64);

impl StartTime {
    /// Constructs a timestamp from UTC Unix seconds.
    pub(crate) const fn from_unix_secs(secs: i64) -> Self {
        Self(secs)
    }

    /// UTC Unix seconds of this timestamp.
    pub(crate) const fn as_unix_secs(self) -> i64 {
        self.0
    }

    /// Advances this timestamp by `secs` seconds (saturating).
    pub(crate) fn add_secs(self, secs: u64) -> Self {
        Self(self.0.saturating_add(i64::try_from(secs).unwrap_or(i64::MAX)))
    }

    /// Parses a `ps -o lstart=` value (`LC_ALL=C`, `TZ=UTC`): `Www Mmm DD HH:MM:SS YYYY`.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let mut words = text.split_whitespace();
        let _dow = words.next()?;
        let month: i64 = match words.next()? {
            "Jan" => 1,
            "Feb" => 2,
            "Mar" => 3,
            "Apr" => 4,
            "May" => 5,
            "Jun" => 6,
            "Jul" => 7,
            "Aug" => 8,
            "Sep" => 9,
            "Oct" => 10,
            "Nov" => 11,
            "Dec" => 12,
            _ => return None,
        };
        let day: i64 = words.next()?.parse().ok()?;
        let clock = words.next()?;
        let year: i64 = words.next()?.parse().ok()?;
        if words.next().is_some() || !(1..=31).contains(&day) || !(1970..=9999).contains(&year) {
            return None;
        }
        let mut hms = clock.split(':');
        let hour: i64 = hms.next()?.parse().ok()?;
        let minute: i64 = hms.next()?.parse().ok()?;
        let second: i64 = hms.next()?.parse().ok()?;
        if hms.next().is_some()
            || !(0..=23).contains(&hour)
            || !(0..=59).contains(&minute)
            || !(0..=60).contains(&second)
        {
            return None;
        }
        // Howard Hinnant's civil-to-days algorithm (UTC Gregorian calendar).
        let y = year - i64::from(month <= 2);
        let era = y.div_euclid(400);
        let yoe = y.rem_euclid(400);
        let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        let days = era * 146_097 + doe - 719_468;
        Some(Self(days * 86_400 + hour * 3_600 + minute * 60 + second))
    }
}

/// Reads `pid`'s exact `lstart` (`LC_ALL=C`, `TZ=UTC`), returning `None` if
/// unavailable or unparseable.
pub(crate) fn process_start_time(pid: u32) -> Option<StartTime> {
    let out = crate::runner_drain::bounded_output(
        Command::new(PS).args(["-o", "lstart=", "-p", &pid.to_string()]),
        crate::runner_drain::TOOL_DEADLINE,
    );
    StartTime::parse(&out)
}

/// The process table now, `None` when it could not be read.
fn table() -> Option<Vec<Row>> {
    let out = Command::new(PS)
        .args(PS_ARGS)
        .env_clear()
        .env("LC_ALL", "C")
        .env("TZ", "UTC")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| parse(&String::from_utf8_lossy(&out.stdout)))
}

/// Rows of `ps -o pid=,ppid=,pgid=,lstart=` output; malformed lines are skipped.
pub(crate) fn parse(text: &str) -> Vec<Row> {
    text.lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let mut number = || words.next()?.parse::<i32>().ok();
            let (pid, parent, group) = (number()?, number()?, number()?);
            let started = words.collect::<Vec<_>>().join(" ");
            (!started.is_empty()).then_some(Row {
                pid,
                ppid: parent,
                pgid: group,
                started,
            })
        })
        .collect()
}

#[cfg(test)]
#[path = "runner_tree_tests.rs"]
mod tests;
