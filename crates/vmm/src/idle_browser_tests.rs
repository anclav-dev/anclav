//! Deterministic tests for VMM idle browser sleep and 75-second viewer leases (ADR 0033).

use super::*;

fn browser_policy(sleep_s: Option<u64>, stop_s: Option<u64>) -> IdlePolicy {
    IdlePolicy {
        reclaim_after_ms: None,
        stop_after_ms: stop_s.map(|s| s * 1_000),
        keep_awake: false,
        browser_sleep_after_ms: sleep_s.map(|s| s * 1_000),
    }
}

fn setup_browser(sleep_s: Option<u64>, stop_s: Option<u64>) -> (Arc<FakeClock>, Arc<Idle>, Recorder) {
    let clock = FakeClock::new();
    let idle = Arc::new(Idle::with_clock(
        browser_policy(sleep_s, stop_s),
        Arc::clone(&clock) as Arc<dyn Clock>,
    ));
    (clock, idle, Recorder::default())
}

#[test]
fn browser_sleeps_once_after_timeout_when_zero_viewers_connected() {
    let (clock, idle, rec) = setup_browser(Some(600), Some(3_600));
    idle.ready();

    // Browser not running: advancing past timeout never fires sleep_browser.
    clock.advance_both(secs(700));
    assert!(!idle.step(&rec));
    assert_eq!(rec.browser_sleeps(), 0);

    // Browser opens with 0 viewers: stays awake at 599s, sleeps once at 600s.
    idle.set_browser_running(true);
    clock.advance_both(secs(599));
    assert!(!idle.step(&rec));
    assert_eq!(rec.browser_sleeps(), 0);

    clock.advance_both(secs(1));
    assert!(!idle.step(&rec));
    assert_eq!(rec.browser_sleeps(), 1);

    // Does not re-fire during the same running stretch.
    clock.advance_both(secs(600));
    assert!(!idle.step(&rec));
    assert_eq!(rec.browser_sleeps(), 1);

    // Stops and re-opens later: can sleep again in the new running stretch.
    idle.set_browser_running(false);
    idle.note_browser_open();
    clock.advance_both(secs(599));
    assert!(!idle.step(&rec));
    assert_eq!(rec.browser_sleeps(), 1);
    clock.advance_both(secs(1));
    assert!(!idle.step(&rec));
    assert_eq!(rec.browser_sleeps(), 2);
}

#[test]
fn active_viewer_lease_blocks_browser_sleep_and_expires_after_75s_on_crash() {
    let (clock, idle, rec) = setup_browser(Some(120), Some(1_800));
    idle.ready();
    idle.note_browser_open();

    // Renewing viewer lease every 60s blocks browser sleep indefinitely past 120s.
    for _ in 0..5 {
        idle.set_browser_viewer(true);
        let st = step_status(&idle, &rec);
        assert_eq!(st.last_reason, Some(IdleReason::Browser));
        clock.advance_both(secs(60));
        assert!(!idle.step(&rec));
        assert_eq!(rec.browser_sleeps(), 0);
    }

    // Viewer crashes right after its last lease refresh (no `active: false` ever sent).
    idle.set_browser_viewer(true);
    assert!(!idle.step(&rec));

    // At 75s the lease expires, and the 120s unviewed countdown starts from expiry.
    clock.advance_both(BROWSER_VIEWER_LEASE_TTL + secs(119));
    assert!(!idle.step(&rec));
    assert_eq!(rec.browser_sleeps(), 0);

    clock.advance_both(secs(1));
    assert!(!idle.step(&rec));
    assert_eq!(rec.browser_sleeps(), 1);
}

#[test]
fn viewer_disconnect_and_work_guard_control_browser_sleep_countdown() {
    let (clock, idle, rec) = setup_browser(Some(120), None);
    idle.ready();
    idle.note_browser_open();
    idle.set_browser_viewer(true);

    // Active for 30s, then viewer explicitly disconnects (`active: false`).
    clock.advance_both(secs(30));
    idle.set_browser_viewer(false);
    assert!(!idle.step(&rec));
    assert_eq!(rec.browser_sleeps(), 0);

    // Countdown starts immediately at disconnect (120s, not 120s + remaining lease).
    clock.advance_both(secs(119));
    assert!(!idle.step(&rec));
    assert_eq!(rec.browser_sleeps(), 0);

    // Acquiring a WorkGuard before expiry defers and resets browser sleep.
    let guard = idle.hold_work(IdleReason::Install);
    clock.advance_both(secs(300));
    assert!(!idle.step(&rec));
    assert_eq!(rec.browser_sleeps(), 0);

    drop(guard);
    clock.advance_both(secs(119));
    assert!(!idle.step(&rec));
    assert_eq!(rec.browser_sleeps(), 0);

    clock.advance_both(secs(1));
    assert!(!idle.step(&rec));
    assert_eq!(rec.browser_sleeps(), 1);
}

#[test]
fn enabling_browser_sleep_policy_resets_elapsed_instead_of_instant_sleep() {
    let (clock, idle, rec) = setup_browser(None, None);
    idle.ready();
    idle.note_browser_open();

    // Browser sits unviewed for 30 minutes while browser sleep is disabled.
    clock.advance_both(secs(1_800));
    assert!(!idle.step(&rec));
    assert_eq!(rec.browser_sleeps(), 0);

    // Enabling a 10-minute policy starts a fresh countdown rather than sleeping immediately.
    idle.set_policy(browser_policy(Some(600), None));
    assert!(!idle.step(&rec));
    assert_eq!(rec.browser_sleeps(), 0);

    clock.advance_both(secs(599));
    assert!(!idle.step(&rec));
    assert_eq!(rec.browser_sleeps(), 0);

    clock.advance_both(secs(1));
    assert!(!idle.step(&rec));
    assert_eq!(rec.browser_sleeps(), 1);
}

#[test]
fn short_stop_after_stays_active_while_typing_then_enters_full_60s_grace() {
    let (clock, idle, rec) = setup(None, Some(30));
    idle.ready();
    assert_eq!(step_status(&idle, &rec).state, IdleState::Grace);
    idle.touch(IdleReason::Terminal);
    assert_eq!(step_status(&idle, &rec).state, IdleState::Active);
    clock.advance_both(secs(20));
    idle.touch(IdleReason::Terminal);
    assert_eq!(step_status(&idle, &rec).state, IdleState::Active);

    clock.advance_both(ACTIVE_WINDOW);
    let sg = step_status(&idle, &rec);
    assert_eq!(
        (sg.state, sg.stop_at_s, rec.stops()),
        (IdleState::Grace, Some(clock.unix_s() + 60), 0)
    );
    clock.advance_both(secs(59));
    assert!(!idle.step(&rec));
    assert_eq!(rec.stops(), 0);
    clock.advance_both(secs(1));
    assert!(idle.step(&rec));
    assert_eq!(rec.stops(), 1);
}

#[test]
fn failed_stop_retries_after_backoff_on_background_thread() {
    struct FlakyStop {
        attempts: AtomicUsize,
        tx: Mutex<std::sync::mpsc::Sender<usize>>,
    }
    impl OnIdle for FlakyStop {
        fn give_back_memory(&self) {}
        fn stop(&self) -> bool {
            let n = self.attempts.fetch_add(1, Ordering::Relaxed) + 1;
            let _ = self.tx.lock().unwrap().send(n);
            n >= 2
        }
    }

    let idle = Arc::new(Idle::with_clock_and_grace(
        policy(None, None, false),
        Arc::new(SystemClock),
        Duration::from_millis(20),
    ));
    idle.set_policy(IdlePolicy {
        stop_after_ms: Some(15),
        ..IdlePolicy::default()
    });
    let (tx, rx) = std::sync::mpsc::channel();
    let i = Arc::clone(&idle);
    let handle = std::thread::spawn(move || {
        i.run_loop(
            &FlakyStop {
                attempts: AtomicUsize::new(0),
                tx: Mutex::new(tx),
            },
            &mut None,
            Duration::from_millis(25),
        );
    });
    idle.ready();
    assert_eq!(rx.recv_timeout(secs(2)), Ok(1));
    assert_eq!(rx.recv_timeout(secs(2)), Ok(2));
    handle.join().unwrap();
}

#[test]
fn a_wake_from_sleep_is_told_once_so_the_machines_clock_is_set_again() {
    let (clock, idle, rec) = setup_browser(None, None);
    idle.ready();
    let mut no_probe: Option<ActivityProbe<ProcessCpuClock>> = None;
    let (mut next, mut seen) = (None, 0u64);
    let wakes = |rec: &Recorder| rec.wakes.load(Ordering::Relaxed);
    // Jitter and a step back of the wall clock are no sleep.
    clock.advance_both(secs(15));
    clock.advance_wall(secs(8));
    assert!(!idle.step_with_probe(&rec, &mut no_probe, &mut next, &mut seen));
    clock.rewind_wall(secs(600));
    assert!(!idle.step_with_probe(&rec, &mut no_probe, &mut next, &mut seen));
    assert_eq!(wakes(&rec), 0);
    // A night with the lid closed: the wall clock moved on, the counter did not.
    clock.advance_both(secs(15));
    clock.advance_wall(secs(8 * 3_600));
    assert!(!idle.step_with_probe(&rec, &mut no_probe, &mut next, &mut seen));
    assert_eq!(wakes(&rec), 1);
    clock.advance_both(secs(15));
    assert!(!idle.step_with_probe(&rec, &mut no_probe, &mut next, &mut seen));
    assert_eq!(wakes(&rec), 1, "told once per wake");
}

#[test]
fn serialize_stop_retry_preserves_origin_idle_and_runs_teardown_once() {
    use std::io;

    for (first_idle, retry_idle) in [(false, true), (true, true), (true, false)] {
        let idle = Idle::new(IdlePolicy::default());
        idle.ready();
        let mut teardowns = 0usize;
        let mut recorded = None;

        let err = idle.serialize_stop(
            first_idle,
            || teardowns += 1,
            || Err(io::Error::new(io::ErrorKind::NotConnected, "transient")),
            |origin| recorded = Some(origin),
        );
        assert!(err.is_err());
        assert_eq!(teardowns, 1);
        assert_eq!(recorded, None);
        assert_eq!(idle.stop_phase(), StopPhase::TornDown { idle: first_idle });
        assert_eq!(idle.lifecycle(), Lifecycle::Stopping);

        let ok = idle.serialize_stop(
            retry_idle,
            || teardowns += 1,
            || Ok(()),
            |origin| recorded = Some(origin),
        );
        assert!(ok.is_ok());
        assert_eq!(teardowns, 1);
        assert_eq!(recorded, Some(first_idle));
        assert_eq!(idle.stop_phase(), StopPhase::PoweredOff);
        assert_eq!(idle.lifecycle(), Lifecycle::Stopped);
    }
}
