//! Hearing of changes instead of asking for them: kqueue on the folders whose
//! entries change when a profile or a machine does, on each machine's
//! connection logs, and on each running machine's VMM process. The watching
//! thread sleeps in the kernel while nothing changes; no timer runs, except to
//! look at a place that could not be watched.

use std::collections::{HashMap, HashSet};
use std::io;
use std::os::fd::RawFd;
#[cfg(test)]
use std::path::Path;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use kqueue::{Event, EventData, Ident, Vnode, Watcher};
use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};

use crate::watched::{Changes, Targets};

#[path = "watch_kqueue.rs"]
mod kqueue_reg;
use kqueue_reg::{Place, Process, Unwatched};

/// Changes that come together (a file replaced is two changes of a folder, a
/// start touches several files) are handled as one: after the first, the
/// watcher takes what follows within this long…
pub const SETTLE: Duration = Duration::from_millis(40);
/// …but never for longer than this, so a machine writing its log all the
/// time does not keep the others' changes from showing.
pub const BATCH_AT_MOST: Duration = Duration::from_millis(150);
/// How often a place that could not be watched is looked at instead.
pub const RECHECK: Duration = Duration::from_secs(2);
/// Registering the watches again after a failure (one that is not a single
/// place's, which never fails the others).
const REGISTER_TRIES: usize = 3;
/// The descriptors the app may hold: each watched place takes one (a few per
/// profile), and macOS starts a program with 256. Its own ceiling is 10240
/// (`OPEN_MAX`).
const FILES_WANTED: u64 = 10_240;

pub struct Watch {
    queue: Watcher,
    places: HashMap<RawFd, Place>,
    by_path: HashMap<PathBuf, RawFd>,
    processes: HashMap<u32, Process>,
    /// A process queue's descriptor in the main queue, to its process.
    by_queue: HashMap<RawFd, u32>,
    /// Processes known to have ended (each is told once).
    ended: HashSet<u32>,
    unwatched: HashMap<Unwatched, (Option<String>, bool)>,
    /// The kernel took the last registration; until it does, everything is
    /// looked at every [`RECHECK`].
    registered: bool,
    /// Watches added since the last registration.
    added: bool,
    recheck: Duration,
}

impl std::fmt::Debug for Watch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Watch")
            .field("places", &self.places.len())
            .field("processes", &self.processes.keys())
            .field("unwatched", &self.unwatched.len())
            .finish_non_exhaustive()
    }
}

/// Raises the app's soft limit of open files to what it may hold, so watching
/// many profiles does not run out of descriptors. Returns the limit now.
pub fn raise_file_limit() -> io::Result<u64> {
    let now = getrlimit(Resource::Nofile);
    let want = now.maximum.map_or(FILES_WANTED, |max| max.min(FILES_WANTED));
    if let Some(current) = now.current
        && current >= want
    {
        return Ok(current);
    }
    setrlimit(
        Resource::Nofile,
        Rlimit {
            current: Some(want),
            maximum: now.maximum,
        },
    )?;
    Ok(want)
}

impl Watch {
    pub fn new() -> io::Result<Self> {
        Ok(Self {
            queue: Watcher::new()?,
            places: HashMap::new(),
            by_path: HashMap::new(),
            processes: HashMap::new(),
            by_queue: HashMap::new(),
            ended: HashSet::new(),
            unwatched: HashMap::new(),
            registered: false,
            added: false,
            recheck: RECHECK,
        })
    }

    /// Places that could not be watched and are looked at instead.
    #[cfg(test)]
    pub fn unwatched(&self) -> usize {
        self.unwatched.len()
    }

    /// Watches exactly `targets`. Returns what no event will tell: places
    /// watched from now on (they may have changed before), processes that
    /// had already ended. A path that does not exist is skipped: the folder
    /// that will hold it is watched, and the next listing adds it. One that
    /// cannot be opened is reported and looked at every [`RECHECK`].
    pub fn set(&mut self, targets: &Targets) -> io::Result<Changes> {
        let mut found = Changes::default();
        self.set_places(targets, &mut found);
        self.set_processes(targets, &mut found);
        // The queue registers everything it holds at once: only when
        // something was added (most changes add nothing).
        if self.registered && !self.added {
            return Ok(found);
        }
        let mut tries = 0;
        loop {
            match self.queue.watch() {
                Ok(()) => break,
                Err(e) if tries + 1 < REGISTER_TRIES => {
                    tries += 1;
                    eprintln!("anclav: registering the watches failed ({e}); trying again");
                }
                Err(e) => {
                    self.registered = false;
                    return Err(e);
                }
            }
        }
        self.registered = true;
        self.added = false;
        Ok(found)
    }

    /// Waits for changes, at most `timeout` (`None`: as long as it takes),
    /// and returns what they touched: nothing when the time passed, unless a
    /// place that could not be watched is due to be looked at.
    pub fn wait(&mut self, timeout: Option<Duration>) -> Changes {
        let mut changes = Changes::default();
        if !self.registered {
            // Nothing is registered for certain: look at everything again soon.
            std::thread::sleep(timeout.map_or(self.recheck, |t| t.min(self.recheck)));
            return Changes::everything();
        }
        let polled = !self.unwatched.is_empty();
        let timeout = if polled {
            Some(timeout.map_or(self.recheck, |t| t.min(self.recheck)))
        } else {
            timeout
        };
        let Some(first) = self.queue.poll_forever(timeout) else {
            for (owner, log) in self.unwatched.values() {
                changes.touch(owner.as_ref(), *log);
            }
            return changes;
        };
        let began = Instant::now();
        self.note(first, &mut changes);
        loop {
            let left = BATCH_AT_MOST.saturating_sub(began.elapsed());
            if left.is_zero() {
                break;
            }
            match self.queue.poll(Some(SETTLE.min(left))) {
                Some(next) => self.note(next, &mut changes),
                None => break,
            }
        }
        changes
    }

    fn note(&mut self, event: Event, changes: &mut Changes) {
        let Ident::Fd(fd) = event.ident else {
            return;
        };
        if let Some(pid) = self.by_queue.get(&fd).copied() {
            if let Some(p) = self.processes.get(&pid) {
                changes.machines.insert(p.owner.clone());
            }
            self.forget_process(pid);
            // Its run directory names it until listing it again finds it gone.
            self.ended.insert(pid);
            return;
        }
        let Some(place) = self.places.get(&fd) else {
            // An event of a place forgotten meanwhile.
            return;
        };
        let (owner, log, path) = (place.owner.clone(), place.log, place.path.clone());
        changes.touch(owner.as_ref(), log);
        // Gone or moved aside: a new file or folder of that name needs a watch
        // of its own, which listing it again adds.
        if matches!(event.data, EventData::Vnode(Vnode::Delete | Vnode::Rename)) {
            self.forget(&path);
            changes.touch(owner.as_ref(), false);
        }
    }
}

#[cfg(test)]
#[path = "watch_tests.rs"]
mod tests;
