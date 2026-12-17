//! Change notices for a project folder (`FSEvents` on the host, inotify in the guest),
//! settled for a moment so a burst of writes makes one notice.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};

use crate::ignore::Ignore;

/// Quiet time after a change before it is reported, so a save of many files is one.
pub const SETTLE: Duration = Duration::from_millis(50);
/// The longest a burst is waited for before it is reported anyway.
pub const SETTLE_AT_MOST: Duration = Duration::from_secs(1);
/// More paths than this in one burst (a checkout, a build) make a full scan instead.
const MAX_PATHS: usize = 10_000;
/// When no watch can be made (the system's limit of watches is reached), a full
/// read this often instead: slower to notice, never stuck.
pub const POLL_INSTEAD: Duration = Duration::from_secs(10);
/// How often a watch whose folder went (moved away, removed) looks for a folder
/// made again at its path (inotify: the folder's watch went with it).
const ROOT_AGAIN: Duration = Duration::from_secs(1);

type Message = Option<notify::Result<Event>>;

/// A watched folder; [`Watch::run`] reports until stopped.
#[derive(Debug)]
pub struct Watch {
    roots: [PathBuf; 2],
    tx: Sender<Message>,
    rx: Receiver<Message>,
    watcher: RecommendedWatcher,
}

/// Ends a [`Watch::run`] from another thread.
#[derive(Debug, Clone)]
pub struct Stopper(Sender<Message>);

impl Stopper {
    pub fn stop(&self) {
        let _ = self.0.send(None);
    }
}

/// A watch started on its own thread so slow watcher setup (`FSEvents` on a busy
/// Mac) never holds up the first sync or a stop.
#[derive(Debug)]
pub struct Running(Arc<Mutex<RunningState>>);

#[derive(Debug, Default)]
struct RunningState {
    stopped: bool,
    stopper: Option<Stopper>,
}

impl Running {
    /// Ends the watch (or cancels it as soon as its setup finishes).
    pub fn stop(&self) {
        let stopper = {
            let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            state.stopped = true;
            state.stopper.take()
        };
        if let Some(s) = stopper {
            s.stop();
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop();
    }
}

impl Watch {
    /// Starts watching `root` on a background thread named `thread_name`. Once the
    /// watch is active it reports `None` (a full scan to catch changes written while
    /// it was starting), then every settled burst until stopped or `changed` returns
    /// false.
    #[must_use]
    pub fn spawn(
        thread_name: &str,
        root: PathBuf,
        ignore: Ignore,
        mut changed: impl FnMut(Option<Vec<String>>) -> bool + Send + 'static,
    ) -> Running {
        let running = Running(Arc::new(Mutex::new(RunningState::default())));
        let bg = Arc::clone(&running.0);
        let _ = std::thread::Builder::new()
            .name(thread_name.into())
            .spawn(move || {
                let Ok(watch) = Self::new(&root, &ignore) else {
                    // A full read now and then instead, until stopped.
                    while !bg.lock().unwrap_or_else(PoisonError::into_inner).stopped && changed(None) {
                        std::thread::sleep(POLL_INSTEAD);
                    }
                    return;
                };
                {
                    let mut state = bg.lock().unwrap_or_else(PoisonError::into_inner);
                    if state.stopped {
                        return;
                    }
                    state.stopper = Some(watch.stopper());
                }
                if !changed(None) {
                    return;
                }
                watch.run(&ignore, changed);
            });
        running
    }
    /// Watches `root`. `FSEvents` watches a whole tree at no cost per folder; inotify
    /// costs a watch per folder against a system-wide limit, so there only the
    /// folders the sync reads are watched (not `node_modules`, `target`…), and a
    /// folder made later is added as it appears.
    pub fn new(root: &Path, ignore: &Ignore) -> notify::Result<Self> {
        let (tx, rx) = mpsc::channel();
        let events = tx.clone();
        let mut watcher = notify::recommended_watcher(move |e| {
            let _ = events.send(Some(e));
        })?;
        if cfg!(target_os = "linux") {
            watch_folders(&mut watcher, root, ignore)?;
        } else {
            watcher.watch(root, RecursiveMode::Recursive)?;
        }
        // macOS reports paths below /private for folders reached through /var or /tmp.
        let real = root.canonicalize().unwrap_or_else(|_| root.to_owned());
        Ok(Self {
            roots: [root.to_owned(), real],
            tx,
            rx,
            watcher,
        })
    }

    pub fn stopper(&self) -> Stopper {
        Stopper(self.tx.clone())
    }

    /// Adds what an event names to `paths` (relative, without ignored or temporary
    /// files); `false` when it asks for a full scan (the system lost track, or a path
    /// outside the project, or the project itself).
    fn collect(&self, ignore: &Ignore, event: &notify::Result<Event>, paths: &mut BTreeSet<String>) -> bool {
        let Ok(event) = event else { return false };
        if event.need_rescan() {
            return false;
        }
        // Opening and reading (inotify reports them; our own scans do it) change nothing.
        if matches!(event.kind, EventKind::Access(_)) {
            return true;
        }
        for p in &event.paths {
            let Some(rel) = self.roots.iter().find_map(|r| p.strip_prefix(r).ok()) else {
                return false;
            };
            let Some(rel) = rel.to_str() else { return false };
            if rel.is_empty() {
                return false;
            }
            if !rel.split('/').any(|n| ignore.skips(n)) {
                paths.insert(rel.to_owned());
            }
        }
        true
    }

    /// Watches the folders among `paths` that are new (one watch per folder); false
    /// when the system's limit of watches is reached (a full read covers them).
    fn watch_new_folders(&mut self, ignore: &Ignore, paths: &BTreeSet<String>) -> bool {
        paths
            .iter()
            .map(|p| self.roots[0].join(p))
            .filter(|full| full.symlink_metadata().is_ok_and(|m| m.is_dir()))
            .all(|full| watch_folders(&mut self.watcher, &full, ignore).is_ok())
    }

    /// Watches every folder of the tree (one already watched costs nothing); a
    /// project folder that went is waited for and watched once made again at its
    /// path (an agent cloned it anew). False when the watch was stopped meanwhile.
    fn watch_again(&mut self, ignore: &Ignore) -> bool {
        loop {
            // Past the system's limit, or not watchable: the full read that
            // follows covers what is there.
            if watch_folders(&mut self.watcher, &self.roots[0], ignore).is_ok()
                || self.roots[0].symlink_metadata().is_ok()
            {
                return true;
            }
            // What arrives meanwhile is covered by the full read that follows.
            match self.rx.recv_timeout(ROOT_AGAIN) {
                Ok(None) | Err(mpsc::RecvTimeoutError::Disconnected) => return false,
                Ok(Some(_)) | Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
        }
    }

    /// Calls `changed` after each settled burst of changes with the paths they named
    /// (`None`: scan everything), until it returns false or the watch is stopped.
    pub fn run(mut self, ignore: &Ignore, mut changed: impl FnMut(Option<Vec<String>>) -> bool) {
        loop {
            let Ok(Some(first)) = self.rx.recv() else { return };
            let mut paths = BTreeSet::new();
            let mut exact = self.collect(ignore, &first, &mut paths);
            let started = Instant::now();
            // A build that keeps writing is reported at least once a second.
            while started.elapsed() < SETTLE_AT_MOST {
                match self.rx.recv_timeout(SETTLE) {
                    Ok(Some(more)) if exact => exact = self.collect(ignore, &more, &mut paths),
                    Ok(Some(_)) => {}
                    Err(mpsc::RecvTimeoutError::Timeout) => break,
                    Ok(None) | Err(mpsc::RecvTimeoutError::Disconnected) => return,
                }
                // A burst too large to list is a full scan.
                if paths.len() > MAX_PATHS {
                    exact = false;
                    paths.clear();
                }
            }
            if cfg!(target_os = "linux") {
                if exact && !self.watch_new_folders(ignore, &paths) {
                    exact = false;
                }
                // Too much to list, or the system lost track: the folders made
                // meanwhile were not named, so every folder is watched again.
                if !exact && !self.watch_again(ignore) {
                    return;
                }
            }
            let report = if exact {
                if paths.is_empty() {
                    continue;
                }
                Some(paths.into_iter().collect())
            } else {
                None
            };
            if !changed(report) {
                return;
            }
        }
    }
}

/// Watches `top` and every folder under it the sync reads, each on its own (links
/// not followed). Fails only when `top` cannot be watched or the system's limit
/// of watches is reached; a folder that went meanwhile is skipped.
fn watch_folders(watcher: &mut RecommendedWatcher, top: &Path, ignore: &Ignore) -> notify::Result<()> {
    watcher.watch(top, RecursiveMode::NonRecursive)?;
    let mut dirs = vec![top.to_owned()];
    while let Some(dir) = dirs.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            let skipped = e.file_name().to_str().is_none_or(|n| ignore.skips(n));
            if skipped || !e.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            match watcher.watch(&e.path(), RecursiveMode::NonRecursive) {
                Ok(()) => dirs.push(e.path()),
                Err(err) if matches!(err.kind, notify::ErrorKind::MaxFilesWatch) => return Err(err),
                Err(_) => {}
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_made_after_the_watch_started_is_watched_too() {
        let dir = tempfile::tempdir().unwrap();
        let ignore = Ignore::with(&[]);
        let watch = Watch::new(dir.path(), &ignore).unwrap();
        let stopper = watch.stopper();
        let (tx, rx) = mpsc::channel();
        let running = std::thread::spawn(move || {
            watch.run(&Ignore::with(&[]), |paths| tx.send(paths).is_ok());
        });
        std::fs::create_dir(dir.path().join("new")).unwrap();
        // Once the folder was noticed (and, with inotify, watched), a file in it.
        let _ = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        std::fs::write(dir.path().join("new/f.txt"), "x").unwrap();
        let seen = (0..20)
            .filter_map(|_| rx.recv_timeout(Duration::from_millis(500)).ok())
            .any(|paths| paths.is_none_or(|p| p.iter().any(|p| p == "new/f.txt")));
        stopper.stop();
        running.join().unwrap();
        assert!(seen, "a change inside the new folder is reported");
    }

    /// Reports until none comes for a while.
    fn quiet(rx: &Receiver<Option<Vec<String>>>) {
        while rx.recv_timeout(Duration::from_secs(2)).is_ok() {}
    }

    #[test]
    fn folders_made_in_a_burst_too_large_to_list_are_watched_too() {
        use notify::event::CreateKind;

        let dir = tempfile::tempdir().unwrap();
        let watch = Watch::new(dir.path(), &Ignore::with(&[])).unwrap();
        // New folders while the burst goes on (a checkout), never named to the
        // watch: on Linux only the full read after the burst can find them.
        std::fs::create_dir_all(dir.path().join("late/deeper")).unwrap();
        // The burst itself, more than can be listed, all queued before the watch
        // reads any of it: one burst however slow the computer is (made by
        // writing files, its notices could arrive in pieces under load).
        for i in 0..=MAX_PATHS {
            let made = Event::new(EventKind::Create(CreateKind::File))
                .add_path(dir.path().join("many").join(i.to_string()));
            watch.tx.send(Some(Ok(made))).unwrap();
        }
        let stopper = watch.stopper();
        let (tx, rx) = mpsc::channel();
        let running = std::thread::spawn(move || {
            watch.run(&Ignore::with(&[]), |paths| tx.send(paths).is_ok());
        });
        assert!(
            rx.recv_timeout(Duration::from_secs(10)).unwrap().is_none(),
            "a full read"
        );
        quiet(&rx);
        std::fs::write(dir.path().join("late/deeper/f.txt"), "x").unwrap();
        let named = |paths: &Option<Vec<String>>| {
            paths.as_ref().map_or(!cfg!(target_os = "linux"), |p| {
                p.iter().any(|p| p == "late/deeper/f.txt")
            })
        };
        let seen = (0..10)
            .filter_map(|_| rx.recv_timeout(Duration::from_millis(500)).ok())
            .any(|paths| named(&paths));
        stopper.stop();
        running.join().unwrap();
        assert!(
            seen,
            "an edit in a folder made during the burst is reported by its path"
        );
    }

    /// inotify's watch goes with its folder; `FSEvents` watches the path.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_project_folder_made_again_at_its_path_is_watched() {
        let top = tempfile::tempdir().unwrap();
        let root = top.path().join("proj");
        std::fs::create_dir(&root).unwrap();
        let watch = Watch::new(&root, &Ignore::with(&[])).unwrap();
        let stopper = watch.stopper();
        let (tx, rx) = mpsc::channel();
        let running = std::thread::spawn(move || {
            watch.run(&Ignore::with(&[]), |paths| tx.send(paths).is_ok());
        });
        // An agent clones the project again: removed, then made anew a moment later.
        std::fs::remove_dir(&root).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        std::fs::create_dir(&root).unwrap();
        quiet(&rx);
        std::fs::write(root.join("new.txt"), "x").unwrap();
        let seen = (0..10)
            .filter_map(|_| rx.recv_timeout(Duration::from_millis(500)).ok())
            .any(|paths| paths.is_none_or(|p| p.iter().any(|p| p == "new.txt")));
        stopper.stop();
        running.join().unwrap();
        assert!(seen, "a change in the folder made again is reported");
    }
}
