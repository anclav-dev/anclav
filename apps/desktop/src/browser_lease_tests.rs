//! Unit tests for refcounted, generation-guarded browser viewer leases (`browser_lease.rs`).

use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use anclav_domain::ProfileId;

use super::ViewerLeases;

fn pid(name: &str) -> ProfileId {
    ProfileId::try_from(name).unwrap()
}

fn wait_until(cond: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(1);
    while Instant::now() < deadline && !cond() {
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn single_viewer_notifies_immediately_refreshes_and_releases_on_drop() {
    let leases = ViewerLeases::default();
    let seen = Arc::new(Mutex::new(Vec::<bool>::new()));
    let sink = Arc::clone(&seen);
    let guard = leases.acquire(pid("work"), Duration::from_millis(30), move |active| {
        sink.lock().unwrap().push(active);
    });

    wait_until(|| seen.lock().unwrap().len() >= 2);
    let before_drop = seen.lock().unwrap().clone();
    assert!(
        before_drop.len() >= 2,
        "expected initial + refresh: {before_drop:?}"
    );
    assert!(before_drop.iter().all(|&v| v), "{before_drop:?}");

    let started = Instant::now();
    drop(guard);

    wait_until(|| seen.lock().unwrap().last() == Some(&false));
    assert_eq!(seen.lock().unwrap().last(), Some(&false));
    assert!(
        started.elapsed() < Duration::from_millis(500),
        "lease release took too long: {:?}",
        started.elapsed()
    );
}

#[test]
fn overlapping_dock_popout_viewers_only_release_when_last_viewer_closes() {
    let leases = ViewerLeases::default();
    let seen = Arc::new(Mutex::new(Vec::<bool>::new()));
    let id = pid("dock-race");

    let s1 = Arc::clone(&seen);
    let first = leases.acquire(id.clone(), Duration::from_secs(10), move |active| {
        s1.lock().unwrap().push(active);
    });
    wait_until(|| !seen.lock().unwrap().is_empty());

    // Second viewer opens (e.g. embedded pane / standalone pop-out) before first closes.
    let s2 = Arc::clone(&seen);
    let second = leases.acquire(id, Duration::from_secs(10), move |active| {
        s2.lock().unwrap().push(active);
    });
    wait_until(|| seen.lock().unwrap().len() >= 2);

    // Dropping the older viewer while the newer viewer is active must NEVER emit `false`.
    drop(first);
    thread::sleep(Duration::from_millis(60));
    {
        let events = seen.lock().unwrap();
        assert!(
            !events.contains(&false),
            "closing old viewer while new viewer is active emitted false: {events:?}"
        );
    }

    // Dropping the last viewer emits `false` promptly.
    drop(second);
    wait_until(|| seen.lock().unwrap().last() == Some(&false));
    assert_eq!(seen.lock().unwrap().last(), Some(&false));
}

#[test]
fn rapid_close_then_reopen_cancels_stale_release_via_generation_guard() {
    let leases = ViewerLeases::default();
    let seen = Arc::new(Mutex::new(Vec::<bool>::new()));
    let id = pid("reopen-race");

    // Slow down the first viewer's initial `notify(true)` slightly so drop + reopen
    // happens before the first thread even reaches its post-loop release check.
    let (tx_entered, rx_entered) = std::sync::mpsc::channel();
    let (tx_continue, rx_continue) = std::sync::mpsc::channel();
    let s1 = Arc::clone(&seen);
    let first = leases.acquire(id.clone(), Duration::from_secs(10), move |active| {
        if active {
            let _ = tx_entered.send(());
            let _ = rx_continue.recv();
        }
        s1.lock().unwrap().push(active);
    });
    rx_entered.recv_timeout(Duration::from_secs(1)).unwrap();

    // First viewer drops (`count: 1 -> 0`, captures gen=1), then second viewer
    // immediately opens (`count: 0 -> 1`, bumps gen=2) before first thread finishes.
    drop(first);
    let s2 = Arc::clone(&seen);
    let second = leases.acquire(id, Duration::from_secs(10), move |active| {
        s2.lock().unwrap().push(active);
    });

    // Unblock first thread: it must see gen=2 != 1 and skip emitting `false`.
    let _ = tx_continue.send(());
    wait_until(|| seen.lock().unwrap().len() >= 2);
    thread::sleep(Duration::from_millis(50));
    assert!(
        !seen.lock().unwrap().contains(&false),
        "stale release from gen 1 must be suppressed: {:?}",
        seen.lock().unwrap()
    );

    // Closing the second (last) viewer emits `false`.
    drop(second);
    wait_until(|| seen.lock().unwrap().last() == Some(&false));
    assert_eq!(seen.lock().unwrap().last(), Some(&false));
}
