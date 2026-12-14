//! Shared state for standalone and embedded profile browsers (`browser_window.rs`).

use std::collections::{HashMap, HashSet};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use anclav_domain::BrowserPage;
use anclav_store_fs::WindowSize;

use crate::browser_attention::{Attention, PagesSeen};

/// What the browser windows and embedded browser panes share.
#[derive(Debug, Default)]
pub struct BrowserWindows {
    /// Pages the person asked for, until the window's browser takes them.
    pages: Mutex<HashMap<String, BrowserPage>>,
    /// The size the person last gave a browser window, kept when it closes.
    size: Mutex<Option<WindowSize>>,
    attention: Mutex<Attention>,
    seen: Mutex<PagesSeen>,
    /// Profiles whose window closed and whose browser is being closed.
    closing: Mutex<HashSet<String>>,
    /// Told when one of them is closed.
    closed: Condvar,
    /// Profiles whose browser is currently shown embedded in the `main` window.
    embedded: Mutex<HashSet<String>>,
    /// Standalone browser windows closing to hand off to `main` (skip closing in machine).
    docking: Mutex<HashSet<String>>,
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

    pub fn closing(&self, id: &str) {
        locked(&self.closing).insert(id.to_owned());
    }

    pub fn closed(&self, id: &str) {
        locked(&self.closing).remove(id);
        self.closed.notify_all();
    }

    pub fn has_closing(&self) -> bool {
        !locked(&self.closing).is_empty()
    }

    /// Waits until every browser being closed is closed.
    pub fn wait_all_closed(&self) {
        let mut closing = locked(&self.closing);
        while !closing.is_empty() {
            closing = self.closed.wait(closing).unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// Waits until the browser of a window that closed is closed in the machine:
    /// requests to the machine keep the order the person made them in.
    pub fn wait_closed(&self, id: &str) {
        let mut closing = locked(&self.closing);
        while closing.contains(id) {
            closing = self.closed.wait(closing).unwrap_or_else(PoisonError::into_inner);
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

    pub fn take_all_embedded(&self) -> Vec<String> {
        locked(&self.embedded).drain().collect()
    }

    pub fn mark_docking(&self, id: &str) {
        locked(&self.docking).insert(id.to_owned());
    }

    pub fn take_docking(&self, id: &str) -> bool {
        locked(&self.docking).remove(id)
    }
}
