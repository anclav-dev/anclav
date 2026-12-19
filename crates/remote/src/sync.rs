//! Host-side project sync supervisor for machines on servers (ADR 0019, Phase 7b):
//! each project runs its own `anclav_sync` thread on this computer over the
//! forwarded `sync.sock`, keeping host paths, usernames, and privacy markers
//! off the remote server.

#[path = "sync_activity.rs"]
mod activity;
#[path = "sync_report.rs"]
mod report;
#[path = "sync_spawn.rs"]
mod spawn;

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::atomic::AtomicU64;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use anclav_app::ProjectSync;
use anclav_domain::{GuestVersion, ProfileId, SyncReport};
use anclav_sync::Wake;
use anclav_vmm_protocol::ProjectSpec;
use anclav_vmm_protocol::lock::FileLock;

use report::{prune_removed, release_unused_lock, running_matches, update_status};
pub(crate) use report::{remove_if_exists, unsynced};
use spawn::{StopEntry, SyncCycle, stop_and_await};

/// Longest a project's sync may take to answer a review ask (a cycle may run first).
const ASK_TIMEOUT: Duration = Duration::from_secs(30);
/// Longest a machine's projects get for their final sync cycle before stop.
pub(crate) const LAST_SYNC: Duration = Duration::from_secs(60);

/// Callback invoked whenever a profile's capped project sync state changes.
pub type SyncObserver = Arc<dyn Fn(&ProfileId) + Send + Sync>;

struct Running {
    spec: ProjectSpec,
    wake: Sender<Wake>,
    done: Receiver<()>,
    cycle: Arc<SyncCycle>,
    run_id: u64,
}

#[derive(Default)]
struct State {
    running: HashMap<ProfileId, HashMap<String, Running>>,
    statuses: HashMap<ProfileId, BTreeMap<String, ProjectSync>>,
    reports: HashMap<(ProfileId, String), SyncReport>,
    locks: HashMap<ProfileId, FileLock>,
    stopping: HashMap<ProfileId, usize>,
    observer: Option<SyncObserver>,
}

/// Supervises host-side project sync loops for all server profiles.
pub(crate) struct RemoteSync {
    active: bool,
    host_markers: Vec<String>,
    next_run: AtomicU64,
    state: Mutex<State>,
}

impl std::fmt::Debug for RemoteSync {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RemoteSync")
            .field("active", &self.active)
            .field("markers", &self.host_markers.len())
            .finish_non_exhaustive()
    }
}

/// Refcounted guard preventing `reconcile`/`set` from spawning sync loops while stopping.
pub(crate) struct StopGuard<'a> {
    sync: &'a RemoteSync,
    id: ProfileId,
}

impl Drop for StopGuard<'_> {
    fn drop(&mut self) {
        let mut state = self.sync.lock();
        if let Some(count) = state.stopping.get_mut(&self.id) {
            *count -= 1;
            if *count == 0 {
                state.stopping.remove(&self.id);
            }
        }
    }
}

impl RemoteSync {
    /// Passive mode (CLI): never spawns sync threads; `unsynced` and `remove` still work.
    pub(crate) fn inactive() -> Self {
        Self {
            active: false,
            host_markers: Vec::new(),
            next_run: AtomicU64::new(1),
            state: Mutex::default(),
        }
    }

    /// Active mode (desktop): supervises host-side `anclav_sync` threads.
    pub(crate) fn new(host_markers: Vec<String>) -> Self {
        Self {
            active: true,
            host_markers,
            next_run: AtomicU64::new(1),
            state: Mutex::default(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn set_observer(&self, observer: SyncObserver) {
        self.lock().observer = Some(observer);
    }

    pub(crate) fn stopping(&self, id: &ProfileId) -> StopGuard<'_> {
        *self.lock().stopping.entry(id.clone()).or_insert(0) += 1;
        StopGuard {
            sync: self,
            id: id.clone(),
        }
    }

    /// Ensures `id`'s running sync loops match `specs` when not already aligned or stopping.
    pub(crate) fn reconcile(
        self: &Arc<Self>,
        id: &ProfileId,
        socket_dir: &Path,
        state_dir: &Path,
        specs: Vec<ProjectSpec>,
    ) {
        self.apply(id, socket_dir, state_dir, specs, true);
    }

    /// Makes `id`'s running sync loops match `specs`: removed or changed ones stop, new ones start.
    pub(crate) fn set(
        self: &Arc<Self>,
        id: &ProfileId,
        socket_dir: &Path,
        state_dir: &Path,
        specs: Vec<ProjectSpec>,
    ) {
        self.apply(id, socket_dir, state_dir, specs, false);
    }

    fn apply(
        self: &Arc<Self>,
        id: &ProfileId,
        socket_dir: &Path,
        state_dir: &Path,
        specs: Vec<ProjectSpec>,
        only_if_changed: bool,
    ) {
        if !self.active {
            return;
        }
        let (to_stop, replaced, released_lock, notify) = {
            let mut state = self.lock();
            if state.stopping.contains_key(id) {
                return;
            }
            if only_if_changed && running_matches(&state, id, &specs) {
                return;
            }
            let mut to_stop = Vec::new();
            let mut changed = prune_removed(&mut state, id, &specs, &mut to_stop);
            let replacing = to_stop
                .iter()
                .any(|(name, _, _)| specs.iter().any(|s| s.name == *name));
            if replacing {
                let notify = changed.then(|| state.observer.clone()).flatten();
                (to_stop, Some(specs), None, notify)
            } else {
                changed |= self.start_missing(&mut state, id, socket_dir, state_dir, specs);
                let released = release_unused_lock(&mut state, id);
                let notify = changed.then(|| state.observer.clone()).flatten();
                (to_stop, None, released, notify)
            }
        };
        stop_and_await(to_stop, replaced.is_some() || released_lock.is_some());
        drop(released_lock);
        if let Some(specs) = replaced {
            let (notify2, released) = {
                let mut state = self.lock();
                if state.stopping.contains_key(id) {
                    (None, release_unused_lock(&mut state, id))
                } else {
                    let changed = self.start_missing(&mut state, id, socket_dir, state_dir, specs);
                    let released = release_unused_lock(&mut state, id);
                    (changed.then(|| state.observer.clone()).flatten(), released)
                }
            };
            drop(released);
            if let Some(cb) = notify2.or(notify) {
                cb(id);
            }
        } else if let Some(cb) = notify {
            cb(id);
        }
    }

    pub(crate) fn record_status(
        &self,
        id: &ProfileId,
        name: &str,
        run_id: u64,
        capped: ProjectSync,
        full: Option<SyncReport>,
    ) {
        let notify = {
            let mut state = self.lock();
            let current = state
                .running
                .get(id)
                .and_then(|m| m.get(name))
                .is_some_and(|r| r.run_id == run_id);
            if !current {
                return;
            }
            let changed = update_status(&mut state, id, name, Some(capped), full);
            changed.then(|| state.observer.clone()).flatten()
        };
        if let Some(cb) = notify {
            cb(id);
        }
    }

    pub(crate) fn statuses(&self, id: &ProfileId) -> Vec<ProjectSync> {
        self.lock()
            .statuses
            .get(id)
            .map(|m| m.values().cloned().collect())
            .unwrap_or_default()
    }

    pub(crate) fn report(&self, id: &ProfileId, name: &str) -> Option<SyncReport> {
        self.lock().reports.get(&(id.clone(), name.to_owned())).cloned()
    }

    /// Triggers a full guest sync cycle for `(id, project)` and waits up to `timeout` for it to settle.
    pub fn flush(&self, id: &ProfileId, project: &str, timeout: Duration) -> bool {
        let Some((wake, cycle)) = ({
            let state = self.lock();
            state
                .running
                .get(id)
                .and_then(|m| m.get(project))
                .map(|r| (r.wake.clone(), Arc::clone(&r.cycle)))
        }) else {
            return false;
        };
        let before = cycle.generation();
        if wake.send(Wake::Guest(None)).is_err() {
            return false;
        }
        cycle.wait_past(before, timeout)
    }

    pub(crate) fn accept(&self, id: &ProfileId, project: &str, path: &str, hash: &str) -> Result<(), String> {
        self.ask(id, project, |done| Wake::Accept {
            path: path.to_owned(),
            hash: hash.to_owned(),
            done,
        })
    }

    pub(crate) fn look(&self, id: &ProfileId, project: &str, path: &str) -> Result<GuestVersion, String> {
        let seen = self.ask(id, project, |done| Wake::Look(path.to_owned(), done))?;
        Ok(GuestVersion::seen(seen.hash.to_string(), seen.size, seen.head))
    }

    fn ask<T>(
        &self,
        id: &ProfileId,
        project: &str,
        ask: impl FnOnce(Sender<Result<T, String>>) -> Wake,
    ) -> Result<T, String> {
        let wake = {
            let state = self.lock();
            state
                .running
                .get(id)
                .and_then(|m| m.get(project))
                .map(|r| r.wake.clone())
                .ok_or_else(|| {
                    format!(
                        "project sync for {project} is not active in this process; \
                         review it in the running anclav app"
                    )
                })?
        };
        let (tx, rx) = mpsc::channel();
        wake.send(ask(tx))
            .map_err(|_| "the project's sync has stopped".to_owned())?;
        rx.recv_timeout(ASK_TIMEOUT)
            .map_err(|_| "the project's sync did not answer".to_owned())?
    }

    /// Runs one last cycle for every project of `id` and stops them; waits at most `timeout`.
    pub(crate) fn finish(&self, id: &ProfileId, timeout: Duration) {
        let (entries, lock_file, notify) = self.take_profile(id);
        let (done_tx, done_rx) = mpsc::channel();
        let mut waiting = 0usize;
        for (_, wake, _) in &entries {
            if wake.send(Wake::Finish(done_tx.clone())).is_ok() {
                waiting += 1;
            }
        }
        let deadline = Instant::now() + timeout;
        for _ in 0..waiting {
            let left = deadline.saturating_duration_since(Instant::now());
            if done_rx.recv_timeout(left).is_err() {
                break;
            }
        }
        drop(lock_file);
        if let Some(cb) = notify {
            cb(id);
        }
    }

    pub(crate) fn stop_all(&self, id: &ProfileId) {
        let (entries, lock_file, notify) = self.take_profile(id);
        stop_and_await(entries, true);
        drop(lock_file);
        if let Some(cb) = notify {
            cb(id);
        }
    }

    pub(crate) fn stop_everything(&self) {
        let (wakes, locks) = {
            let mut state = self.lock();
            let wakes: Vec<Sender<Wake>> = state
                .running
                .drain()
                .flat_map(|(_, m)| m.into_values().map(|r| r.wake))
                .collect();
            let locks: Vec<FileLock> = state.locks.drain().map(|(_, f)| f).collect();
            state.statuses.clear();
            state.reports.clear();
            state.observer = None;
            (wakes, locks)
        };
        for wake in wakes {
            let _ = wake.send(Wake::Stop);
        }
        drop(locks);
    }

    fn take_profile(&self, id: &ProfileId) -> (Vec<StopEntry>, Option<FileLock>, Option<SyncObserver>) {
        let mut state = self.lock();
        let entries = state
            .running
            .remove(id)
            .map(|m| m.into_iter().map(|(n, r)| (n, r.wake, r.done)).collect())
            .unwrap_or_default();
        let lock_file = state.locks.remove(id);
        let changed = state.statuses.remove(id).is_some();
        state.reports.retain(|(pid, _), _| pid != id);
        (
            entries,
            lock_file,
            changed.then(|| state.observer.clone()).flatten(),
        )
    }
}

impl Drop for RemoteSync {
    fn drop(&mut self) {
        self.stop_everything();
    }
}

#[cfg(test)]
#[path = "sync_tests.rs"]
mod tests;
