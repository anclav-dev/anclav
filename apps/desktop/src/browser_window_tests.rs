//! Unit tests for browser window tracking and embedded/dock handoff state.

use std::time::Duration;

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
}
