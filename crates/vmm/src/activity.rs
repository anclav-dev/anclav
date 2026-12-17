//! The machine's days (ADR 0020), kept in its run directory across its runs:
//! how long something in it was in use (the agent's word, as the idle timer
//! hears it), what went through its exit and what its settings refused (as the
//! network logs it). A stretch of use counts when it ends, split at the host's
//! local midnights. The file is written at once when use starts or ends and as
//! the machine stops; traffic and refusals at most every [`WRITE_AFTER`] while
//! they come, by a thread that sleeps while nothing does.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use anclav_domain::{Activity, DayNumber, Refuser};
use anclav_net::{Counted, Why};
use anclav_vmm_protocol::{read_json, write_json_atomic};
use jiff::Timestamp;
use jiff::civil::{Date, DateTime};
use jiff::tz::TimeZone;

/// Traffic and refusals wait this long to be written out, so a busy network
/// writes the small file once a minute at most.
pub const WRITE_AFTER: Duration = Duration::from_secs(60);
const DAY_S: i64 = 24 * 60 * 60;

#[derive(Debug)]
pub struct Book {
    state: Mutex<State>,
    /// Held while a copy is written: writes land in the order they were taken.
    writing: Mutex<()>,
    woken: Condvar,
    file: PathBuf,
    zone: TimeZone,
}

#[derive(Debug)]
struct State {
    activity: Activity,
    /// Counted since the last write.
    dirty: bool,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn now_s() -> i64 {
    Timestamp::now().as_second()
}

/// The local day `date` is, as days since 1970-01-01.
fn day_number(date: Date) -> Option<DayNumber> {
    let midnight_utc = DateTime::from(date).to_zoned_datetime(TimeZone::UTC).ok()?;
    DayNumber::try_from(midnight_utc.timestamp().as_second().div_euclid(DAY_S)).ok()
}

/// What refused a connection when the person's settings did: a preset, or
/// their own list (the host, without its port).
fn refuser(why: &Why, dest: &str) -> Option<Refuser> {
    match why {
        Why::BlockedByPreset(preset) => Some(Refuser::Preset(preset.to_string())),
        Why::BlockedByList => {
            let host = dest.rsplit_once(':').map_or(dest, |(h, _)| h);
            Some(Refuser::Host(host.to_owned()))
        }
        _ => None,
    }
}

impl Book {
    /// The machine's days kept in `records`, counted in this computer's time
    /// zone, with the thread that writes them as they change.
    pub fn start(records: &Path) -> std::io::Result<Arc<Self>> {
        let book = Arc::new(Self::open(
            records.join(anclav_vmm_protocol::ACTIVITY_FILE),
            TimeZone::system(),
        ));
        let writes = Arc::clone(&book);
        std::thread::Builder::new()
            .name("activity".into())
            .spawn(move || writes.run())?;
        Ok(book)
    }

    /// The days kept in `file`, counted on in `zone`. A stretch of use the last
    /// run never ended (its process was killed) is dropped: its end is unknown.
    pub fn open(file: PathBuf, zone: TimeZone) -> Self {
        let mut activity: Activity = read_json(&file).unwrap_or_default();
        let left_open = activity.busy_since.take().is_some();
        let book = Self {
            state: Mutex::new(State {
                activity,
                dirty: false,
            }),
            writing: Mutex::new(()),
            woken: Condvar::new(),
            file,
            zone,
        };
        // Written at once, so the app does not count it on as this run's.
        if left_open {
            book.write();
        }
        book
    }

    /// The day `at` (seconds since the epoch) falls on here, and the next midnight.
    fn day_at(&self, at: i64) -> Option<(DayNumber, i64)> {
        let date = self.zone.to_datetime(Timestamp::from_second(at).ok()?).date();
        let next = DateTime::from(date.tomorrow().ok()?)
            .to_zoned_datetime(self.zone.clone())
            .ok()?
            .timestamp()
            .as_second();
        Some((day_number(date)?, next))
    }

    /// Whether something in the machine is in use, said when that changes.
    pub fn busy(&self, busy: bool) {
        self.busy_at(busy, now_s());
    }

    fn busy_at(&self, busy: bool, now: i64) {
        let mut s = lock(&self.state);
        let since = s.activity.busy_since.and_then(|t| i64::try_from(t).ok());
        match (busy, since) {
            (true, None) => s.activity.busy_since = u64::try_from(now).ok(),
            (false, Some(since)) => {
                self.add_stretch(&mut s.activity, since, now);
                s.activity.busy_since = None;
            }
            _ => return,
        }
        s.activity.last_used = u64::try_from(now).ok();
        drop(s);
        self.write();
    }

    /// Adds `from..to` to the days it covers.
    fn add_stretch(&self, a: &mut Activity, from: i64, to: i64) {
        let mut at = from;
        while at < to {
            let Some((day, next)) = self.day_at(at) else {
                return;
            };
            let end = next.min(to);
            a.add_active(day, u64::try_from(end - at).unwrap_or_default());
            at = end;
        }
    }

    /// What the network logged: written out within [`WRITE_AFTER`].
    pub fn counted(&self, c: Counted<'_>) {
        self.counted_at(c, now_s());
    }

    fn counted_at(&self, c: Counted<'_>, now: i64) {
        let Some((day, _)) = self.day_at(now) else { return };
        let mut s = lock(&self.state);
        match c {
            Counted::Closed { sent, received } => s.activity.add_traffic(day, sent, received),
            Counted::Refused { dest, why } => match refuser(why, dest) {
                Some(by) => s.activity.add_blocked(day, by),
                None => return,
            },
        }
        if !s.dirty {
            s.dirty = true;
            self.woken.notify_all();
        }
    }

    /// The machine stops: its use ends and everything is written.
    pub fn finish(&self) {
        self.busy(false);
        self.write();
    }

    /// Writes what was counted, at most every [`WRITE_AFTER`]. Blocks: run it
    /// on a thread of its own.
    pub fn run(&self) {
        let mut s = lock(&self.state);
        loop {
            while !s.dirty {
                s = self.woken.wait(s).unwrap_or_else(PoisonError::into_inner);
            }
            s = self
                .woken
                .wait_timeout(s, WRITE_AFTER)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
            drop(s);
            self.write();
            s = lock(&self.state);
        }
    }

    fn write(&self) {
        let _writing = lock(&self.writing);
        let copy = {
            let mut s = lock(&self.state);
            s.dirty = false;
            s.activity.clone()
        };
        if let Err(e) = write_json_atomic(&self.file, &copy) {
            crate::diag::diag!("write the machine's days: {e}");
        }
    }
}

#[cfg(test)]
#[path = "activity_tests.rs"]
mod tests;
