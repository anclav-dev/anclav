//! The browser in the status (ADR 0009): its state as the guest says it, its
//! open tabs (the list in memory only; the status carries how many times it
//! changed, so the status file never holds a title or an address) and whether
//! the idle policy closed it, after how long unused (ADR 0033).

use std::sync::{Arc, PoisonError};
use std::time::{Duration, Instant};

use anclav_domain::BrowserTabs;
use anclav_guest_protocol::BrowserState;
use anclav_vmm_protocol::VmStatus;

use super::{StatusBoard, guest_text};

impl StatusBoard {
    /// The browser's state, without changing the phase; the status file only
    /// when it changed. A browser that runs is awake; one that does not holds
    /// no tabs.
    pub fn set_browser(&self, state: BrowserState) {
        let state = match state {
            BrowserState::Failed { error, why } => BrowserState::Failed {
                error: guest_text(&error),
                why,
            },
            other => other,
        };
        let mut s = self.lock();
        if s.browser.as_ref() == Some(&state) {
            return;
        }
        if matches!(state, BrowserState::Running { .. } | BrowserState::Failed { .. }) {
            s.browser_unused_ms = None;
        }
        if !matches!(state, BrowserState::Running { .. }) {
            self.forget_tabs(&mut s);
        }
        s.browser = Some(state);
        self.mirror(&s);
    }

    /// A failure the browser reported before is not this ask's: until the agent
    /// says how it stands now, nothing is known.
    pub fn forget_browser_failure(&self) {
        let mut s = self.lock();
        if matches!(s.browser, Some(BrowserState::Failed { .. })) {
            s.browser = None;
            self.mirror(&s);
        }
    }

    /// The person opened or closed the browser: no longer closed for going
    /// unused.
    pub fn wake_browser(&self) {
        let mut s = self.lock();
        if s.browser_unused_ms.is_some() {
            s.browser_unused_ms = None;
            self.mirror(&s);
        }
    }

    /// The browser's open tabs as the guest last told them. The list is kept
    /// at once; the status says it changed at most every [`TABS_EVERY`] (the
    /// last change always), so a page that blinks its title rewrites nothing
    /// more often than that. Ignored while the browser is not running.
    pub fn set_tabs(self: &Arc<Self>, tabs: BrowserTabs) {
        let mut s = self.lock();
        if !matches!(s.browser, Some(BrowserState::Running { .. })) {
            return;
        }
        let mut kept = self.tabs.lock().unwrap_or_else(PoisonError::into_inner);
        if kept.list == tabs {
            return;
        }
        kept.list = tabs;
        let wait = kept
            .told_at
            .map_or(Duration::ZERO, |at| TABS_EVERY.saturating_sub(at.elapsed()));
        if wait.is_zero() && !kept.waiting {
            kept.due = false;
            kept.told_at = Some(Instant::now());
            drop(kept);
            s.browser_tabs = next_revision(s.browser_tabs);
            self.mirror(&s);
            return;
        }
        kept.due = true;
        if kept.waiting {
            return;
        }
        kept.waiting = true;
        #[cfg(test)]
        {
            kept.spawns += 1;
        }
        drop((kept, s));
        let me = Arc::clone(self);
        let spawned = std::thread::Builder::new()
            .name("tabs-told".into())
            .spawn(move || me.tell_tabs_loop(wait));
        if spawned.is_err() {
            let mut s = self.lock();
            let mut kept = self.tabs.lock().unwrap_or_else(PoisonError::into_inner);
            kept.waiting = false;
            if kept.due {
                kept.due = false;
                kept.told_at = Some(Instant::now());
                drop(kept);
                s.browser_tabs = next_revision(s.browser_tabs);
                self.mirror(&s);
            }
        }
    }

    /// Waits out [`TABS_EVERY`] and tells the change once its turn comes; if a
    /// stop/start moved `told_at` forward while sleeping, sleeps the rest
    /// instead of letting callers spawn another thread.
    fn tell_tabs_loop(&self, mut wait: Duration) {
        loop {
            if !wait.is_zero() {
                std::thread::sleep(wait);
            }
            let mut s = self.lock();
            let mut kept = self.tabs.lock().unwrap_or_else(PoisonError::into_inner);
            if !kept.due {
                kept.waiting = false;
                return;
            }
            let rem = kept
                .told_at
                .map_or(Duration::ZERO, |at| TABS_EVERY.saturating_sub(at.elapsed()));
            if !rem.is_zero() {
                wait = rem;
                drop((kept, s));
                continue;
            }
            kept.due = false;
            kept.waiting = false;
            kept.told_at = Some(Instant::now());
            drop(kept);
            s.browser_tabs = next_revision(s.browser_tabs);
            self.mirror(&s);
            return;
        }
    }

    /// The browser's open tabs; none while it is closed.
    pub fn tabs(&self) -> BrowserTabs {
        self.tabs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .list
            .clone()
    }

    /// The idle policy closes the browser now, after nothing used it for
    /// `unused`: the status says so until it runs again.
    pub fn set_browser_asleep(&self, unused: Duration) {
        let mut s = self.lock();
        let ms = Some(u64::try_from(unused.as_millis()).unwrap_or(u64::MAX));
        if s.browser_unused_ms != ms {
            s.browser_unused_ms = ms;
            self.mirror(&s);
        }
    }

    /// Empties the list (the browser closed), told at once; the revision
    /// moves only when it held something. Leaves `waiting` alone so an alive
    /// timer thread is reused rather than doubled.
    fn forget_tabs(&self, s: &mut VmStatus) {
        let mut kept = self.tabs.lock().unwrap_or_else(PoisonError::into_inner);
        if kept.list != BrowserTabs::default() || kept.due {
            kept.list = BrowserTabs::default();
            kept.due = false;
            kept.told_at = Some(Instant::now());
            s.browser_tabs = next_revision(s.browser_tabs);
        }
    }
}

/// How often the status may say the tabs changed.
const TABS_EVERY: Duration = Duration::from_secs(1);

/// The tabs as the board keeps them, and when their change was last told.
#[derive(Debug, Default)]
pub(super) struct TabsKept {
    list: BrowserTabs,
    told_at: Option<Instant>,
    /// A change waits for its turn ([`TABS_EVERY`]).
    due: bool,
    /// A `"tabs-told"` timer thread is currently alive.
    waiting: bool,
    #[cfg(test)]
    pub(super) spawns: usize,
}

/// The revision after `n`: it only moves on, and never back to 0, which
/// means «never told».
const fn next_revision(n: u32) -> u32 {
    match n.checked_add(1) {
        Some(next) => next,
        None => 1,
    }
}

#[cfg(test)]
#[path = "status_browser_tests.rs"]
mod tests;
