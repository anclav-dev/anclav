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

type Message = Option<notify::Result<Event>>;

/// A watched folder; [`Watch::run`] reports until stopped.
#[derive(Debug)]
pub struct Watch {
    roots: [PathBuf; 2],
    tx: Sender<Message>,
    rx: Receiver<Message>,
    _watcher: RecommendedWatcher,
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
                let Ok(watch) = Self::new(&root) else { return };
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
    pub fn new(root: &Path) -> notify::Result<Self> {
        let (tx, rx) = mpsc::channel();
        let events = tx.clone();
        let mut watcher = notify::recommended_watcher(move |e| {
            let _ = events.send(Some(e));
        })?;
        watcher.watch(root, RecursiveMode::Recursive)?;
        // macOS reports paths below /private for folders reached through /var or /tmp.
        let real = root.canonicalize().unwrap_or_else(|_| root.to_owned());
        Ok(Self {
            roots: [root.to_owned(), real],
            tx,
            rx,
            _watcher: watcher,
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

    /// Calls `changed` after each settled burst of changes with the paths they named
    /// (`None`: scan everything), until it returns false or the watch is stopped.
    pub fn run(self, ignore: &Ignore, mut changed: impl FnMut(Option<Vec<String>>) -> bool) {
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
