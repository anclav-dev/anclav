//! Security and ownership invariants for browser IPC commands (`browser.rs`).

use super::{ensure_browser_caller, resolve_profile, view_owner};

#[test]
fn browser_window_is_strictly_scoped_to_its_own_profile() {
    assert_eq!(
        resolve_profile("browser-work", None).unwrap(),
        ("work".to_owned(), false)
    );
    assert_eq!(
        resolve_profile("browser-work", Some("work")).unwrap(),
        ("work".to_owned(), false)
    );
    assert!(
        resolve_profile("browser-work", Some("home")).is_err(),
        "browser window must never reach another profile"
    );
    assert!(
        resolve_profile("browser-work", Some("")).is_err(),
        "empty requested profile on browser window is rejected"
    );
}

#[test]
fn main_window_requires_explicit_profile_id_and_other_windows_are_refused() {
    assert_eq!(
        resolve_profile("main", Some("work")).unwrap(),
        ("work".to_owned(), true)
    );
    assert!(
        resolve_profile("main", None).is_err(),
        "main window must supply profile_id"
    );
    assert!(
        resolve_profile("main", Some("")).is_err(),
        "main window cannot supply empty profile_id"
    );
    for other in ["terminal-work", "tray", "browser-", "unknown"] {
        assert!(
            resolve_profile(other, Some("work")).is_err(),
            "{other} must be refused"
        );
    }
}

#[test]
fn clipboard_caller_allows_only_main_and_browser_windows() {
    assert!(ensure_browser_caller("main").is_ok());
    assert!(ensure_browser_caller("browser-work").is_ok());
    for other in ["terminal-work", "tray", "browser-", "other"] {
        assert!(ensure_browser_caller(other).is_err(), "{other}");
    }
}

#[test]
fn view_owners_isolate_main_and_standalone_windows() {
    assert_eq!(view_owner("main", "work"), "main:work");
    assert_eq!(view_owner("browser-work", "work"), "browser-work:work");
    assert_ne!(view_owner("main", "work"), view_owner("browser-work", "work"));
}
