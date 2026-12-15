//! The profiles' shells as the app keeps them: one per profile, the window
//! showing it now, and its recent output (replayed when another window takes
//! over; a closing window leaves the shell running). Typed text and greetings
//! wait here until a shell starts and its remote prompt arrives.
//!
//! Output is paced by what the window has drawn: past [`AHEAD`] bytes undrawn,
//! reading pauses until it catches up within [`RESUME`], leaves, or ends.

use std::collections::{HashMap, VecDeque};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

use crate::terminal_greeting::Greetings;

/// Recent output kept for window handoff.
pub const PAST_BYTES: usize = 1024 * 1024;
/// Maximum undrawn bytes before pausing PTY reads.
pub const AHEAD: usize = 4 * 1024 * 1024;
/// Undrawn byte threshold to resume PTY reads after pausing.
const RESUME: usize = 1024 * 1024;

/// Passes output to the window that shows a shell; false once that window is gone.
pub type Sink = Box<dyn FnMut(Shown) -> bool + Send>;

/// What a window showing a shell is told, in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shown {
    Output(Vec<u8>),
    /// Another window took the shell over.
    Away,
    /// The shell ended; its exit code when it has one.
    Exit(Option<u32>),
}

/// What a window asking for a profile's shell gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Attach {
    /// It shows the shell now (its past was sent first).
    Shown(u64),
    /// The shell runs in the profile's terminal window: the main window does
    /// not take it from there.
    Away(u64),
    /// There is none: one is started.
    Missing,
}

/// Readiness of a shell's remote PTY for buffered input (`Booting` → `Flushing` → `Ready`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ReadyState {
    Booting,
    Flushing,
    Ready,
}

struct Screen {
    key: u64,
    past: VecDeque<u8>,
    window: Option<String>,
    sink: Option<Sink>,
    /// Sent to the window and not yet drawn there.
    undrawn: usize,
    /// The shell is being ended: its output is no longer held back.
    ending: bool,
    ready: ReadyState,
}

impl Screen {
    fn show(&mut self, what: Shown) {
        if let Some(sink) = self.sink.as_mut()
            && !sink(what)
        {
            self.window = None;
            self.sink = None;
        }
    }

    /// The shell's output waits for its window.
    fn held(&self, limit: usize) -> bool {
        !self.ending && self.sink.is_some() && self.undrawn > limit
    }
}

#[derive(Default)]
pub struct Screens {
    all: Mutex<HashMap<String, Screen>>,
    /// A window drew output, or a shell's window or end changed.
    drawn: Condvar,
    /// Text typed for a shell that does not run yet, by profile.
    pending: Mutex<HashMap<String, String>>,
    /// The page's greeting for a profile's next new shell.
    pub greetings: Greetings,
    /// Held while a window asks for a shell: two asking at once get one.
    opening: Mutex<()>,
}

impl std::fmt::Debug for Screens {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Screens").finish_non_exhaustive()
    }
}

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Screens {
    /// Held from asking for a profile's shell to adding the one started.
    pub fn opening(&self) -> MutexGuard<'_, ()> {
        locked(&self.opening)
    }

    /// `window` asks to show the profile's shell. `main`: whether it is the
    /// main window, which leaves a shell shown in a terminal window there.
    pub fn attach(&self, profile: &str, window: &str, main: bool, sink: Sink) -> Attach {
        let mut all = locked(&self.all);
        let Some(screen) = all.get_mut(profile) else {
            return Attach::Missing;
        };
        let elsewhere = screen.window.as_deref().is_some_and(|w| w != window);
        if elsewhere && main {
            return Attach::Away(screen.key);
        }
        if elsewhere {
            screen.show(Shown::Away);
        }
        screen.window = Some(window.to_owned());
        screen.sink = Some(sink);
        // What the window draws from now on is its past first.
        screen.undrawn = screen.past.len();
        if !screen.past.is_empty() {
            let past = screen.past.make_contiguous().to_vec();
            screen.show(Shown::Output(past));
        }
        self.drawn.notify_all();
        Attach::Shown(screen.key)
    }

    /// A shell just started, shown in `window`.
    pub fn add(&self, profile: &str, key: u64, window: &str, sink: Sink) {
        let screen = Screen {
            key,
            past: VecDeque::new(),
            window: Some(window.to_owned()),
            sink: Some(sink),
            undrawn: 0,
            ending: false,
            ready: ReadyState::Booting,
        };
        locked(&self.all).insert(profile.to_owned(), screen);
    }

    /// The shell's output: kept, and shown where it is shown.
    pub fn output(&self, profile: &str, key: u64, bytes: &[u8]) {
        let mut all = locked(&self.all);
        let Some(screen) = all.get_mut(profile).filter(|s| s.key == key) else {
            return;
        };
        screen.past.extend(bytes);
        let over = screen.past.len().saturating_sub(PAST_BYTES);
        if over > 0 {
            // From a line's start: a cut sequence would show as garbage.
            let cut = screen
                .past
                .iter()
                .skip(over)
                .position(|b| *b == b'\n')
                .map_or(over, |at| over + at + 1);
            screen.past.drain(..cut.min(screen.past.len()));
        }
        if screen.sink.is_some() {
            screen.undrawn += bytes.len();
        }
        screen.show(Shown::Output(bytes.to_vec()));
    }

    /// Returns once the shell's window has drawn enough of its output for more
    /// to be read: at once unless it is [`AHEAD`] behind, then when it is
    /// within [`RESUME`], goes away, or the shell is ended.
    pub fn wait_drawn(&self, profile: &str, key: u64) {
        let mut all = locked(&self.all);
        let behind = |all: &HashMap<String, Screen>, limit| {
            all.get(profile).is_some_and(|s| s.key == key && s.held(limit))
        };
        if !behind(&all, AHEAD) {
            return;
        }
        while behind(&all, RESUME) {
            all = self.drawn.wait(all).unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// `window` drew `bytes` of the shell `key`'s output. Another window's word
    /// (one the shell left) changes nothing.
    pub fn drawn(&self, window: &str, key: u64, bytes: usize) {
        let mut all = locked(&self.all);
        if let Some(screen) = all
            .values_mut()
            .find(|s| s.key == key && s.window.as_deref() == Some(window))
        {
            screen.undrawn = screen.undrawn.saturating_sub(bytes);
            self.drawn.notify_all();
        }
    }

    /// The shell is being ended: its output is read to the end, drawn or not.
    pub fn ending(&self, key: u64) {
        let mut all = locked(&self.all);
        if let Some(screen) = all.values_mut().find(|s| s.key == key) {
            screen.ending = true;
        }
        self.drawn.notify_all();
    }

    /// The shell ended: its window hears it, and it is forgotten.
    pub fn ended(&self, profile: &str, key: u64, code: Option<u32>) {
        let mut all = locked(&self.all);
        if all.get(profile).is_some_and(|s| s.key == key)
            && let Some(mut screen) = all.remove(profile)
        {
            screen.show(Shown::Exit(code));
        }
        self.drawn.notify_all();
    }

    /// `window` went away: the shells it showed run on, shown nowhere.
    pub fn leave(&self, window: &str) {
        for screen in locked(&self.all).values_mut() {
            if screen.window.as_deref() == Some(window) {
                screen.window = None;
                screen.sink = None;
            }
        }
        self.drawn.notify_all();
    }

    /// The keys of the shells `window` shows, and of those shown nowhere.
    pub fn unseen_or_shown_in(&self, window: &str) -> Vec<u64> {
        locked(&self.all)
            .values()
            .filter(|s| s.window.as_deref().is_none_or(|w| w == window))
            .map(|s| s.key)
            .collect()
    }

    /// Transitions `Booting` → `Flushing` (with buffered text) or `Ready` under `all` → `pending`.
    pub fn begin_ready(&self, profile: &str, key: u64) -> Option<String> {
        self.advance_ready(profile, key, ReadyState::Booting)
    }

    /// Drains newly buffered text while `Flushing`, or transitions to `Ready`.
    pub fn finish_flush(&self, profile: &str, key: u64) -> Option<String> {
        self.advance_ready(profile, key, ReadyState::Flushing)
    }

    fn advance_ready(&self, profile: &str, key: u64, from: ReadyState) -> Option<String> {
        let mut all = locked(&self.all);
        let screen = all.get_mut(profile).filter(|s| s.key == key && s.ready == from)?;
        let next = locked(&self.pending).remove(profile).filter(|s| !s.is_empty());
        screen.ready = next.as_ref().map_or(ReadyState::Ready, |_| ReadyState::Flushing);
        next
    }

    /// Returns the shell's key when `Ready`; else buffers `text` under `all` → `pending`.
    pub fn keep_or_ready_key(&self, profile: &str, text: &str) -> Option<u64> {
        let all = locked(&self.all);
        if let Some(screen) = all.get(profile).filter(|s| s.ready == ReadyState::Ready) {
            return Some(screen.key);
        }
        self.keep_typed(profile, text);
        None
    }

    /// Keeps `text` for the profile's next shell.
    pub fn keep_typed(&self, profile: &str, text: &str) {
        locked(&self.pending)
            .entry(profile.to_owned())
            .or_default()
            .push_str(text);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    fn sink() -> (Sink, Arc<Mutex<Vec<Shown>>>) {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let into = Arc::clone(&seen);
        (
            Box::new(move |s| {
                into.lock().unwrap().push(s);
                true
            }),
            seen,
        )
    }

    #[test]
    fn a_window_that_takes_a_shell_over_sees_its_past_and_the_other_is_told() {
        let screens = Screens::default();
        let (main, _) = sink();
        assert_eq!(screens.attach("p", "main", true, main), Attach::Missing);
        let (main, main_seen2) = sink();
        screens.add("p", 7, "main", main);
        screens.output("p", 7, b"hello\n");
        let (window, window_seen) = sink();
        assert_eq!(screens.attach("p", "terminal-p", false, window), Attach::Shown(7));
        assert_eq!(
            *main_seen2.lock().unwrap(),
            [Shown::Output(b"hello\n".to_vec()), Shown::Away]
        );
        assert_eq!(*window_seen.lock().unwrap(), [Shown::Output(b"hello\n".to_vec())]);
        let (again, _) = sink();
        assert_eq!(screens.attach("p", "main", true, again), Attach::Away(7));
        screens.leave("terminal-p");
        let (back, back_seen) = sink();
        assert_eq!(screens.attach("p", "main", true, back), Attach::Shown(7));
        assert_eq!(*back_seen.lock().unwrap(), [Shown::Output(b"hello\n".to_vec())]);
    }

    #[test]
    fn the_past_is_kept_from_a_lines_start_and_bounded() {
        let screens = Screens::default();
        let (s, _) = sink();
        screens.add("p", 1, "main", s);
        let line = [b'x'; 1023].iter().copied().chain([b'\n']).collect::<Vec<u8>>();
        for _ in 0..(PAST_BYTES / line.len() + 3) {
            screens.output("p", 1, &line);
        }
        let all = locked(&screens.all);
        let past = &all["p"].past;
        assert!(past.len() <= PAST_BYTES);
        assert_eq!(past.front(), Some(&b'x'));
    }

    /// Whether `wait_drawn` returns within a moment, run on its own thread.
    fn reads_on(screens: &Arc<Screens>) -> std::sync::mpsc::Receiver<()> {
        let (done, rx) = std::sync::mpsc::channel();
        let screens = Arc::clone(screens);
        std::thread::spawn(move || {
            screens.wait_drawn("p", 1);
            let _ = done.send(());
        });
        rx
    }

    #[test]
    fn output_waits_for_its_window_to_draw_it() {
        let moment = std::time::Duration::from_millis(200);
        let screens = Arc::new(Screens::default());
        let (s, _) = sink();
        screens.add("p", 1, "main", s);
        screens.output("p", 1, &vec![b'y'; AHEAD]);
        reads_on(&screens).recv_timeout(moment).expect("not ahead yet");
        screens.output("p", 1, b"y");
        let held = reads_on(&screens);
        assert!(held.recv_timeout(moment).is_err(), "held back");
        screens.drawn("terminal-p", 1, AHEAD);
        assert!(
            held.recv_timeout(moment).is_err(),
            "another window's word changes nothing"
        );
        screens.drawn("main", 1, AHEAD - RESUME);
        assert!(held.recv_timeout(moment).is_err(), "not yet close enough");
        screens.drawn("main", 1, 2);
        held.recv_timeout(moment).expect("caught up");

        // A window that goes away, or an ending shell, holds nothing back.
        screens.output("p", 1, &vec![b'y'; AHEAD + 1]);
        let held = reads_on(&screens);
        screens.leave("main");
        held.recv_timeout(moment).expect("shown nowhere");
        let (s, _) = sink();
        assert_eq!(screens.attach("p", "main", true, s), Attach::Shown(1));
        // Its past is drawn first: counted, within the bound.
        screens.output("p", 1, &vec![b'y'; AHEAD - PAST_BYTES + 1]);
        let held = reads_on(&screens);
        assert!(held.recv_timeout(moment).is_err(), "the past and what follows");
        screens.ending(1);
        held.recv_timeout(moment).expect("ending");
    }

    #[test]
    fn an_ended_shell_is_forgotten_and_a_gone_window_is_dropped() {
        let screens = Screens::default();
        screens.add("p", 1, "main", Box::new(|_| false));
        screens.output("p", 1, b"x");
        assert_eq!(screens.unseen_or_shown_in("main"), [1], "shown nowhere now");
        assert!(screens.unseen_or_shown_in("terminal-q").contains(&1));
        screens.ended("p", 2, None);
        assert_eq!(locked(&screens.all).get("p").map(|s| s.key), Some(1));
        screens.ended("p", 1, Some(0));
        assert!(locked(&screens.all).get("p").is_none());
    }
}
