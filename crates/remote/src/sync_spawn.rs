//! Project validation, advisory lockfile (`sync.lock`), thread spawning, and
//! bounded exit waiting for `RemoteSync`.

use std::fs::OpenOptions;
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::net::UnixStream;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use anclav_domain::{Failure, Fault, ProfileId};
use anclav_sync::{Limits, Project, Status, Wake};
use anclav_vmm_protocol::lock::FileLock;
use anclav_vmm_protocol::{ProjectSpec, SYNC_SOCKET};

use super::activity::{SyncActivity, TOUCH_COOLDOWN, touch};
use super::report::{failed, reported, starting, update_status};
use super::{RemoteSync, Running, State};
use crate::machines::private_dir;

/// Per-profile advisory lockfile held while this process supervises sync loops.
pub(super) const SYNC_LOCK: &str = "sync.lock";
const PRIVATE_FILE: u32 = 0o600;
/// Upper bound to wait for a stopping or superseded `sync-<name>` thread to exit.
const STOP_WAIT: Duration = Duration::from_secs(5);

pub(super) type StopEntry = (String, Sender<Wake>, Receiver<()>);
type SpawnedProject = (u64, Sender<Wake>, Receiver<()>, Arc<SyncCycle>);

#[derive(Debug, Default)]
struct SyncCycleState {
    completed: u64,
    pending: usize,
    stopped: bool,
}

/// Per-project sync cycle tracker allowing callers (e.g., `anclav-host-bridge`)
/// to trigger a guest sync cycle and wait until it settles.
#[derive(Debug, Default)]
pub(super) struct SyncCycle {
    state: Mutex<SyncCycleState>,
    cv: Condvar,
}

impl SyncCycle {
    pub(super) fn generation(&self) -> u64 {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .completed
    }

    fn mark_reported(&self, pending: usize) {
        let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        st.completed = st.completed.wrapping_add(1);
        st.pending = pending;
        self.cv.notify_all();
    }

    fn mark_stopped(&self) {
        let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        st.stopped = true;
        self.cv.notify_all();
    }

    pub(super) fn wait_past(&self, before: u64, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        while !st.stopped && (st.completed == before || st.pending > 0) {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            let (guard, wait_res) = self
                .cv
                .wait_timeout(st, left)
                .unwrap_or_else(PoisonError::into_inner);
            st = guard;
            if wait_res.timed_out() && (st.completed == before || st.pending > 0) {
                return false;
            }
        }
        !st.stopped
    }
}

/// Acquires a non-blocking exclusive flock on `<state_dir>/sync.lock` (`0o600`).
/// Returns `Ok(None)` when another process already supervises this profile (`WouldBlock`).
pub(super) fn try_lock_sync(state_dir: &Path) -> std::io::Result<Option<FileLock>> {
    private_dir(state_dir)?;
    let f = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .mode(PRIVATE_FILE)
        .open(state_dir.join(SYNC_LOCK))?;
    FileLock::try_exclusive(f)
}

/// Sends `Wake::Stop` to each entry and optionally waits up to `STOP_WAIT` for exit.
pub(super) fn stop_and_await(entries: Vec<StopEntry>, wait: bool) {
    for (_, wake, _) in &entries {
        let _ = wake.send(Wake::Stop);
    }
    if !wait || entries.is_empty() {
        return;
    }
    let deadline = Instant::now() + STOP_WAIT;
    for (_, _, done) in entries {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        let _ = done.recv_timeout(left);
    }
}

/// Validates a project spec, ensures `state_dir` is `0o700`, and builds an
/// `anclav_sync::Project` with host privacy markers (failing closed if empty).
fn build_project(host_markers: &[String], state_dir: &Path, spec: ProjectSpec) -> Result<Project, Failure> {
    // Without the person's home and name to look for, nothing is sent at all.
    if host_markers.is_empty() {
        return Err(Failure::new(
            Fault::NoAccount,
            "the host's account could not be read, so nothing is synced",
        ));
    }
    if !anclav_sync::valid_project_name(&spec.name) {
        return Err(Failure::new(
            Fault::SyncFailed,
            format!("invalid project name: {}", spec.name),
        ));
    }
    private_dir(state_dir).map_err(|e| Failure::new(Fault::SyncFailed, format!("sync state folder: {e}")))?;
    let mut markers = host_markers.to_vec();
    if !spec.allow_private_keys {
        markers.push(anclav_sync::PRIVATE_KEY_MARKER.to_owned());
    }
    Ok(Project {
        name: spec.name.clone(),
        host_dir: spec.host_path,
        guest_dir: spec.guest_path,
        ignore: spec.ignore,
        markers,
        state_file: state_dir.join(format!("sync-{}.json", spec.name)),
        binding: spec.binding,
        limits: Limits {
            max_file: spec.limits.max_file,
            max_total: spec.limits.max_total,
            min_free: spec.limits.min_free,
        },
        keep_git_identity: spec.keep_git_identity,
        unsynced_marker: None,
    })
}

impl RemoteSync {
    pub(super) fn start_missing(
        self: &Arc<Self>,
        state: &mut State,
        id: &ProfileId,
        socket_dir: &Path,
        state_dir: &Path,
        specs: Vec<ProjectSpec>,
    ) -> bool {
        let mut changed = false;
        for spec in specs {
            if state.running.get(id).is_some_and(|m| m.contains_key(&spec.name)) {
                continue;
            }
            let name = spec.name.clone();
            let project = match build_project(&self.host_markers, state_dir, spec.clone()) {
                Ok(p) => p,
                Err(e) => {
                    let (capped, full) = failed(&name, e.fault, &e.detail);
                    changed |= update_status(state, id, &name, Some(capped), Some(full));
                    continue;
                }
            };
            if !state.locks.contains_key(id) {
                match try_lock_sync(state_dir) {
                    Ok(Some(file)) => {
                        state.locks.insert(id.clone(), file);
                    }
                    Ok(None) => return changed,
                    Err(e) => {
                        let (capped, full) = failed(&name, Fault::SyncFailed, &format!("sync lock: {e}"));
                        changed |= update_status(state, id, &name, Some(capped), Some(full));
                        continue;
                    }
                }
            }
            match self.spawn_project(id, socket_dir, project) {
                Ok((run_id, wake, done, cycle)) => {
                    state.running.entry(id.clone()).or_default().insert(
                        name.clone(),
                        Running {
                            spec,
                            wake,
                            done,
                            cycle,
                            run_id,
                        },
                    );
                    changed |= update_status(state, id, &name, Some(starting(&name)), None);
                }
                Err(e) => {
                    let (capped, full) = failed(&name, e.fault, &e.detail);
                    changed |= update_status(state, id, &name, Some(capped), Some(full));
                }
            }
        }
        changed
    }

    fn spawn_project(
        self: &Arc<Self>,
        id: &ProfileId,
        socket_dir: &Path,
        project: Project,
    ) -> Result<SpawnedProject, Failure> {
        let name = project.name.clone();
        let socket = socket_dir.join(SYNC_SOCKET);
        let me = Arc::clone(self);
        let profile_id = id.clone();
        let run_id = self.next_run.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = mpsc::channel();
        let (done_tx, done_rx) = mpsc::channel();
        let wake = tx.clone();
        let cycle = Arc::new(SyncCycle::default());
        let thread_cycle = Arc::clone(&cycle);
        let control_dir = socket_dir.to_path_buf();
        std::thread::Builder::new()
            .name(format!("sync-{name}"))
            .spawn(move || {
                let _done = done_tx;
                let activity = SyncActivity::new(TOUCH_COOLDOWN);
                let report = |s: &Status| {
                    if activity.moved(s.made, Instant::now()) {
                        touch(&control_dir, &profile_id);
                    }
                    let (capped, full) = reported(&name, s);
                    me.record_status(&profile_id, &name, run_id, capped, Some(full));
                    thread_cycle.mark_reported(s.pending);
                };
                let ran = catch_unwind(AssertUnwindSafe(|| {
                    anclav_sync::run(project, || UnixStream::connect(&socket), &wake, &rx, report);
                }));
                thread_cycle.mark_stopped();
                if ran.is_err() {
                    let (capped, full) = failed(&name, Fault::SyncFailed, "the sync stopped unexpectedly");
                    me.record_status(&profile_id, &name, run_id, capped, Some(full));
                }
            })
            .map_err(|e| Failure::new(Fault::SyncFailed, format!("start the sync: {e}")))?;
        Ok((run_id, tx, done_rx, cycle))
    }
}
