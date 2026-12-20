//! Changes that were refused, and when to try them again. A refusal because the
//! path changed meanwhile (a race with an edit) is tried again at once; any other
//! (a full disk, a name the other side cannot hold, a place it cannot write) will
//! fail the same way until something changes, so it waits, longer each time
//! ([`FIRST_WAIT`] doubling to [`LONGEST_WAIT`]), and starts over as soon as either
//! side changes the path. The newest lasting refusal is told with its reason. A
//! full read plans every path again, but one refused for good waits on while both
//! sides still hold what they held when it was refused.

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use crate::tree::{Entry, Tree};

/// Wait before trying a lasting refusal again the first time.
pub const FIRST_WAIT: Duration = Duration::from_secs(1);
/// The longest wait between tries of a lasting refusal.
pub const LONGEST_WAIT: Duration = Duration::from_secs(5 * 60);
/// Refusals that fail the same way for the same content: not tried again until
/// either side changes the path.
const SETTLED: [&str; 1] = [crate::gitobject::NOT_THE_OBJECT];
/// Refusals that say the path changed while the change was made: a race.
const RACES: [&str; 4] = [
    "changed since it was scanned",
    "changed while it was sent",
    "came with other content than listed",
    "came with another mode than listed",
];

/// Why a change cannot be made, as the person is told.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// The side's disk is full.
    DiskFull,
    /// The name is longer than the side's file system holds.
    NameTooLong,
    /// The side may not write there.
    NotWritable,
    /// This computer's copies of what the machine recently changed are full
    /// (`crate::recovery`): the machine may not delete or replace more yet.
    RecoveryFull,
    /// One file larger than this computer's copies of what the machine changes
    /// may be: never kept, so the machine may not delete or replace it there.
    TooLargeToKeep,
    /// Anything else (the words go to the log).
    Other,
}

/// `strerror`'s numbers as Rust prints an OS error: ` (os error N)`.
fn os_error(why: &str) -> Option<i32> {
    let n = why.rsplit_once("(os error ")?.1.strip_suffix(')')?;
    n.parse().ok()
}

/// Linux's numbers (the guest's), and this computer's own.
const LINUX: (i32, i32, [i32; 3]) = (28, 36, [1, 13, 30]);
const HOST: (i32, i32, [i32; 3]) = (
    libc::ENOSPC,
    libc::ENAMETOOLONG,
    [libc::EPERM, libc::EACCES, libc::EROFS],
);

impl Refused {
    /// The kind of `why`, refused by the guest's side or this computer's.
    pub fn of(why: &str, on_guest: bool) -> Self {
        if why.contains(crate::recovery::RECOVERY_FULL) {
            return Self::RecoveryFull;
        }
        if why.contains(crate::recovery::TOO_LARGE_TO_KEEP) {
            return Self::TooLargeToKeep;
        }
        let (full, long, denied) = if on_guest { LINUX } else { HOST };
        match os_error(why) {
            Some(n) if n == full => Self::DiskFull,
            Some(n) if n == long => Self::NameTooLong,
            Some(n) if denied.contains(&n) => Self::NotWritable,
            _ => Self::Other,
        }
    }
}

/// A lasting refusal.
#[derive(Debug, Clone)]
struct Lasting {
    due: Instant,
    wait: Duration,
    on_guest: bool,
    kind: Refused,
    why: String,
    /// What the host and the guest had at the path when it was refused.
    seen: Seen,
    /// Not tried again until the path changes ([`SETTLED`]).
    settled: bool,
}

/// What the host and the guest have at a path.
pub type Seen = (Option<Entry>, Option<Entry>);

/// What was refused and when to try it.
#[derive(Debug, Default)]
pub struct Retries {
    soon: BTreeSet<String>,
    later: BTreeMap<String, Lasting>,
}

/// The newest lasting refusal: where, on which side, of what kind, in words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Told {
    pub path: String,
    pub on_guest: bool,
    pub kind: Refused,
    pub why: String,
}

impl Retries {
    /// `path` was refused for `why` on the guest's side or this computer's, while
    /// the sides had `seen` there.
    pub fn refused(&mut self, path: &str, why: &str, on_guest: bool, now: Instant, seen: Seen) {
        if RACES.iter().any(|r| why.contains(r)) {
            self.later.remove(path);
            self.soon.insert(path.to_owned());
            return;
        }
        let wait = self
            .later
            .get(path)
            .map_or(FIRST_WAIT, |l| (l.wait * 2).min(LONGEST_WAIT));
        self.later.insert(
            path.to_owned(),
            Lasting {
                due: now + wait,
                wait,
                on_guest,
                kind: Refused::of(why, on_guest),
                why: why.to_owned(),
                seen,
                settled: SETTLED.iter().any(|r| why.contains(r)),
            },
        );
    }

    /// `path` is to be tried in the next cycle (the person accepted it).
    pub fn soon(&mut self, path: &str) {
        self.later.remove(path);
        self.soon.insert(path.to_owned());
    }

    /// `path` succeeded: clear any queued or lasting retry for it.
    pub fn succeeded(&mut self, path: &str) {
        self.soon.remove(path);
        self.later.remove(path);
    }

    /// `path` and anything under it were removed: clear any queued or lasting retries.
    pub fn removed_under(&mut self, path: &str) {
        let prefix = format!("{path}/");
        self.soon.retain(|p| p != path && !p.starts_with(&prefix));
        self.later.retain(|p, _| p != path && !p.starts_with(&prefix));
    }

    /// Either side changed these paths: they are tried at once.
    pub fn changed<'a>(&mut self, paths: impl IntoIterator<Item = &'a String>) {
        for p in paths {
            self.later.remove(p);
        }
    }

    /// The paths to try in this cycle.
    pub fn take_due(&mut self, now: Instant) -> Vec<String> {
        let mut due: Vec<String> = std::mem::take(&mut self.soon).into_iter().collect();
        due.extend(
            self.later
                .iter()
                .filter(|(_, l)| !l.settled && l.due <= now)
                .map(|(p, _)| p.clone()),
        );
        due
    }

    /// Both sides were read whole (`host`, `guest`): every path is planned again,
    /// and only lasting refusals whose path is as it was on both sides wait on.
    pub fn read_whole(&mut self, host: &Tree, guest: &Tree) {
        self.soon.clear();
        self.later.retain(|p, l| {
            Entry::same(host.get(p), l.seen.0.as_ref()) && Entry::same(guest.get(p), l.seen.1.as_ref())
        });
    }

    /// The paths whose wait is not over: a cycle that plans everything leaves
    /// them out.
    pub fn waiting(&self, now: Instant) -> impl Iterator<Item = &String> {
        self.later
            .iter()
            .filter(move |(_, l)| l.settled || l.due > now)
            .map(|(p, _)| p)
    }

    /// How long until the next try, if any is waiting.
    pub fn next(&self, now: Instant) -> Option<Duration> {
        if !self.soon.is_empty() {
            return Some(Duration::ZERO);
        }
        self.later
            .values()
            .filter(|l| !l.settled)
            .map(|l| l.due.saturating_duration_since(now))
            .min()
    }

    /// The lasting refusal to tell (the path first in order).
    pub fn told(&self) -> Option<Told> {
        self.later.iter().next().map(|(p, l)| Told {
            path: p.clone(),
            on_guest: l.on_guest,
            kind: l.kind,
            why: l.why.clone(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_race_is_tried_at_once_and_a_lasting_refusal_waits_longer_each_time() {
        let mut r = Retries::default();
        let t = Instant::now();
        r.refused("a", "a changed since it was scanned", true, t, (None, None));
        assert_eq!(r.next(t), Some(Duration::ZERO));
        assert_eq!(r.take_due(t), vec!["a".to_owned()]);
        r.refused("big", "File name too long (os error 36)", true, t, (None, None));
        assert_eq!(r.take_due(t), Vec::<String>::new(), "not before its wait");
        assert_eq!(r.next(t), Some(FIRST_WAIT));
        let mut now = t;
        for wait in [2, 4, 8, 16, 32, 64, 128, 256, 300, 300] {
            now += LONGEST_WAIT;
            assert_eq!(r.take_due(now), vec!["big".to_owned()]);
            r.refused("big", "File name too long (os error 36)", true, now, (None, None));
            assert_eq!(r.next(now), Some(Duration::from_secs(wait)));
        }
        let told = r.told().unwrap();
        assert_eq!((told.path.as_str(), told.kind), ("big", Refused::NameTooLong));
        r.changed(&["big".to_owned()]);
        assert_eq!(r.next(now), None, "a change starts it over");
    }

    #[test]
    fn a_full_read_keeps_a_refusal_waiting_while_the_path_is_as_it_was() {
        let file = |h: u8| Entry::File {
            size: 1,
            mtime_ns: 0,
            hash: crate::tree::Hash([h; 32]),
            exec: false,
        };
        let mut r = Retries::default();
        let t = Instant::now();
        r.refused(
            "big",
            "File name too long (os error 36)",
            true,
            t,
            (Some(file(1)), None),
        );
        let host = Tree::from([("big".to_owned(), file(1))]);
        r.read_whole(&host, &Tree::new());
        assert_eq!(r.waiting(t).collect::<Vec<_>>(), vec!["big"], "still waits");
        assert!(r.take_due(t).is_empty());
        r.read_whole(&Tree::from([("big".to_owned(), file(2))]), &Tree::new());
        assert_eq!(r.waiting(t).count(), 0, "changed: tried with the read");
    }

    #[test]
    fn an_object_that_is_not_what_its_name_says_is_not_tried_again_until_it_changes() {
        let mut r = Retries::default();
        let t = Instant::now();
        let why = format!("x from the machine {}: held", crate::gitobject::NOT_THE_OBJECT);
        r.refused("x", &why, false, t, (None, None));
        assert!(r.take_due(t + LONGEST_WAIT * 10).is_empty(), "never by time");
        assert_eq!(r.next(t), None);
        assert_eq!(r.waiting(t + LONGEST_WAIT * 10).count(), 1);
        r.changed(&["x".to_owned()]);
        assert_eq!(r.waiting(t).count(), 0);
    }

    #[test]
    fn refusals_are_told_by_kind_for_the_side_that_refused() {
        assert_eq!(
            Refused::of("No space left on device (os error 28)", true),
            Refused::DiskFull
        );
        assert_eq!(
            Refused::of("Permission denied (os error 13)", true),
            Refused::NotWritable
        );
        assert_eq!(
            Refused::of("Read-only file system (os error 30)", false),
            Refused::NotWritable
        );
        assert_eq!(
            Refused::of(&format!("x (os error {})", libc::ENAMETOOLONG), false),
            Refused::NameTooLong
        );
        assert_eq!(
            Refused::of("the link points outside the project", true),
            Refused::Other
        );
    }

    #[test]
    fn succeeded_clears_lasting_and_soon_retries() {
        let mut r = Retries::default();
        let t = Instant::now();
        r.refused(
            "disk.bin",
            "No space left on device (os error 28)",
            true,
            t,
            (None, None),
        );
        r.refused(
            "ro/file.txt",
            &format!("Permission denied (os error {})", libc::EACCES),
            false,
            t,
            (None, None),
        );
        r.soon("race.txt");

        let due = t + FIRST_WAIT;
        assert_eq!(
            r.take_due(due),
            vec!["race.txt".to_owned(), "disk.bin".to_owned(), "ro/file.txt".to_owned()]
        );
        assert!(r.told().is_some());
        assert_eq!(r.next(due), Some(Duration::ZERO));

        r.succeeded("disk.bin");
        r.succeeded("ro/file.txt");
        assert_eq!(r.told(), None);
        assert_eq!(r.next(due), None);
        assert!(r.take_due(due).is_empty());
        assert_eq!(r.waiting(due).count(), 0);
    }

    #[test]
    fn removed_under_clears_path_and_descendants_only() {
        let mut r = Retries::default();
        let t = Instant::now();
        let why = "No space left on device (os error 28)";
        r.refused("dir", why, true, t, (None, None));
        r.refused("dir/sub/file.txt", why, true, t, (None, None));
        r.refused("dir2/keep.txt", why, true, t, (None, None));
        r.soon("dir/queued.txt");

        r.removed_under("dir");
        let told = r.told().unwrap();
        assert_eq!(told.path, "dir2/keep.txt");
        assert_eq!(r.take_due(t + FIRST_WAIT), vec!["dir2/keep.txt".to_owned()]);
    }
}
