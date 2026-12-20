//! Status polling for remote server browser windows (ADR 0019 Phase 7a):
//! local machines emit kqueue file events on `status.json`, whereas a machine
//! on a server updates its status over the forwarded `control.sock`. One
//! bounded watcher per open remote browser window polls status until the
//! browser closes, fails, the machine stops, or the window closes.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Condvar, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use anclav_app::{BrowserStatus, MachineReach, RuntimeStatus};
use anclav_domain::ProfileId;
use tauri::Manager;
use crate::AppHandle;

use crate::{Shared, browser_window};

/// Poll cadence while a remote server browser is launching.
const REMOTE_START_POLL: Duration = Duration::from_millis(500);
/// Poll cadence while live, unreachable, errored, or after startup grace.
const REMOTE_LIVE_POLL: Duration = Duration::from_secs(2);
/// Startup grace window before backing off to [`REMOTE_LIVE_POLL`].
const REMOTE_START_GRACE: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Copy)]
struct WatcherEntry {
    token: u64,
    generation: u64,
}

static NEXT_WATCHER_TOKEN: AtomicU64 = AtomicU64::new(1);
static REMOTE_BROWSER_WATCHERS: OnceLock<Mutex<HashMap<String, WatcherEntry>>> = OnceLock::new();
static WATCHER_WAKE: OnceLock<Condvar> = OnceLock::new();

fn wake_condvar() -> &'static Condvar {
    WATCHER_WAKE.get_or_init(Condvar::new)
}

/// Signals any active remote browser watcher for `id` to stop promptly.
pub(super) fn stop(id: &str) {
    if let Some(active) = REMOTE_BROWSER_WATCHERS.get() {
        let mut map = active.lock().unwrap_or_else(PoisonError::into_inner);
        map.remove(id);
        wake_condvar().notify_all();
    }
}

fn is_active_token(id: &str, token: u64) -> bool {
    let active = REMOTE_BROWSER_WATCHERS.get_or_init(Mutex::default);
    let map = active.lock().unwrap_or_else(PoisonError::into_inner);
    map.get(id).is_some_and(|e| e.token == token)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WaitOutcome {
    Stopped,
    TimedOut,
    Rearmed(u64),
}

fn wait_or_rearm(id: &str, token: u64, seen_gen: u64, delay: Duration) -> WaitOutcome {
    let active = REMOTE_BROWSER_WATCHERS.get_or_init(Mutex::default);
    let deadline = Instant::now() + delay;
    let mut map = active.lock().unwrap_or_else(PoisonError::into_inner);
    loop {
        match map.get(id).copied() {
            Some(e) if e.token == token && e.generation != seen_gen => {
                return WaitOutcome::Rearmed(e.generation);
            }
            Some(e) if e.token == token => {}
            _ => return WaitOutcome::Stopped,
        }
        let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
            return WaitOutcome::TimedOut;
        };
        if remaining.is_zero() {
            return WaitOutcome::TimedOut;
        }
        let (guard, result) = wake_condvar()
            .wait_timeout(map, remaining)
            .unwrap_or_else(PoisonError::into_inner);
        map = guard;
        if result.timed_out() {
            return match map.get(id).copied().filter(|e| e.token == token) {
                None => WaitOutcome::Stopped,
                Some(e) if e.generation != seen_gen => WaitOutcome::Rearmed(e.generation),
                Some(_) => WaitOutcome::TimedOut,
            };
        }
    }
}

struct RemoteWatcherGuard {
    id: String,
    token: u64,
}

impl Drop for RemoteWatcherGuard {
    fn drop(&mut self) {
        if let Some(active) = REMOTE_BROWSER_WATCHERS.get() {
            let mut map = active.lock().unwrap_or_else(PoisonError::into_inner);
            if map.get(&self.id).is_some_and(|e| e.token == self.token) {
                map.remove(&self.id);
            }
        }
    }
}

/// Registers a watcher for `id`: returns `Some((token, 0))` to spawn one, or
/// `None` after bumping the existing watcher's generation so it re-arms instead
/// of exiting.
fn register_watcher(id: &str) -> Option<(u64, u64)> {
    let active = REMOTE_BROWSER_WATCHERS.get_or_init(Mutex::default);
    let mut map = active.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(entry) = map.get_mut(id) {
        entry.generation = entry.generation.wrapping_add(1);
        wake_condvar().notify_all();
        return None;
    }
    let token = NEXT_WATCHER_TOKEN.fetch_add(1, Ordering::Relaxed);
    map.insert(id.to_owned(), WatcherEntry { token, generation: 0 });
    Some((token, 0))
}

/// Atomically checks whether `follow` bumped the generation before a stopping
/// watcher exits: returns `Some(next_gen)` to re-arm, or removes `id` under
/// the same lock and returns `None` to exit.
fn finish_or_rearm(id: &str, token: u64, seen_gen: u64) -> Option<u64> {
    let active = REMOTE_BROWSER_WATCHERS.get_or_init(Mutex::default);
    let mut map = active.lock().unwrap_or_else(PoisonError::into_inner);
    match map.get(id).copied() {
        Some(entry) if entry.token == token && entry.generation != seen_gen => Some(entry.generation),
        Some(entry) if entry.token == token => {
            map.remove(id);
            None
        }
        _ => None,
    }
}

/// Checks after a poll sleep whether `follow` bumped the generation.
#[cfg(test)]
fn rearmed_generation(id: &str, token: u64, seen_gen: u64) -> Option<u64> {
    let active = REMOTE_BROWSER_WATCHERS.get_or_init(Mutex::default);
    let map = active.lock().unwrap_or_else(PoisonError::into_inner);
    map.get(id)
        .copied()
        .filter(|e| e.token == token && e.generation != seen_gen)
        .map(|e| e.generation)
}

#[derive(Debug, Default)]
struct PollState {
    saw_running: bool,
    last_published: Option<RuntimeStatus>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PollAction {
    Stop { publish: bool },
    Wait { delay: Duration, publish: bool },
}

/// Pure state transition for one remote-browser poll tick.
fn step(state: &mut PollState, status: Option<&RuntimeStatus>, elapsed: Duration) -> PollAction {
    let Some(current) = status else {
        return PollAction::Wait {
            delay: REMOTE_LIVE_POLL,
            publish: false,
        };
    };
    let publish = state.last_published.as_ref() != Some(current);
    if publish {
        state.last_published = Some(current.clone());
    }
    match current {
        RuntimeStatus::Running {
            reach: MachineReach::Unreachable { .. },
            ..
        } => PollAction::Wait {
            delay: REMOTE_LIVE_POLL,
            publish,
        },
        RuntimeStatus::Stopped { .. }
        | RuntimeStatus::Running {
            browser: Some(BrowserStatus::Failed { .. }),
            ..
        } => PollAction::Stop { publish },
        RuntimeStatus::Running {
            browser: Some(BrowserStatus::Running { .. }),
            ..
        } => {
            state.saw_running = true;
            PollAction::Wait {
                delay: REMOTE_LIVE_POLL,
                publish,
            }
        }
        RuntimeStatus::Running {
            browser: None | Some(BrowserStatus::Stopped { .. } | BrowserStatus::Wanted { .. }),
            ..
        } => {
            if state.saw_running {
                PollAction::Stop { publish }
            } else {
                let delay = if elapsed >= REMOTE_START_GRACE {
                    REMOTE_LIVE_POLL
                } else {
                    REMOTE_START_POLL
                };
                PollAction::Wait { delay, publish }
            }
        }
    }
}

/// Spawns at most one poller per remote profile ID while its browser window is open.
pub(super) fn follow(app: AppHandle, id: String, pid: ProfileId) {
    let Some((token, mut seen_gen)) = register_watcher(&id) else {
        return;
    };
    // Created before `spawn` so a spawn failure drops the guard and clears `id`.
    let guard = RemoteWatcherGuard {
        id: id.clone(),
        token,
    };
    let label = browser_window::label(&id);
    let _ = std::thread::Builder::new()
        .name("remote-browser".into())
        .spawn(move || {
            let _guard = guard;
            let mut started = Instant::now();
            let mut state = PollState::default();
            while is_active_token(&id, token)
                && (app.get_webview_window(&label).is_some()
                    || app.state::<Shared>().browsers.is_embedded(&id))
            {
                let shared = app.state::<Shared>();
                let status = shared.core.machines().status(&pid).ok();
                let action = step(&mut state, status.as_ref(), started.elapsed());
                let (publish, delay) = match action {
                    PollAction::Stop { publish } => (publish, None),
                    PollAction::Wait { delay, publish } => (publish, Some(delay)),
                };
                if publish {
                    shared
                        .machines
                        .publish(&app, &shared.core, &crate::profile_rows::Scope::one(&id));
                }
                let Some(delay) = delay else {
                    if let Some(next_gen) = finish_or_rearm(&id, token, seen_gen) {
                        seen_gen = next_gen;
                        state.saw_running = false;
                        state.last_published = None;
                        started = Instant::now();
                        continue;
                    }
                    break;
                };
                match wait_or_rearm(&id, token, seen_gen, delay) {
                    WaitOutcome::Stopped => break,
                    WaitOutcome::Rearmed(next_gen) => {
                        seen_gen = next_gen;
                        state.saw_running = false;
                        state.last_published = None;
                        started = Instant::now();
                    }
                    WaitOutcome::TimedOut => {}
                }
            }
        });
}

#[cfg(test)]
#[path = "browser_remote_tests.rs"]
mod tests;
