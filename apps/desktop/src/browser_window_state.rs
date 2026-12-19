//! Shared state for standalone and embedded profile browsers (`browser_window.rs`).

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use anclav_domain::BrowserPage;
use anclav_store_fs::WindowSize;

use crate::browser_attention::{Attention, PagesSeen};

/// Upper bound for waiting on closing guest browsers during app exit/update.
pub const EXIT_CLOSE_TIMEOUT: Duration = Duration::from_secs(8);

#[derive(Debug, Default)]
struct ClosingTracker {
    /// Profiles whose window closed and whose browser is being closed (refcounted).
    closing: Mutex<HashMap<String, usize>>,
    /// Told when one of them is closed.
    closed: Condvar,
}

impl ClosingTracker {
    fn closing(&self, id: &str) {
        *locked(&self.closing).entry(id.to_owned()).or_insert(0) += 1;
    }

    fn closed(&self, id: &str) {
        let mut closing = locked(&self.closing);
        if let Some(count) = closing.get_mut(id) {
            *count = count.saturating_sub(1);
            if *count == 0 {
                closing.remove(id);
            }
        }
        self.closed.notify_all();
    }
}

/// RAII guard guaranteeing `closed(id)` always runs even on panic or early return.
#[derive(Debug)]
#[must_use = "the closing count is released only when this guard drops"]
pub struct ClosingGuard {
    tracker: Arc<ClosingTracker>,
    id: String,
}

impl Drop for ClosingGuard {
    fn drop(&mut self) {
        self.tracker.closed(&self.id);
    }
}

/// What the browser windows and embedded browser panes share.
#[derive(Debug, Default)]
pub struct BrowserWindows {
    /// Pages the person asked for, until the window's browser takes them.
    pages: Mutex<HashMap<String, BrowserPage>>,
    /// The size the person last gave a browser window, kept when it closes.
    size: Mutex<Option<WindowSize>>,
    attention: Mutex<Attention>,
    seen: Mutex<PagesSeen>,
    closing: Arc<ClosingTracker>,
    /// Profiles whose browser is currently shown embedded in the `main` window.
    embedded: Mutex<HashSet<String>>,
    /// Standalone browser windows closing to hand off to `main` (skip closing in machine).
    docking: Mutex<HashSet<String>>,
    /// Standalone browser windows hiding while leaving the guest browser running (refcounted).
    hiding: Mutex<HashMap<String, usize>>,
    /// Monotonic generation ID per standalone browser window instance.
    next_window_gen: AtomicU64,
    window_gen: Mutex<HashMap<String, u64>>,
}

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl BrowserWindows {
    /// Whether a page a program in the machine opened (`opened` of them since
    /// it booted) waits unseen: it came while the profile's window was closed.
    pub fn page_unseen(&self, id: &str, opened: u32, window_open: bool) -> bool {
        locked(&self.seen).unseen(id, opened, window_open)
    }

    pub fn put_page(&self, id: String, url: BrowserPage) {
        locked(&self.pages).insert(id, url);
    }

    pub fn take_page(&self, id: &str) -> Option<BrowserPage> {
        locked(&self.pages).remove(id)
    }

    pub fn clear_page(&self, id: &str) {
        locked(&self.pages).remove(id);
    }

    pub fn last_size(&self) -> Option<WindowSize> {
        *locked(&self.size)
    }

    pub fn set_last_size(&self, size: WindowSize) {
        *locked(&self.size) = Some(size);
    }

    pub fn note_attention<'a>(&self, counts: impl Iterator<Item = (&'a str, u32)>, now: Instant) -> bool {
        locked(&self.attention).note(counts, now)
    }

    /// Registers an in-flight browser close and returns an RAII guard that
    /// decrements the counter on drop.
    pub fn begin_closing(&self, id: &str) -> ClosingGuard {
        self.closing.closing(id);
        ClosingGuard {
            tracker: Arc::clone(&self.closing),
            id: id.to_owned(),
        }
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn closing(&self, id: &str) {
        self.closing.closing(id);
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn closed(&self, id: &str) {
        self.closing.closed(id);
    }

    pub fn has_closing(&self) -> bool {
        !locked(&self.closing.closing).is_empty()
    }

    /// Waits until every browser being closed is closed.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn wait_all_closed(&self) {
        let mut closing = locked(&self.closing.closing);
        while !closing.is_empty() {
            closing = self
                .closing
                .closed
                .wait(closing)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// Waits up to `timeout` until every browser being closed finishes closing.
    /// Returns `true` if all closed before the deadline, `false` on timeout.
    pub fn wait_all_closed_timeout(&self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        let mut closing = locked(&self.closing.closing);
        while !closing.is_empty() {
            let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
                return false;
            };
            if remaining.is_zero() {
                return false;
            }
            let (guard, result) = self
                .closing
                .closed
                .wait_timeout(closing, remaining)
                .unwrap_or_else(PoisonError::into_inner);
            closing = guard;
            if result.timed_out() && !closing.is_empty() {
                return false;
            }
        }
        true
    }

    /// Waits until the browser of a window that closed is closed in the machine:
    /// requests to the machine keep the order the person made them in.
    pub fn wait_closed(&self, id: &str) {
        let mut closing = locked(&self.closing.closing);
        while closing.contains_key(id) {
            closing = self
                .closing
                .closed
                .wait(closing)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    pub fn set_embedded(&self, id: &str, on: bool) {
        let mut embedded = locked(&self.embedded);
        if on {
            embedded.insert(id.to_owned());
        } else {
            embedded.remove(id);
        }
    }

    pub fn is_embedded(&self, id: &str) -> bool {
        locked(&self.embedded).contains(id)
    }

    pub fn embedded_ids(&self) -> Vec<String> {
        locked(&self.embedded).iter().cloned().collect()
    }

    pub fn take_all_embedded(&self) -> Vec<String> {
        locked(&self.embedded).drain().collect()
    }

    pub fn mark_docking(&self, id: &str) {
        locked(&self.docking).insert(id.to_owned());
    }

    pub fn take_docking(&self, id: &str) -> bool {
        locked(&self.docking).remove(id)
    }

    pub fn mark_hiding(&self, id: &str) {
        *locked(&self.hiding).entry(id.to_owned()).or_insert(0) += 1;
    }

    pub fn is_hiding(&self, id: &str) -> bool {
        locked(&self.hiding).contains_key(id)
    }

    pub fn clear_hiding(&self, id: &str) {
        locked(&self.hiding).remove(id);
    }

    pub fn take_hiding(&self, id: &str) -> bool {
        let mut hiding = locked(&self.hiding);
        let Some(count) = hiding.get_mut(id) else {
            return false;
        };
        *count -= 1;
        if *count == 0 {
            hiding.remove(id);
        }
        true
    }

    /// Allocates and records a new monotonic generation ID for `id`'s standalone window.
    pub fn next_window_generation(&self, id: &str) -> u64 {
        let generation = self.next_window_gen.fetch_add(1, Ordering::Relaxed) + 1;
        locked(&self.window_gen).insert(id.to_owned(), generation);
        generation
    }

    /// Returns `true` when `generation` is still the active window generation for `id`.
    pub fn is_current_window_generation(&self, id: &str, generation: u64) -> bool {
        locked(&self.window_gen).get(id) == Some(&generation)
    }

    /// Clears `id`'s recorded generation and returns `true` only if `generation` is still current.
    /// Stale `Destroyed` events from an older closing window get `false`.
    pub fn clear_window_generation_if_current(&self, id: &str, generation: u64) -> bool {
        let mut gens = locked(&self.window_gen);
        if gens.get(id) == Some(&generation) {
            gens.remove(id);
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod state_guard_tests {
    use super::*;

    #[test]
    #[allow(clippy::panic)]
    fn closing_guard_releases_on_panic_and_wait_timeout_is_bounded() {
        let windows = Arc::new(BrowserWindows::default());
        let g = windows.begin_closing("work");
        assert!(windows.has_closing());
        let w = Arc::clone(&windows);
        let panicked = std::thread::spawn(move || {
            let _g = g;
            panic!("boom");
        });
        assert!(panicked.join().is_err());
        assert!(!windows.has_closing());
        assert!(w.wait_all_closed_timeout(Duration::from_millis(50)));

        let _stuck = windows.begin_closing("hung");
        let start = Instant::now();
        assert!(!windows.wait_all_closed_timeout(Duration::from_millis(40)));
        assert!(start.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn stale_window_generation_does_not_clear_newer_window() {
        let windows = BrowserWindows::default();
        let g1 = windows.next_window_generation("work");
        let g2 = windows.next_window_generation("work");
        assert!(g2 > g1);
        assert!(!windows.is_current_window_generation("work", g1));
        assert!(windows.is_current_window_generation("work", g2));
        assert!(!windows.clear_window_generation_if_current("work", g1));
        assert!(windows.is_current_window_generation("work", g2));
        assert!(windows.clear_window_generation_if_current("work", g2));
        assert!(!windows.is_current_window_generation("work", g2));
    }
}
