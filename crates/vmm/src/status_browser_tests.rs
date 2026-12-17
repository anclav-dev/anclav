use std::sync::Arc;
use std::time::{Duration, Instant};

use anclav_domain::{BrowserTab, BrowserTabs};
use anclav_guest_protocol::BrowserState;

use super::super::StatusBoard;
use super::TABS_EVERY;

fn board() -> (tempfile::TempDir, Arc<StatusBoard>) {
    let dir = tempfile::tempdir().unwrap();
    let b = Arc::new(StatusBoard::new(dir.path().join("status.json")));
    (dir, b)
}

/// The revision once it reached `n`, within a few seconds.
fn revision_reaches(b: &StatusBoard, n: u32) -> u32 {
    let t = Instant::now();
    while b.get().browser_tabs < n && t.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(20));
    }
    b.get().browser_tabs
}

fn running(run: u32) -> BrowserState {
    BrowserState::Running {
        opened: 0,
        run,
        limited: false,
        dialog: false,
    }
}

fn one(title: &str) -> BrowserTabs {
    BrowserTabs {
        tabs: vec![BrowserTab {
            title: title.into(),
            url: "https://docs.example/".into(),
            icon: None,
            active: true,
            sleeping: false,
        }],
        total: 1,
    }
}

#[test]
fn the_tabs_stay_in_memory_and_the_status_file_counts_their_changes_only() {
    let (d, b) = board();
    b.set_browser(running(1));
    b.set_tabs(one("Private notes"));
    assert_eq!(b.tabs(), one("Private notes"));
    assert_eq!(b.get().browser_tabs, 1);
    b.set_tabs(one("Private notes"));
    assert_eq!(b.get().browser_tabs, 1, "the same list again moves nothing");
    b.set_tabs(one("Other"));
    assert_eq!(b.tabs(), one("Other"), "the list is the latest at once");
    assert_eq!(
        revision_reaches(&b, 2),
        2,
        "its change is told once its turn comes"
    );
    b.flush();
    let on_disk = std::fs::read_to_string(d.path().join("status.json")).unwrap();
    let read: serde_json::Value = serde_json::from_str(&on_disk).unwrap();
    assert_eq!(read["browser_tabs"], 2);
    assert!(
        !on_disk.contains("Other") && !on_disk.contains("docs.example"),
        "no title or address on the disk"
    );
}

#[test]
fn a_title_that_blinks_moves_the_status_at_most_once_a_turn() {
    let (_d, b) = board();
    b.set_browser(running(1));
    let start = Instant::now();
    b.set_tabs(one("(0) Chat"));
    for i in 1..=50 {
        b.set_tabs(one(&format!("({i}) Chat")));
    }
    assert_eq!(b.get().browser_tabs, 1, "one at once, the rest wait");
    assert_eq!(revision_reaches(&b, 2), 2);
    assert!(start.elapsed() >= TABS_EVERY, "not before its turn");
    std::thread::sleep(TABS_EVERY + Duration::from_millis(200));
    assert_eq!(b.get().browser_tabs, 2, "fifty changes, two tellings");
    assert_eq!(b.tabs(), one("(50) Chat"));
}

#[test]
fn a_closed_browser_holds_no_tabs() {
    let (_d, b) = board();
    b.set_browser(running(1));
    b.set_tabs(one("Docs"));
    b.set_browser(BrowserState::Stopped);
    assert_eq!(b.tabs(), BrowserTabs::default());
    assert_eq!(
        b.get().browser_tabs,
        2,
        "emptied: the page asks again and finds none"
    );
    b.set_browser(running(2));
    assert_eq!(b.get().browser_tabs, 2, "nothing to empty");
}

#[test]
fn only_the_idle_policys_close_is_sleep_and_a_start_or_the_persons_ask_wakes_it() {
    let (_d, b) = board();
    b.set_browser(running(1));
    b.set_browser_asleep(Duration::from_secs(20 * 60));
    b.set_browser(BrowserState::Stopped);
    assert_eq!(
        b.get().browser_unused_ms,
        Some(1_200_000),
        "closed by the idle policy, and after how long"
    );
    b.set_browser(running(2));
    assert_eq!(b.get().browser_unused_ms, None, "it runs again");
    b.set_browser_asleep(Duration::from_secs(60));
    b.set_browser(BrowserState::Stopped);
    b.wake_browser();
    assert_eq!(b.get().browser_unused_ms, None, "the person asked for it");
}

#[test]
fn rapid_stop_and_start_cycles_never_spawn_more_than_one_timer_thread() {
    let (_d, b) = board();
    // Tabs arriving while the browser is not running are ignored.
    b.set_tabs(one("Ghost"));
    assert_eq!(b.tabs(), BrowserTabs::default());
    assert_eq!(b.get().browser_tabs, 0);

    b.set_browser(running(1));
    b.set_tabs(one("First"));
    assert_eq!(b.get().browser_tabs, 1);

    for i in 2..=20u32 {
        b.set_browser(BrowserState::Stopped);
        b.set_browser(running(i));
        b.set_tabs(one(&format!("Run {i}")));
    }
    let spawns = b.tabs.lock().unwrap().spawns;
    assert_eq!(spawns, 1, "at most one timer thread alive across rapid restarts");
    let before = b.get().browser_tabs;
    assert_eq!(revision_reaches(&b, before + 1), before + 1);
    assert_eq!(b.tabs(), one("Run 20"));
}
