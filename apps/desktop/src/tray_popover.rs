//! When the menu bar window shows and hides, apart from the window itself.
//!
//! The window is made on the first click and kept, hidden, between opens: its
//! page keeps its content and tells its height whenever that changes, so a
//! later click on the icon only places the window under it and shows it, at
//! its final size, in one step. The only wait is the very first open, until
//! the new page has said its height.

use std::time::{Duration, Instant};

/// A click on the icon that closed the open window (it lost focus to the
/// click) does not open it again.
pub const REOPEN_AFTER: Duration = Duration::from_millis(300);
/// A loss of focus while the window is still coming forward (a Space
/// transition) is checked again after this long instead of closing it.
pub const FOCUS_SETTLE: Duration = Duration::from_millis(200);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Phase {
    #[default]
    Hidden,
    /// Asked for before the page said its height: shows when it does.
    Waiting,
    Shown,
}

/// What a click on the icon does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Click {
    Show,
    Hide,
    /// The click is the one that just closed the window.
    Ignore,
}

/// What a loss of focus does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blur {
    Ignore,
    Hide,
    /// Too soon after showing: look again after [`FOCUS_SETTLE`].
    Recheck(u64),
}

/// What the page's height does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fit {
    /// The window takes the new height.
    pub resize: bool,
    /// The window was waiting for it: show it now (this showing's number).
    pub show: Option<u64>,
}

#[derive(Debug, Default)]
pub struct Popover {
    phase: Phase,
    /// Counts the showings, so a late callback of an earlier one does nothing.
    generation: u64,
    /// The page's last height, in points; none until it says one.
    height: Option<u32>,
    shown_at: Option<Instant>,
    recheck_scheduled: bool,
    closed: Option<Instant>,
}

impl Popover {
    pub fn is_open(&self) -> bool {
        self.phase != Phase::Hidden
    }

    pub fn click(&self, now: Instant) -> Click {
        if self.is_open() {
            Click::Hide
        } else if self
            .closed
            .is_some_and(|at| now.saturating_duration_since(at) < REOPEN_AFTER)
        {
            Click::Ignore
        } else {
            Click::Show
        }
    }

    /// The window is asked for (already placed): the showing's number if it
    /// shows now, none if it waits for the page's height.
    pub fn request(&mut self) -> Option<u64> {
        self.generation = self.generation.wrapping_add(1);
        self.shown_at = None;
        self.recheck_scheduled = false;
        if self.height.is_some() {
            self.phase = Phase::Shown;
            Some(self.generation)
        } else {
            self.phase = Phase::Waiting;
            None
        }
    }

    pub fn fit(&mut self, height: u32) -> Fit {
        let resize = self.height != Some(height);
        self.height = Some(height);
        let show = (self.phase == Phase::Waiting).then(|| {
            self.phase = Phase::Shown;
            self.generation
        });
        Fit { resize, show }
    }

    /// The window is in front: from now on a loss of focus closes it.
    pub fn shown(&mut self, generation: u64, now: Instant) {
        if self.phase == Phase::Shown && self.generation == generation {
            self.shown_at = Some(now);
        }
    }

    pub fn blur(&mut self, now: Instant) -> Blur {
        let Some(at) = self.shown_at else {
            return Blur::Ignore;
        };
        if now.saturating_duration_since(at) >= FOCUS_SETTLE {
            Blur::Hide
        } else if self.recheck_scheduled {
            Blur::Ignore
        } else {
            self.recheck_scheduled = true;
            Blur::Recheck(self.generation)
        }
    }

    /// Whether showing `generation` is still the one in front.
    pub fn still_shown(&self, generation: u64) -> bool {
        self.generation == generation && self.shown_at.is_some()
    }

    /// Hides the window; `by_person` (focus elsewhere, the icon, Esc) keeps a
    /// click on the icon right after from opening it again. Whether it was
    /// open.
    pub fn hide(&mut self, by_person: Option<Instant>) -> bool {
        let was_open = self.is_open();
        self.phase = Phase::Hidden;
        self.shown_at = None;
        self.recheck_scheduled = false;
        if was_open && by_person.is_some() {
            self.closed = by_person;
        }
        was_open
    }

    /// The window is gone: the next one starts without a height.
    pub fn forget(&mut self) {
        self.hide(None);
        self.height = None;
    }
}
