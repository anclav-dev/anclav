//! kqueue registration and descriptor bookkeeping for [`super::Watch`].

use std::collections::HashMap;
use std::fs::File;
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use kqueue::{EventFilter, FilterFlag, Watcher};

use super::Watch;
use crate::watched::{Changes, Targets};

/// A watched folder or log, open only for events (`O_EVTONLY`: it keeps no
/// volume from being ejected and reads nothing).
#[derive(Debug)]
pub(super) struct Place {
    pub(super) file: File,
    pub(super) path: PathBuf,
    pub(super) owner: Option<String>,
    pub(super) log: bool,
}

/// A process watched in a queue of its own, which the main queue watches: a
/// process that ended before it was registered fails its own registration
/// only, never the others'.
pub(super) struct Process {
    pub(super) queue: Watcher,
    pub(super) owner: String,
}

/// Something that could not be watched, looked at every [`super::RECHECK`] instead.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) enum Unwatched {
    Path(PathBuf),
    Process(u32),
}

/// A folder's entries changing, or the folder itself going away.
const FOLDER: FilterFlag = FilterFlag::NOTE_WRITE
    .union(FilterFlag::NOTE_DELETE)
    .union(FilterFlag::NOTE_RENAME);
/// A log written to, or moved aside for a new one.
const LOG: FilterFlag = FOLDER.union(FilterFlag::NOTE_EXTEND);

fn open_for_events(path: &Path) -> io::Result<File> {
    File::options()
        .read(true)
        .custom_flags(libc::O_EVTONLY)
        .open(path)
}

impl Watch {
    pub(super) fn set_places(&mut self, targets: &Targets, found: &mut Changes) {
        let wanted: HashMap<&Path, (Option<&String>, bool)> = targets
            .folders
            .iter()
            .map(|(p, owner)| (p.as_path(), (owner.as_ref(), false)))
            .chain(targets.logs.iter().map(|(p, id)| (p.as_path(), (Some(id), true))))
            .collect();
        let gone: Vec<PathBuf> = self
            .by_path
            .keys()
            .filter(|p| !wanted.contains_key(p.as_path()))
            .cloned()
            .collect();
        for path in gone {
            self.forget(&path);
        }
        self.unwatched.retain(|u, _| match u {
            Unwatched::Path(p) => wanted.contains_key(p.as_path()),
            Unwatched::Process(_) => true,
        });
        for (path, (owner, log)) in wanted {
            if self.by_path.contains_key(path) {
                continue;
            }
            let key = Unwatched::Path(path.to_owned());
            let file = match open_for_events(path) {
                Ok(f) => f,
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    self.unwatched.remove(&key);
                    continue;
                }
                Err(e) => {
                    if !self.unwatched.contains_key(&key) {
                        eprintln!(
                            "anclav: cannot watch {} ({e}); looking at it every {:?}",
                            path.display(),
                            self.recheck
                        );
                    }
                    self.unwatched.insert(key, (owner.cloned(), log));
                    continue;
                }
            };
            let fd = file.as_raw_fd();
            let flags = if log { LOG } else { FOLDER };
            if let Err(e) = self.queue.add_fd(fd, EventFilter::EVFILT_VNODE, flags) {
                eprintln!("anclav: cannot watch {} ({e})", path.display());
                self.unwatched.insert(key, (owner.cloned(), log));
                continue;
            }
            self.added = true;
            self.unwatched.remove(&key);
            found.touch(owner, log);
            self.by_path.insert(path.to_owned(), fd);
            self.places.insert(
                fd,
                Place {
                    file,
                    path: path.to_owned(),
                    owner: owner.cloned(),
                    log,
                },
            );
        }
    }

    pub(super) fn set_processes(&mut self, targets: &Targets, found: &mut Changes) {
        let wanted: HashMap<u32, &String> = targets.processes.iter().map(|(pid, id)| (*pid, id)).collect();
        for pid in self.processes.keys().copied().collect::<Vec<_>>() {
            if !wanted.contains_key(&pid) {
                self.forget_process(pid);
            }
        }
        self.ended.retain(|pid| wanted.contains_key(pid));
        self.unwatched.retain(|u, _| match u {
            Unwatched::Process(pid) => wanted.contains_key(pid),
            Unwatched::Path(_) => true,
        });
        for (pid, owner) in wanted {
            if self.processes.contains_key(&pid) || self.ended.contains(&pid) {
                continue;
            }
            let key = Unwatched::Process(pid);
            match self.watch_process(pid) {
                Ok(Some(queue)) => {
                    self.unwatched.remove(&key);
                    self.by_queue.insert(queue.as_raw_fd(), pid);
                    self.processes.insert(
                        pid,
                        Process {
                            queue,
                            owner: owner.clone(),
                        },
                    );
                    // It may have changed state before its watch began.
                    found.machines.insert(owner.clone());
                }
                Ok(None) => {
                    self.unwatched.remove(&key);
                    self.ended.insert(pid);
                    found.machines.insert(owner.clone());
                }
                Err(e) => {
                    if !self.unwatched.contains_key(&key) {
                        eprintln!(
                            "anclav: cannot watch process {pid} ({e}); looking at it every {:?}",
                            self.recheck
                        );
                    }
                    self.unwatched.insert(key, (Some(owner.clone()), false));
                }
            }
        }
    }

    /// A queue of its own that holds `pid`'s end, watched by the main one;
    /// `None` when the process has already ended.
    fn watch_process(&mut self, pid: u32) -> io::Result<Option<Watcher>> {
        let raw = i32::try_from(pid).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
        let mut queue = Watcher::new()?;
        queue.add_pid(raw, EventFilter::EVFILT_PROC, FilterFlag::NOTE_EXIT)?;
        if queue.watch().is_err() {
            return Ok(None);
        }
        // Its end, should it come before this, is already in its queue: the
        // main queue reports a queue that holds an event at once.
        self.queue
            .add_fd(queue.as_raw_fd(), EventFilter::EVFILT_READ, FilterFlag::empty())?;
        self.added = true;
        Ok(Some(queue))
    }

    pub(super) fn forget(&mut self, path: &Path) {
        if let Some(fd) = self.by_path.remove(path)
            && let Some(place) = self.places.remove(&fd)
        {
            let _ = self
                .queue
                .remove_fd(place.file.as_raw_fd(), EventFilter::EVFILT_VNODE);
            // Closed only now that the queue no longer names it.
            drop(place);
        }
    }

    pub(super) fn forget_process(&mut self, pid: u32) {
        if let Some(p) = self.processes.remove(&pid) {
            let fd = p.queue.as_raw_fd();
            let _ = self.queue.remove_fd(fd, EventFilter::EVFILT_READ);
            self.by_queue.remove(&fd);
        }
    }
}
