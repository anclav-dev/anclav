//! Refcounted, generation-guarded `BrowserViewer` lease tracker (ADR 0033, Stage 2).
//!
//! Shared across both the loopback `WebSocket` bridge (`browser_ws.rs`) and the
//! fallback Tauri channel bridge (`browser.rs::view_open`). Overlapping viewers
//! (e.g. dock / pop-out) share a per-profile refcount and strictly monotonic
//! generation counter so closing an older viewer never emits `active: false`
//! while a newer viewer is active.

use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use anclav_domain::ProfileId;
use tauri::Manager;
use crate::AppHandle;

use crate::Shared;

/// Refreshes the active browser viewer lease well inside the 75s VMM/`DirectHost` TTL.
const VIEWER_LEASE_INTERVAL: Duration = Duration::from_secs(30);

#[derive(Debug, Default)]
struct LeaseEntry {
    count: usize,
    generation: u64,
}

#[derive(Debug, Default)]
struct LeaseTable {
    next_gen: u64,
    entries: HashMap<ProfileId, LeaseEntry>,
}

#[derive(Debug, Clone, Copy)]
enum StopSignal {
    Running,
    Dropped { released_gen: Option<u64> },
}

/// Process-wide refcounted browser viewer leases keyed by [`ProfileId`].
#[derive(Debug, Default)]
pub struct ViewerLeases {
    table: Arc<Mutex<LeaseTable>>,
}

/// Active lease guard held for the lifetime of one browser viewer stream.
#[derive(Debug)]
pub struct ViewerLeaseGuard {
    table: Arc<Mutex<LeaseTable>>,
    id: ProfileId,
    stop: Arc<(Mutex<StopSignal>, Condvar)>,
}

impl ViewerLeases {
    /// Acquires a viewer lease for `id` wired to `core.machines().browser_viewer`.
    pub(crate) fn acquire_app(&self, app: &AppHandle, id: ProfileId) -> ViewerLeaseGuard {
        let app = app.clone();
        let pid = id.clone();
        self.acquire(id, VIEWER_LEASE_INTERVAL, move |active| {
            let _ = Manager::state::<Shared>(&app)
                .core
                .machines()
                .browser_viewer(&pid, active);
        })
    }

    pub(crate) fn acquire(
        &self,
        id: ProfileId,
        interval: Duration,
        notify: impl Fn(bool) + Send + 'static,
    ) -> ViewerLeaseGuard {
        {
            let mut table = self.table.lock().unwrap_or_else(PoisonError::into_inner);
            table.next_gen = table.next_gen.wrapping_add(1);
            let generation = table.next_gen;
            let entry = table.entries.entry(id.clone()).or_default();
            entry.count += 1;
            entry.generation = generation;
        }
        let stop = Arc::new((Mutex::new(StopSignal::Running), Condvar::new()));
        let stop_bg = Arc::clone(&stop);
        let table_bg = Arc::clone(&self.table);
        let id_bg = id.clone();
        let _ = thread::Builder::new()
            .name("browser-viewer-lease".into())
            .spawn(move || run_lease(&table_bg, &id_bg, &stop_bg, interval, notify));
        ViewerLeaseGuard {
            table: Arc::clone(&self.table),
            id,
            stop,
        }
    }
}

impl Drop for ViewerLeaseGuard {
    fn drop(&mut self) {
        let released_gen = {
            let mut table = self.table.lock().unwrap_or_else(PoisonError::into_inner);
            table.entries.get_mut(&self.id).and_then(|entry| {
                entry.count = entry.count.saturating_sub(1);
                (entry.count == 0).then_some(entry.generation)
            })
        };
        let (lock, cv) = &*self.stop;
        *lock.lock().unwrap_or_else(PoisonError::into_inner) = StopSignal::Dropped { released_gen };
        cv.notify_all();
    }
}

fn run_lease(
    table: &Mutex<LeaseTable>,
    id: &ProfileId,
    stop: &(Mutex<StopSignal>, Condvar),
    interval: Duration,
    notify: impl Fn(bool),
) {
    notify(true);
    let (lock, cv) = stop;
    let released_gen = loop {
        let guard = lock.lock().unwrap_or_else(PoisonError::into_inner);
        let (guard, _) = cv
            .wait_timeout_while(guard, interval, |s| matches!(s, StopSignal::Running))
            .unwrap_or_else(PoisonError::into_inner);
        if let StopSignal::Dropped { released_gen } = *guard {
            break released_gen;
        }
        drop(guard);
        notify(true);
    };
    if let Some(expected_gen) = released_gen {
        let still_empty = {
            let mut guard = table.lock().unwrap_or_else(PoisonError::into_inner);
            let ok = guard
                .entries
                .get(id)
                .is_some_and(|e| e.count == 0 && e.generation == expected_gen);
            if ok {
                guard.entries.remove(id);
            }
            ok
        };
        if still_empty {
            notify(false);
        }
    }
}

#[cfg(test)]
#[path = "browser_lease_tests.rs"]
mod tests;
