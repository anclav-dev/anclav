//! The close paths of a standalone browser window, driven through a fake host:
//! the person's close of a running and of a dead browser, «lock all», the
//! `main` window going, and a close racing «lock all».

use std::cell::{Cell, RefCell};
use std::collections::HashSet;

use super::{AfterClose, BrowserHost, end_standalone_with, window_gone};
use crate::browser_window::BrowserWindows;

#[derive(Default)]
struct Fake {
    open: RefCell<HashSet<String>>,
    main: Cell<bool>,
    running: RefCell<HashSet<String>>,
    log: RefCell<Vec<String>>,
}

impl Fake {
    fn with(id: &str, running: bool) -> Self {
        let fake = Self::default();
        fake.open.borrow_mut().insert(id.to_owned());
        fake.main.set(true);
        if running {
            fake.running.borrow_mut().insert(id.to_owned());
        }
        fake
    }
    fn log(&self) -> Vec<String> {
        self.log.borrow().clone()
    }
}

impl BrowserHost for Fake {
    fn window_open(&self, id: &str) -> bool {
        self.open.borrow().contains(id)
    }
    fn close_window(&self, id: &str) -> bool {
        self.log.borrow_mut().push(format!("close-window {id}"));
        self.open.borrow_mut().remove(id)
    }
    fn main_open(&self) -> bool {
        self.main.get()
    }
    fn browser_runs(&self, id: &str) -> bool {
        self.running.borrow().contains(id)
    }
    fn close_in_machine(&self, id: &str) {
        self.log.borrow_mut().push(format!("close-in-machine {id}"));
    }
    fn show_docked(&self, id: &str) {
        self.log.borrow_mut().push(format!("show-docked {id}"));
    }
}

#[test]
fn the_persons_close_docks_a_running_browser_back_into_the_app() {
    let (host, state) = (Fake::with("w", true), BrowserWindows::default());
    assert_eq!(window_gone(&host, &state, "w"), AfterClose::Redock);
    assert!(state.is_embedded("w"), "the work area takes it");
    assert_eq!(host.log(), ["show-docked w"], "it is not stopped");
}

#[test]
fn the_persons_close_of_a_browser_that_no_longer_runs_brings_nothing_forward() {
    let (host, state) = (Fake::with("w", false), BrowserWindows::default());
    assert_eq!(window_gone(&host, &state, "w"), AfterClose::End);
    assert!(!state.is_embedded("w"));
    assert_eq!(host.log(), ["close-in-machine w"], "no focus jump, no new start");
}

#[test]
fn locking_all_ends_the_browser_and_its_window_never_docks() {
    let (host, state) = (Fake::with("w", true), BrowserWindows::default());
    end_standalone_with(&host, &state, "w");
    // The window's `Destroyed` follows the close.
    assert_eq!(window_gone(&host, &state, "w"), AfterClose::Keep);
    assert_eq!(host.log(), ["close-in-machine w", "close-window w"]);
    assert!(!state.is_hiding("w"), "no mark left behind");
}

#[test]
fn the_main_window_going_ends_every_browser_without_docking() {
    let (host, state) = (Fake::with("w", true), BrowserWindows::default());
    host.main.set(false);
    end_standalone_with(&host, &state, "w");
    assert_eq!(window_gone(&host, &state, "w"), AfterClose::Keep);
    assert!(!host.log().iter().any(|l| l.starts_with("show-docked")));
}

#[test]
fn a_close_racing_lock_all_leaves_no_stale_mark() {
    let (host, state) = (Fake::with("w", true), BrowserWindows::default());
    // The person's close got there first: the window is already gone.
    host.open.borrow_mut().clear();
    end_standalone_with(&host, &state, "w");
    assert!(
        !state.is_hiding("w"),
        "a later window of the profile is not taken for one being hidden"
    );
    // Or the window goes between the mark and the close: its `Destroyed` takes the mark.
    let (host, state) = (Fake::with("v", true), BrowserWindows::default());
    state.mark_hiding("v");
    assert_eq!(window_gone(&host, &state, "v"), AfterClose::Keep);
    assert!(!state.is_hiding("v"));
}
