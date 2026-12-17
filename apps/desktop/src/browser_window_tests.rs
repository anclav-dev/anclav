//! Unit tests for browser window tracking and embedded/dock handoff state.

use std::time::Duration;

use super::close::{AfterClose, after_close};
use super::{BrowserWindows, label, profile_of};

#[test]
fn only_a_browser_windows_label_names_a_profile() {
    assert_eq!(profile_of(&label("work-1")), Some("work-1"));
    assert_eq!(profile_of("main"), None);
    assert_eq!(profile_of("browser-"), None);
}

#[test]
fn an_open_after_a_window_closed_waits_for_its_browser_to_close() {
    let windows = std::sync::Arc::new(BrowserWindows::default());
    windows.closing("work");
    let (done, waited) = std::sync::mpsc::channel();
    let opener = std::sync::Arc::clone(&windows);
    std::thread::spawn(move || {
        opener.wait_closed("work");
        done.send(()).unwrap();
    });
    assert!(
        waited.recv_timeout(Duration::from_millis(100)).is_err(),
        "it waits"
    );
    windows.wait_closed("home");
    windows.closed("work");
    waited.recv_timeout(Duration::from_secs(5)).unwrap();
}

#[test]
fn quitting_waits_for_every_browser_being_closed_and_only_for_those() {
    let windows = std::sync::Arc::new(BrowserWindows::default());
    windows.wait_all_closed();
    windows.closing("work");
    windows.closing("home");
    let (done, waited) = std::sync::mpsc::channel();
    let quit = std::sync::Arc::clone(&windows);
    std::thread::spawn(move || {
        quit.wait_all_closed();
        done.send(()).unwrap();
    });
    windows.closed("work");
    assert!(
        waited.recv_timeout(Duration::from_millis(100)).is_err(),
        "home still closes"
    );
    windows.closed("home");
    waited.recv_timeout(Duration::from_secs(5)).unwrap();
}

#[test]
fn embedded_and_docking_state_tracks_handoffs_cleanly() {
    let windows = BrowserWindows::default();
    assert!(!windows.is_embedded("work"));
    windows.set_embedded("work", true);
    windows.set_embedded("home", true);
    assert!(windows.is_embedded("work"));
    windows.set_embedded("work", false);
    assert!(!windows.is_embedded("work"));
    let mut rest = windows.take_all_embedded();
    rest.sort();
    assert_eq!(rest, vec!["home"]);
    assert!(!windows.is_embedded("home"));

    assert!(!windows.take_docking("work"));
    windows.mark_docking("work");
    assert!(windows.take_docking("work"));
    assert!(!windows.take_docking("work"), "docking flag is consumed once");

    assert!(!windows.is_hiding("work"));
    assert!(!windows.take_hiding("work"));
    windows.mark_hiding("work");
    windows.mark_hiding("work");
    assert!(windows.is_hiding("work"));
    assert!(windows.take_hiding("work"));
    assert!(windows.is_hiding("work"), "second hide mark stays pending");
    assert!(windows.take_hiding("work"));
    assert!(!windows.is_hiding("work"));
    assert!(!windows.take_hiding("work"), "hiding counter is exhausted");
}

#[test]
fn concurrent_closes_for_the_same_profile_are_refcounted() {
    let windows = std::sync::Arc::new(BrowserWindows::default());
    windows.closing("work");
    windows.closing("work");
    let (done, waited) = std::sync::mpsc::channel();
    let shared = std::sync::Arc::clone(&windows);
    std::thread::spawn(move || {
        shared.wait_all_closed();
        done.send(()).unwrap();
    });

    windows.closed("work");
    assert!(
        waited.recv_timeout(Duration::from_millis(100)).is_err(),
        "second in-flight close must keep waiters blocked"
    );
    assert!(windows.has_closing());

    windows.closed("work");
    waited.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(!windows.has_closing());
}

#[test]
fn closing_a_standalone_browser_window_docks_a_running_browser_back_and_nothing_else() {
    // The person's close (its «✕», the system's close button, ⌘W) of a running browser: back into the app.
    assert_eq!(after_close(false, true, true), AfterClose::Redock);
    // A browser that no longer runs (quit inside, crashed, machine stopped): it just goes.
    assert_eq!(after_close(false, true, false), AfterClose::End);
    // Put away with «–», docked on purpose, or ended on purpose: nothing more to do.
    assert_eq!(after_close(true, true, true), AfterClose::Keep);
    assert_eq!(after_close(true, false, true), AfterClose::Keep);
    // Nothing to dock into: it closes in its machine rather than run unseen.
    assert_eq!(after_close(false, false, true), AfterClose::End);
}
