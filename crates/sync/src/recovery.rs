//! What a change from the guest removes or replaces on the Mac is moved here, not
//! destroyed. The guest is not trusted: a prompt-injected agent or a package's
//! install script could delete or empty the whole project (`.git/objects` and
//! `.git/refs` included), and the sync would carry that to the person's folder.
//! So every file the guest's side deletes or overwrites there first goes to the
//! project's recovery folder beside its sync state, as
//! `<yyyymmdd-hhmmss UTC>/<its path in the project>` (ADR 0006): a deletion is a
//! rename, an overwrite a hard link, both instant on the same volume (a project on
//! another volume is copied, if that volume keeps its free space).
//!
//! The folder is bounded ([`RECOVERY_BUDGET`] bytes, each file charged at least
//! [`ENTRY_MIN_BYTES`], and [`ENTRIES_MAX`] files) and forgets batches after
//! [`RECOVERY_MAX_AGE`]. To make room it removes the oldest batches, but never one
//! younger than [`GRACE`]: a guest cannot flush what it destroyed a moment ago by
//! churning more files through. When the folder is full of young batches, further
//! deletions and overwrites from the guest are refused ([`RECOVERY_FULL`]) until
//! they age or the person removes some (the folder is measured again then). A
//! file larger than the whole folder may hold is refused for good
//! ([`TOO_LARGE_TO_KEEP`]): the person deletes it on the Mac if they meant to.

use std::collections::BTreeMap;
use std::fs::{self, DirBuilder};
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::names::utc_stamp;

/// The most a project's recovery folder holds: many days of an agent's edits, or
/// a mid-sized repository's whole history.
pub const RECOVERY_BUDGET: u64 = 1024 * 1024 * 1024;
/// The most files it holds, whatever their size.
pub const ENTRIES_MAX: u64 = 200_000;
/// What a file is charged at least (an APFS block): empty files are not free.
pub const ENTRY_MIN_BYTES: u64 = 4096;
/// How long a recovered file is kept at most.
pub const RECOVERY_MAX_AGE: Duration = Duration::from_secs(7 * 24 * 3600);
/// A batch younger than this is never removed to make room.
pub const GRACE: Duration = Duration::from_secs(24 * 3600);
/// Once over its budget, old enough batches go until this share of it is used.
const LOW_WATER_PERCENT: u64 = 75;
/// Batches made within one second get `-2`, `-3` …; past this many, refused.
const BATCHES_PER_SECOND: u32 = 1000;
/// The recovery folder is the person's only.
const PRIVATE_DIR: u32 = 0o700;
/// Length of a [`utc_stamp`]: a batch's name starts with one.
const STAMP_LEN: usize = "yyyymmdd-hhmmss".len();
/// The words of a refusal because the folder is full of recent changes.
pub const RECOVERY_FULL: &str = "the copies kept of what the machine changed recently are full";
/// The words of a refusal because one file is larger than the folder may hold:
/// no waiting makes room for it.
pub const TOO_LARGE_TO_KEEP: &str =
    "the file is larger than the copies kept of what the machine changes may be";
/// The least time between two measurements of every batch when the folder is
/// full (the person may have removed files inside batches); batches removed
/// whole are noticed at every refusal.
const MEASURE_AGAIN_AFTER: Duration = Duration::from_secs(60);

/// What a batch holds.
#[derive(Debug, Default, Clone, Copy)]
struct Charge {
    bytes: u64,
    entries: u64,
}

impl Charge {
    fn add(&mut self, other: Self) {
        self.bytes = self.bytes.saturating_add(other.bytes);
        self.entries = self.entries.saturating_add(other.entries);
    }

    fn sub(&mut self, other: Self) {
        self.bytes = self.bytes.saturating_sub(other.bytes);
        self.entries = self.entries.saturating_sub(other.entries);
    }

    fn above(self, bytes: u64, entries: u64) -> bool {
        self.bytes > bytes || self.entries > entries
    }
}

/// Keep the total and the per-batch charges under the same lock. A guest
/// rewrite checks the budget once per file, even when nothing needs pruning.
#[derive(Debug, Default)]
struct Batches {
    by_name: BTreeMap<String, Charge>,
    used: Charge,
}

impl Batches {
    fn add(&mut self, name: String, charge: Charge) {
        self.by_name.entry(name).or_default().add(charge);
        self.used.add(charge);
    }
}

/// A project's recovery folder.
#[derive(Debug)]
pub struct Recovery {
    dir: PathBuf,
    budget: u64,
    /// Free space the folder's volume keeps when a file is copied in.
    min_free: u64,
    /// Measured at open and again when full ([`MEASURE_AGAIN_AFTER`]).
    batches: Mutex<Batches>,
    /// When every batch was last measured.
    measured: Mutex<Instant>,
}

fn now_s() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

fn secs(d: Duration) -> i64 {
    i64::try_from(d.as_secs()).unwrap_or(i64::MAX)
}

fn charge_of(len: u64) -> Charge {
    Charge {
        bytes: len.max(ENTRY_MIN_BYTES),
        entries: 1,
    }
}

/// What the files under `path` are charged, links not followed.
fn measure(path: &Path) -> Charge {
    let mut total = Charge::default();
    let mut stack = vec![path.to_owned()];
    while let Some(p) = stack.pop() {
        let Ok(meta) = fs::symlink_metadata(&p) else {
            continue;
        };
        if meta.is_dir() {
            stack.extend(fs::read_dir(&p).into_iter().flatten().flatten().map(|e| e.path()));
        } else {
            total.add(charge_of(meta.len()));
        }
    }
    total
}

fn full(why: &str) -> io::Error {
    io::Error::other(format!("{RECOVERY_FULL}: {why}"))
}

impl Recovery {
    /// The folder at `dir` (made when first needed); `min_free`: what its volume
    /// keeps free when a file must be copied there.
    pub fn open(dir: PathBuf, min_free: u64) -> Self {
        Self::with_budget(dir, RECOVERY_BUDGET, min_free)
    }

    pub fn with_budget(dir: PathBuf, budget: u64, min_free: u64) -> Self {
        let mut batches = Batches::default();
        for name in batch_names(&dir) {
            let charge = measure(&dir.join(&name));
            batches.add(name, charge);
        }
        let recovery = Self {
            dir,
            budget,
            min_free,
            batches: Mutex::new(batches),
            measured: Mutex::new(Instant::now()),
        };
        recovery.prune(now_s(), Charge::default());
        recovery
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Moves the file at `full` (`rel` in the project) here before it is deleted.
    pub fn take(&self, full: &Path, rel: &str) -> io::Result<()> {
        self.put(full, rel, |from, to| match fs::rename(from, to) {
            Err(e) if e.raw_os_error() == Some(libc::EXDEV) => {
                self.copy_across(from, to)?;
                fs::remove_file(from)
            }
            done => done,
        })
    }

    /// Keeps the file at `full` (`rel` in the project) here before something
    /// replaces it: the replacing rename then leaves this copy alone.
    pub fn keep(&self, full: &Path, rel: &str) -> io::Result<()> {
        self.put(full, rel, |from, to| match fs::hard_link(from, to) {
            Err(e) if e.raw_os_error() == Some(libc::EXDEV) => self.copy_across(from, to),
            done => done,
        })
    }

    /// Copies `from` to the folder's volume only while it keeps `min_free`; a
    /// copy that fails leaves nothing behind.
    fn copy_across(&self, from: &Path, to: &Path) -> io::Result<()> {
        let size = fs::symlink_metadata(from)?.len();
        let free = rustix::fs::statvfs(&self.dir)
            .map(|v| v.f_bavail.saturating_mul(v.f_frsize))
            .map_err(io::Error::from)?;
        if free.saturating_sub(size) < self.min_free {
            return Err(full("this computer's disk has no room for a copy"));
        }
        fs::copy(from, to).map(|_| ()).inspect_err(|_| {
            let _ = fs::remove_file(to);
        })
    }

    fn put(
        &self,
        full_path: &Path,
        rel: &str,
        place: impl Fn(&Path, &Path) -> io::Result<()>,
    ) -> io::Result<()> {
        let charge = charge_of(fs::symlink_metadata(full_path)?.len());
        if charge.bytes > self.budget {
            return Err(io::Error::other(TOO_LARGE_TO_KEEP));
        }
        let now = now_s();
        if !self.prune(now, charge) {
            self.measure_again();
            if !self.prune(now, charge) {
                return Err(full("look at them, or wait a day for room"));
            }
        }
        let stamp = utc_stamp(now);
        DirBuilder::new()
            .recursive(true)
            .mode(PRIVATE_DIR)
            .create(&self.dir)?;
        for n in 1..=BATCHES_PER_SECOND {
            let batch = if n == 1 {
                stamp.clone()
            } else {
                format!("{stamp}-{n}")
            };
            let to = self.dir.join(&batch).join(rel);
            let Some(parent) = to.parent() else { continue };
            // A name already there (the same path twice in a second, or a file
            // where a folder is needed): the next batch.
            if to.symlink_metadata().is_ok() || DirBuilder::new().recursive(true).create(parent).is_err() {
                continue;
            }
            match place(full_path, &to) {
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e),
                Ok(()) => {
                    self.lock().add(batch, charge);
                    return Ok(());
                }
            }
        }
        Err(io::Error::other("too many recovered files in one second"))
    }

    /// Follows what the person removed: batches gone are forgotten, and every
    /// batch is measured again if that was not done lately.
    fn measure_again(&self) {
        let names = batch_names(&self.dir);
        let mut measured = self.measured.lock().unwrap_or_else(PoisonError::into_inner);
        let all = measured.elapsed() >= MEASURE_AGAIN_AFTER;
        if all {
            *measured = Instant::now();
        }
        drop(measured);
        let mut batches = self.lock();
        let mut used = Charge::default();
        batches.by_name.retain(|name, charge| {
            if !names.contains(name) {
                return false;
            }
            if all {
                *charge = measure(&self.dir.join(name));
            }
            used.add(*charge);
            true
        });
        batches.used = used;
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Batches> {
        self.batches.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Drop expired batches and, if needed, the oldest past [`GRACE`].
    /// Returns whether `incoming` fits.
    fn prune(&self, now: i64, incoming: Charge) -> bool {
        let expired = utc_stamp(now.saturating_sub(secs(RECOVERY_MAX_AGE)));
        let settled = utc_stamp(now.saturating_sub(secs(GRACE)));
        let (low_bytes, low_entries) = (
            self.budget / 100 * LOW_WATER_PERCENT,
            ENTRIES_MAX / 100 * LOW_WATER_PERCENT,
        );
        let mut batches = self.lock();
        let mut used = batches.used;
        used.add(incoming);
        let mut making_room = used.above(self.budget, ENTRIES_MAX);
        // Below budget only expired batches can go. Stop at the first
        // unexpired one instead of copying days of names for every file.
        let cutoff = if making_room { &settled } else { &expired };
        let old: Vec<String> = batches
            .by_name
            .keys()
            .take_while(|name| name.as_str() < cutoff.as_str())
            .cloned()
            .collect();
        for name in old {
            if !making_room && name.as_str() >= expired.as_str() {
                break;
            }
            // Gone already (aged out by another opening of the folder): forgotten too.
            let removed = match fs::remove_dir_all(self.dir.join(&name)) {
                Ok(()) => true,
                Err(e) => e.kind() == io::ErrorKind::NotFound,
            };
            if removed && let Some(c) = batches.by_name.remove(&name) {
                // Subtraction cannot recover the excess lost to saturation.
                if batches.used.bytes == u64::MAX || batches.used.entries == u64::MAX {
                    let mut total = Charge::default();
                    for charge in batches.by_name.values() {
                        total.add(*charge);
                    }
                    batches.used = total;
                } else {
                    batches.used.sub(c);
                }
                used = batches.used;
                used.add(incoming);
            }
            making_room = making_room && used.above(low_bytes, low_entries);
        }
        !used.above(self.budget, ENTRIES_MAX)
    }
}

/// The prefix of a project's recovery folder beside its sync state.
pub const FOLDER_PREFIX: &str = "recovered-";

/// The batches in `dir`, by name (a name starts with its time).
fn batch_names(dir: &Path) -> std::collections::BTreeSet<String> {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|name| {
            name.len() >= STAMP_LEN
                && name.as_bytes()[..STAMP_LEN]
                    .iter()
                    .all(|b| b.is_ascii_digit() || *b == b'-')
        })
        .collect()
}

/// The least time between two sweeps of one state folder by [`age_out_all`]
/// in one process: once per machine start, and daily in a process that lives on.
const SWEEP_EVERY: Duration = Duration::from_secs(24 * 3600);

/// Ages out every project's recovery folder in `state_dir`, those of projects
/// removed since included (nothing else would open them again), and removes the
/// ones left empty. By the batches' names only, nothing measured; at most once
/// per [`SWEEP_EVERY`] per folder in this process, whatever number of projects
/// start.
pub fn age_out_all(state_dir: &Path) {
    static SWEPT: Mutex<BTreeMap<PathBuf, Instant>> = Mutex::new(BTreeMap::new());
    {
        let mut swept = SWEPT.lock().unwrap_or_else(PoisonError::into_inner);
        if swept.get(state_dir).is_some_and(|at| at.elapsed() < SWEEP_EVERY) {
            return;
        }
        swept.insert(state_dir.to_owned(), Instant::now());
    }
    let expired = utc_stamp(now_s().saturating_sub(secs(RECOVERY_MAX_AGE)));
    for e in fs::read_dir(state_dir).into_iter().flatten().flatten() {
        let ours = e
            .file_name()
            .to_str()
            .is_some_and(|n| n.starts_with(FOLDER_PREFIX));
        if !ours || !e.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        let dir = e.path();
        for name in batch_names(&dir) {
            if name.as_str() < expired.as_str() {
                let _ = fs::remove_dir_all(dir.join(&name));
            }
        }
        // Only when empty: a project's sync may be making a batch in it now.
        let _ = fs::remove_dir(&dir);
    }
}

#[cfg(test)]
#[path = "recovery_tests.rs"]
mod tests;
