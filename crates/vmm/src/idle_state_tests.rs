use super::*;
use crate::idle::GRACE_DURATION;

fn browser_state(mono: Instant, wall: SystemTime) -> State {
    let policy = IdlePolicy {
        reclaim_after_ms: None,
        stop_after_ms: None,
        keep_awake: true,
        browser_sleep_after_ms: Some(120_000),
    };
    let mut s = State::new(policy, mono, wall);
    s.lifecycle = Lifecycle::Running;
    s.browser_running = true;
    s
}

#[test]
fn host_sleep_with_active_browser_viewer_grants_post_wake_lease_grace() {
    let mut mono = Instant::now();
    let mut wall = UNIX_EPOCH + Duration::from_secs(1_800_000_000);
    let mut s = browser_state(mono, wall);
    s.browser_viewer_lease_until = Some(mono + BROWSER_VIEWER_LEASE_TTL);

    // Laptop sleeps for 2 hours while a browser window is open.
    mono += Duration::from_secs(1);
    wall += Duration::from_secs(7_201);
    s.advance_time(mono, wall, GRACE_DURATION);
    assert_eq!(s.browser_idle_elapsed, Duration::ZERO);
    assert_eq!(
        s.browser_viewer_lease_until,
        Some(mono + BROWSER_VIEWER_LEASE_TTL)
    );
    let (next, _, _) = s.evaluate(mono, wall, GRACE_DURATION);
    assert!(
        matches!(next, Next::Wait(_)),
        "active viewer must survive wake: {next:?}"
    );

    // Without renewal after wake, lease expires after TTL, then browser_sleep_after_ms runs.
    mono += BROWSER_VIEWER_LEASE_TTL + Duration::from_secs(119);
    wall += BROWSER_VIEWER_LEASE_TTL + Duration::from_secs(119);
    s.advance_time(mono, wall, GRACE_DURATION);
    assert!(matches!(s.evaluate(mono, wall, GRACE_DURATION).0, Next::Wait(_)));

    mono += Duration::from_secs(1);
    wall += Duration::from_secs(1);
    s.advance_time(mono, wall, GRACE_DURATION);
    assert_eq!(s.evaluate(mono, wall, GRACE_DURATION).0, Next::SleepBrowser);
}

#[test]
fn host_sleep_without_browser_viewer_still_counts_toward_browser_sleep() {
    let mut mono = Instant::now();
    let mut wall = UNIX_EPOCH + Duration::from_secs(1_800_000_000);
    let mut s = browser_state(mono, wall);

    mono += Duration::from_secs(1);
    wall += Duration::from_secs(601);
    s.advance_time(mono, wall, GRACE_DURATION);
    assert_eq!(s.evaluate(mono, wall, GRACE_DURATION).0, Next::SleepBrowser);
}
