//! The machine's projects: one sync engine each, on its own thread, from the moment
//! the guest is ready until the machine stops. A stop syncs once more first.

use std::cell::Cell;
use std::collections::HashMap;
use std::os::unix::net::UnixStream;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use anclav_domain::{Failure, Fault, GuestVersion, SyncReport, ToReview};
use anclav_sync::{Limits, Project, Status, Wake};
use anclav_vmm_protocol::{Phase, ProjectSpec, ProjectStatus, SYNC_SOCKET};

use crate::idle::Idle;
use crate::status::StatusBoard;

/// The longest the guest may take to become ready before the projects give up.
const READY_WAIT: Duration = Duration::from_secs(120);
/// The longest a project's sync takes to answer the person (a cycle may run first).
const ASK_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug, Default)]
struct SyncCycleState {
    completed: u64,
    pending: usize,
    stopped: bool,
}

#[derive(Debug, Default)]
struct SyncCycle {
    state: Mutex<SyncCycleState>,
    cv: Condvar,
}

impl SyncCycle {
    fn generation(&self) -> u64 {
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

    fn wait_past(&self, before: u64, timeout: Duration) -> bool {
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

#[derive(Debug)]
struct RunningProject {
    spec: ProjectSpec,
    wake: Sender<Wake>,
    cycle: Arc<SyncCycle>,
}

#[derive(Debug)]
pub struct Projects {
    run_dir: PathBuf,
    records: PathBuf, // where each project's sync state is kept
    markers: Vec<String>,
    board: Arc<StatusBoard>,
    /// Told when a sync moved files: the machine is in use.
    idle: Arc<Idle>,
    running: Mutex<HashMap<String, RunningProject>>,
    /// Serializes `finish()` so concurrent stops wait for in-flight final sync.
    finish_gate: Mutex<()>,
    stopped: AtomicBool,
}

impl Projects {
    /// Records in a container: an unfinished last sync stays readable once it is closed.
    fn unsynced_marker(&self, name: &str) -> Option<PathBuf> {
        let dir = self.run_dir.join(anclav_vmm_protocol::UNSYNCED_DIR);
        (self.records != self.run_dir).then(|| dir.join(name))
    }

    pub fn new(
        run_dir: PathBuf,
        records: PathBuf,
        markers: Vec<String>,
        board: Arc<StatusBoard>,
        idle: Arc<Idle>,
    ) -> Arc<Self> {
        Arc::new(Self {
            run_dir,
            records,
            markers,
            board,
            idle,
            running: Mutex::new(HashMap::new()),
            finish_gate: Mutex::new(()),
            stopped: AtomicBool::new(false),
        })
    }

    /// Starts `specs` once the guest says it is ready (its sync server listens then).
    pub fn start_when_ready(self: &Arc<Self>, specs: Vec<ProjectSpec>) -> std::io::Result<()> {
        if specs.is_empty() {
            return Ok(());
        }
        let me = Arc::clone(self);
        std::thread::Builder::new()
            .name("sync-start".into())
            .spawn(move || {
                let t = Instant::now();
                while t.elapsed() < READY_WAIT {
                    match me.board.wait_settled(READY_WAIT).phase {
                        Phase::Ready => return me.set(specs),
                        Phase::Booting => {}
                        _ => return,
                    }
                }
            })?;
        Ok(())
    }

    /// Makes the running projects `specs`: removed or changed ones stop, new ones start.
    pub fn set(&self, specs: Vec<ProjectSpec>) {
        let mut running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
        if self.stopped.load(Ordering::Acquire) {
            return;
        }
        running.retain(|name, entry| {
            let keep = specs.contains(&entry.spec);
            if !keep {
                let _ = entry.wake.send(Wake::Stop);
                self.board.set_project(name, None);
            }
            keep
        });
        for spec in specs {
            if !running.contains_key(&spec.name) {
                let name = spec.name.clone();
                match self.start(spec.clone()) {
                    Ok((wake, cycle)) => {
                        running.insert(name, RunningProject { spec, wake, cycle });
                    }
                    Err(e) => self
                        .board
                        .set_project(&name, Some(failed(&name, e.fault, &e.detail))),
                }
            }
        }
    }

    fn start(&self, spec: ProjectSpec) -> Result<(Sender<Wake>, Arc<SyncCycle>), Failure> {
        // Without the person's home and name to look for, nothing is sent at all.
        if self.markers.is_empty() {
            return Err(Failure::new(
                Fault::NoAccount,
                "the host's account could not be read, so nothing is synced",
            ));
        }
        let meta = std::fs::symlink_metadata(&spec.host_path).map_err(|e| {
            Failure::new(
                Fault::SyncFailed,
                format!("project folder {}: {e}", spec.host_path.display()),
            )
        })?;
        if !meta.file_type().is_dir() {
            return Err(Failure::new(
                Fault::SyncFailed,
                format!(
                    "project folder {} must be a real directory (not a symlink or file)",
                    spec.host_path.display()
                ),
            ));
        }
        let mut markers = self.markers.clone();
        if !spec.allow_private_keys {
            markers.push(anclav_sync::PRIVATE_KEY_MARKER.to_owned());
        }
        let project = Project {
            name: spec.name.clone(),
            host_dir: spec.host_path,
            guest_dir: spec.guest_path,
            ignore: spec.ignore,
            markers,
            state_file: self
                .records
                .join(anclav_vmm_protocol::sync_state_file(&spec.name)),
            binding: spec.binding,
            limits: Limits {
                max_file: spec.limits.max_file,
                max_total: spec.limits.max_total,
                min_free: spec.limits.min_free,
            },
            keep_git_identity: spec.keep_git_identity,
            unsynced_marker: self.unsynced_marker(&spec.name),
        };
        let socket = self.run_dir.join(SYNC_SOCKET);
        let board = Arc::clone(&self.board);
        let idle = Arc::clone(&self.idle);
        let (tx, rx) = mpsc::channel();
        let wake = tx.clone();
        let cycle = Arc::new(SyncCycle::default());
        let thread_cycle = Arc::clone(&cycle);
        let name = spec.name;
        board.set_project(&name, Some(starting(&name)));
        std::thread::Builder::new()
            .name(format!("sync-{name}"))
            .spawn(move || {
                let made = Cell::new(0);
                let report = |s: &Status| {
                    if s.made > made.replace(s.made) {
                        idle.touch(anclav_domain::IdleReason::Sync);
                    }
                    board.set_project(&name, Some(reported(&name, s)));
                    thread_cycle.mark_reported(s.pending);
                };
                let ran = catch_unwind(AssertUnwindSafe(|| {
                    anclav_sync::run(project, || UnixStream::connect(&socket), &wake, &rx, report);
                }));
                thread_cycle.mark_stopped();
                if ran.is_err() {
                    let detail = "the sync stopped unexpectedly";
                    board.set_project(&name, Some(failed(&name, Fault::SyncFailed, detail)));
                }
            })
            .map_err(|e| Failure::new(Fault::SyncFailed, format!("start the sync: {e}")))?;
        Ok((tx, cycle))
    }

    /// Triggers a full guest sync cycle for `project` and waits up to `timeout` for it to settle.
    pub fn flush(&self, project: &str, timeout: Duration) -> bool {
        let Some((wake, cycle)) = ({
            let running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
            running
                .get(project)
                .map(|entry| (entry.wake.clone(), Arc::clone(&entry.cycle)))
        }) else {
            return false;
        };
        let before = cycle.generation();
        if wake.send(Wake::Guest(None)).is_err() {
            return false;
        }
        cycle.wait_past(before, timeout)
    }

    /// Asks a project to apply the guest's version of a file waiting for review,
    /// if it is still the one with `hash`.
    pub fn accept(&self, project: &str, path: &str, hash: &str) -> Result<(), String> {
        self.ask(project, |done| Wake::Accept {
            path: path.to_owned(),
            hash: hash.to_owned(),
            done,
        })
    }

    /// The guest's version of a project's file waiting for review.
    pub fn look(&self, project: &str, path: &str) -> Result<GuestVersion, String> {
        let seen = self.ask(project, |done| Wake::Look(path.to_owned(), done))?;
        Ok(GuestVersion::seen(seen.hash.to_string(), seen.size, seen.head))
    }

    /// Sends a project's sync loop an ask and waits for its answer.
    fn ask<T>(
        &self,
        project: &str,
        ask: impl FnOnce(Sender<Result<T, String>>) -> Wake,
    ) -> Result<T, String> {
        let wake = {
            let running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
            let entry = running
                .get(project)
                .ok_or_else(|| format!("no project {project}"))?;
            entry.wake.clone()
        };
        let (tx, rx) = mpsc::channel();
        wake.send(ask(tx))
            .map_err(|_| "the project's sync has stopped".to_owned())?;
        rx.recv_timeout(ASK_TIMEOUT)
            .map_err(|_| "the project's sync did not answer".to_owned())?
    }

    /// One more cycle for every project, then they end; waits at most `timeout`.
    /// Serialized via `finish_gate` so concurrent stops wait for in-flight sync.
    pub fn finish(&self, timeout: Duration) {
        let _gate = self.finish_gate.lock().unwrap_or_else(PoisonError::into_inner);
        let running = {
            let mut map = self.running.lock().unwrap_or_else(PoisonError::into_inner);
            self.stopped.store(true, Ordering::Release);
            std::mem::take(&mut *map)
        };
        let (done_tx, done_rx) = mpsc::channel();
        let mut waiting = 0;
        for (_, entry) in running {
            if entry.wake.send(Wake::Finish(done_tx.clone())).is_ok() {
                waiting += 1;
            }
        }
        let deadline = Instant::now() + timeout;
        for _ in 0..waiting {
            let left = deadline.saturating_duration_since(Instant::now());
            if done_rx.recv_timeout(left).is_err() {
                return;
            }
        }
    }
}

/// What the status shows of a project: the line `anclav project list` prints, and
/// its parts for the app.
fn reported(name: &str, s: &Status) -> ProjectStatus {
    ProjectStatus {
        name: name.to_owned(),
        state: s.to_string(),
        report: Some(SyncReport {
            pending: s.pending,
            files: s.files,
            conflicts: s.conflicts.clone(),
            conflict_count: s.conflicts.len(),
            held_back: s.held.clone(),
            held_back_count: s.held.len(),
            guest_kept: s.guest_kept.clone(),
            guest_kept_count: s.guest_kept.len(),
            not_synced: s.skipped,
            put_back: s.put_back,
            review_count: s.review.len(),
            to_review: s
                .review
                .iter()
                .map(|r| ToReview {
                    path: r.path.clone(),
                    hash: r.hash.to_string(),
                })
                .collect(),
            mac_hooks: s.mac_hooks.clone(),
            error: s.error.as_ref().map(ToString::to_string),
            fault: s.error.as_ref().map(fault),
        }),
    }
}

/// A project whose sync does not run at all; `detail`: the log's English.
fn failed(name: &str, fault: Fault, detail: &str) -> ProjectStatus {
    let mut status = reported(name, &Status::default());
    status.state = format!("error: {detail}");
    if let Some(r) = status.report.as_mut() {
        r.error = Some(detail.to_owned());
        r.fault = Some(fault);
    }
    status
}

/// Before the first cycle: no parts to show yet.
fn starting(name: &str) -> ProjectStatus {
    ProjectStatus {
        name: name.to_owned(),
        state: "starting".into(),
        report: None,
    }
}

#[path = "projects_fault.rs"]
mod fault;
use fault::fault;

#[cfg(test)]
#[path = "projects_tests.rs"]
mod tests;
