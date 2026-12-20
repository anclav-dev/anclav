//! How a profile's standalone browser window ends, and what becomes of its
//! browser: the person closing the window docks a running browser back into
//! the app (a browser that no longer runs just goes, nothing comes forward);
//! the `main` window reloaded or gone, the person quitting and every machine
//! locked close the browsers in their machines and never dock them. The
//! decisions run through [`BrowserHost`], so tests drive the same paths
//! without windows (`browser_window_close_tests.rs`).

use std::collections::HashSet;

use tauri::Manager;
use crate::AppHandle;

use super::{BrowserWindows, keep_size, label, profile_of, show_docked};
use crate::Shared;
use crate::browser;

/// What the close paths need of the app.
pub(crate) trait BrowserHost {
    /// The profile's standalone browser window is open.
    fn window_open(&self, id: &str) -> bool;
    /// Asks the window to close (its `Destroyed` follows); false when it could not.
    fn close_window(&self, id: &str) -> bool;
    /// The `main` window is there to take a browser.
    fn main_open(&self) -> bool;
    /// The profile's browser runs (its row as the page was last told).
    fn browser_runs(&self, id: &str) -> bool;
    fn close_in_machine(&self, id: &str);
    /// `main` comes forward and shows the browser in the profile's work area.
    fn show_docked(&self, id: &str);
}

/// [`BrowserHost`] over the app's windows.
pub(crate) struct AppHost<'a>(pub &'a AppHandle);

impl BrowserHost for AppHost<'_> {
    fn window_open(&self, id: &str) -> bool {
        self.0.get_webview_window(&label(id)).is_some()
    }
    fn close_window(&self, id: &str) -> bool {
        let Some(window) = self.0.get_webview_window(&label(id)) else {
            return false;
        };
        self.0
            .state::<Shared>()
            .views
            .close_owned(&browser::view_owner(window.label(), id));
        window.close().is_ok()
    }
    fn main_open(&self) -> bool {
        self.0.get_webview_window(crate::window::MAIN).is_some()
    }
    fn browser_runs(&self, id: &str) -> bool {
        self.0.state::<Shared>().machines.browser_runs(id)
    }
    fn close_in_machine(&self, id: &str) {
        browser::close_in_machine(self.0, id.to_owned());
    }
    fn show_docked(&self, id: &str) {
        show_docked(self.0, id);
    }
}

/// What follows a standalone browser window's end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AfterClose {
    /// Hidden, docked or ended on purpose: where the browser goes is decided.
    Keep,
    /// The person closed it: the running browser goes back into the app.
    Redock,
    /// Not running, or no `main` window to take it: it closes in its machine
    /// (nothing of a browser runs unseen), and nothing comes forward.
    End,
}

/// `decided`: put away with «–», docked into the work area, or ended on
/// purpose (quit, lock, main window gone) — where it goes is settled already.
pub(crate) fn after_close(decided: bool, main_open: bool, running: bool) -> AfterClose {
    if decided {
        AfterClose::Keep
    } else if main_open && running {
        AfterClose::Redock
    } else {
        AfterClose::End
    }
}

/// The window of profile `id` is gone (its `Destroyed`).
pub(crate) fn window_gone(host: &impl BrowserHost, state: &BrowserWindows, id: &str) -> AfterClose {
    let hiding = state.take_hiding(id);
    let docked = state.take_docking(id) && state.is_embedded(id);
    let then = after_close(hiding || docked, host.main_open(), host.browser_runs(id));
    match then {
        AfterClose::Keep => {}
        AfterClose::Redock => {
            state.set_embedded(id, true);
            host.show_docked(id);
        }
        AfterClose::End => host.close_in_machine(id),
    }
    then
}

/// Ends the profile's standalone browser for good: its window closes and the
/// browser in its machine with it, without docking back into the app. The
/// window is marked first, so a close of the person's racing this one finds
/// the mark and never docks; a mark nothing will take is taken back.
pub(crate) fn end_standalone_with(host: &impl BrowserHost, state: &BrowserWindows, id: &str) {
    state.mark_hiding(id);
    if !host.window_open(id) {
        state.take_hiding(id);
        return;
    }
    host.close_in_machine(id);
    if !host.close_window(id) {
        state.take_hiding(id);
    }
}

/// Closes every embedded browser view owned by `main` (reloaded or destroyed)
/// and closes their browsers in the machine unless a standalone window owns one.
pub fn close_embedded(app: &AppHandle) {
    let shared = app.state::<Shared>();
    shared
        .views
        .close_owned_prefix(&format!("{}:", crate::window::MAIN));
    for id in shared.browsers.take_all_embedded() {
        if app.get_webview_window(&label(&id)).is_none() {
            browser::close_in_machine(app, id);
        }
    }
}

/// [`end_standalone_with`] over the app's windows (every machine locked).
pub fn end_standalone(app: &AppHandle, id: &str) {
    end_standalone_with(&AppHost(app), &app.state::<Shared>().browsers, id);
}

/// Ends every standalone browser (the main window closed).
pub fn end_all(app: &AppHandle) {
    let ids: Vec<String> = app
        .webview_windows()
        .keys()
        .filter_map(|name| profile_of(name).map(str::to_owned))
        .collect();
    for id in ids {
        end_standalone(app, &id);
    }
}

/// Closes every standalone browser window, their browsers already closing.
fn close_windows(app: &AppHandle) {
    for (name, window) in app.webview_windows() {
        if profile_of(&name).is_some() {
            let _ = window.close();
        }
    }
}

/// Synchronously registers every open standalone and embedded browser as closing
/// in its machine, detaches embedded view streams, saves window size, and closes
/// standalone browser windows. Returns `true` when any browser is closing and
/// callers should wait on `shared.browsers.wait_all_closed()`.
pub fn begin_close_all(app: &AppHandle) -> bool {
    let shared = app.state::<Shared>();
    let standalone: Vec<String> = app
        .webview_windows()
        .keys()
        .filter_map(|name| profile_of(name).map(str::to_owned))
        .collect();
    let mut open: HashSet<String> = standalone.iter().cloned().collect();
    open.extend(shared.browsers.take_all_embedded());
    shared.views.close_all();
    if open.is_empty() && !shared.browsers.has_closing() {
        return false;
    }
    for id in &standalone {
        shared.browsers.mark_hiding(id);
    }
    for id in open {
        browser::close_in_machine(app, id);
    }
    keep_size(app);
    close_windows(app);
    true
}

/// The person quits: the browsers still open, or closing, are closed in their
/// machines first, on a thread (each machine may take its control socket's
/// timeout to answer), and then the app exits. True when the exit waits for
/// that; nothing waits on the window's thread.
pub fn hold_exit(app: &AppHandle) -> bool {
    if !begin_close_all(app) {
        return false;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let _ = app
            .state::<Shared>()
            .browsers
            .wait_all_closed_timeout(super::EXIT_CLOSE_TIMEOUT);
        app.exit(0);
    });
    true
}

#[cfg(test)]
#[path = "browser_window_close_tests.rs"]
mod tests;
