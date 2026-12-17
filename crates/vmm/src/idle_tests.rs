#![allow(clippy::panic, reason = "tests fail by panicking")]

use super::*;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::UNIX_EPOCH;

use anclav_domain::IdleState;

use crate::ssh_bridge::SshBridgeCounters;

#[path = "idle_browser_tests.rs"]
mod browser_tests;

const BASE_UNIX_S: u64 = 1_800_000_000;

const fn secs(s: u64) -> Duration {
    Duration::from_secs(s)
}

#[derive(Debug)]
struct FakeClock(Mutex<(Instant, SystemTime)>);

impl FakeClock {
    fn new() -> Arc<Self> {
        Arc::new(Self(Mutex::new((Instant::now(), UNIX_EPOCH + secs(BASE_UNIX_S)))))
    }

    fn advance_both(&self, delta: Duration) {
        let mut g = self.0.lock().unwrap();
        g.0 += delta;
        g.1 += delta;
    }

    fn advance_wall(&self, delta: Duration) {
        self.0.lock().unwrap().1 += delta;
    }

    fn rewind_wall(&self, delta: Duration) {
        let mut g = self.0.lock().unwrap();
        g.1 = g.1.checked_sub(delta).unwrap_or(UNIX_EPOCH);
    }

    fn unix_s(&self) -> u64 {
        self.0
            .lock()
            .unwrap()
            .1
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs()
    }
}

impl Clock for FakeClock {
    fn now_mono(&self) -> Instant {
        self.0.lock().unwrap().0
    }

    fn now_wall(&self) -> SystemTime {
        self.0.lock().unwrap().1
    }
}

#[derive(Debug, Default)]
struct Recorder {
    give_backs: AtomicUsize,
    browser_sleeps: AtomicUsize,
    stops: AtomicUsize,
    statuses: Mutex<Vec<Option<IdleStatus>>>,
    activities: Mutex<Vec<bool>>,
    wakes: AtomicUsize,
}

impl Recorder {
    fn last_status(&self) -> Option<IdleStatus> {
        self.statuses.lock().unwrap().last().copied().flatten()
    }

    fn stops(&self) -> usize {
        self.stops.load(Ordering::Relaxed)
    }
    fn give_backs(&self) -> usize {
        self.give_backs.load(Ordering::Relaxed)
    }
    fn browser_sleeps(&self) -> usize {
        self.browser_sleeps.load(Ordering::Relaxed)
    }
    fn activities(&self) -> Vec<bool> {
        self.activities.lock().unwrap().clone()
    }
}

impl OnIdle for Recorder {
    fn give_back_memory(&self) {
        self.give_backs.fetch_add(1, Ordering::Relaxed);
    }

    fn sleep_browser(&self, _unused: Duration) {
        self.browser_sleeps.fetch_add(1, Ordering::Relaxed);
    }

    fn stop(&self) -> bool {
        self.stops.fetch_add(1, Ordering::Relaxed);
        true
    }

    fn status_changed(&self, status: Option<IdleStatus>) {
        self.statuses.lock().unwrap().push(status);
    }

    fn activity_changed(&self, active: bool) {
        self.activities.lock().unwrap().push(active);
    }

    fn host_slept(&self) {
        self.wakes.fetch_add(1, Ordering::Relaxed);
    }
}

fn policy(reclaim_s: Option<u64>, stop_s: Option<u64>, keep_awake: bool) -> IdlePolicy {
    IdlePolicy {
        reclaim_after_ms: reclaim_s.map(|s| s * 1_000),
        stop_after_ms: stop_s.map(|s| s * 1_000),
        keep_awake,
        browser_sleep_after_ms: None,
    }
}

fn setup(reclaim_s: Option<u64>, stop_s: Option<u64>) -> (Arc<FakeClock>, Arc<Idle>, Recorder) {
    let clock = FakeClock::new();
    let idle = Arc::new(Idle::with_clock(
        policy(reclaim_s, stop_s, false),
        Arc::clone(&clock) as Arc<dyn Clock>,
    ));
    (clock, idle, Recorder::default())
}

fn step_status(idle: &Idle, rec: &Recorder) -> IdleStatus {
    assert!(!idle.step(rec));
    rec.last_status().unwrap()
}

#[test]
fn unused_machine_reclaims_memory_enters_60s_grace_then_stops() {
    let (clock, idle, rec) = setup(Some(120), Some(300));
    clock.advance_both(secs(600));
    assert!(!idle.step(&rec));
    assert_eq!((rec.last_status(), rec.give_backs()), (None, 0));

    idle.ready();
    let s0 = step_status(&idle, &rec);
    assert_eq!(
        (s0.state, s0.stop_at_s),
        (IdleState::Idle, Some(clock.unix_s() + 300))
    );

    clock.advance_both(secs(120));
    assert!(!idle.step(&rec));
    assert_eq!(rec.give_backs(), 1);

    clock.advance_both(secs(120));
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
    assert_eq!((rec.stops(), rec.give_backs()), (1, 1));
}

#[test]
fn laptop_sleep_exceeding_stop_after_enters_60s_grace_never_instant_stops() {
    let (clock, idle, rec) = setup(None, Some(1_800));
    idle.ready();
    assert!(!idle.step(&rec));
    clock.advance_both(secs(1));
    clock.advance_wall(secs(10_800));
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
fn sleep_edge_cases_jitter_backward_ntp_and_sleep_during_grace() {
    let (clock, idle, rec) = setup(None, Some(300));
    idle.ready();
    assert!(!idle.step(&rec));

    // Small wall jitter (8s <= 10s) and backward NTP step (-600s) credit zero sleep.
    clock.advance_both(secs(10));
    clock.advance_wall(secs(8));
    assert_eq!(step_status(&idle, &rec).state, IdleState::Idle);
    clock.advance_both(secs(10));
    clock.rewind_wall(secs(600));
    assert_eq!(
        (step_status(&idle, &rec).state, rec.stops()),
        (IdleState::Idle, 0)
    );

    // Enter Grace at 240s, then sleep 1h during Grace -> fresh 60s Grace on wake.
    clock.advance_both(secs(220));
    assert_eq!(step_status(&idle, &rec).state, IdleState::Grace);
    clock.advance_both(secs(30));
    clock.advance_wall(secs(3_600));
    let sg = step_status(&idle, &rec);
    assert_eq!(
        (sg.state, sg.stop_at_s),
        (IdleState::Grace, Some(clock.unix_s() + 60))
    );
}

#[test]
fn activity_touch_cancels_grace_and_drives_activity_book_transitions() {
    let (clock, idle, rec) = setup(None, Some(300));
    idle.ready();
    clock.advance_both(secs(240));
    assert_eq!(step_status(&idle, &rec).state, IdleState::Grace);

    idle.touch(IdleReason::Ssh);
    let sa = step_status(&idle, &rec);
    assert_eq!(
        (sa.state, sa.last_reason),
        (IdleState::Active, Some(IdleReason::Ssh))
    );
    assert_eq!(rec.activities(), vec![true]);

    clock.advance_both(ACTIVE_WINDOW);
    assert_eq!(step_status(&idle, &rec).state, IdleState::Idle);
    assert_eq!(rec.activities(), vec![true, false]);
}

#[test]
fn work_guard_cancels_grace_blocks_stop_and_reclaim_and_resumes_on_drop() {
    let (clock, idle, rec) = setup(Some(60), Some(300));
    idle.ready();
    clock.advance_both(secs(250));
    assert_eq!(step_status(&idle, &rec).state, IdleState::Grace);

    let guard = idle.hold_work(IdleReason::Install);
    let sw = step_status(&idle, &rec);
    assert_eq!(
        (sw.state, sw.last_reason, sw.stop_at_s),
        (IdleState::Active, Some(IdleReason::Install), None)
    );
    let give_backs_before = rec.give_backs();
    clock.advance_both(secs(3_600));
    assert!(!idle.step(&rec));
    assert_eq!((rec.stops(), rec.give_backs()), (0, give_backs_before));

    drop(guard);
    assert_eq!(step_status(&idle, &rec).stop_at_s, Some(clock.unix_s() + 300));
    clock.advance_both(secs(240));
    assert_eq!(step_status(&idle, &rec).state, IdleState::Grace);
}

#[test]
fn snooze_cancels_grace_and_extends_deadline_to_max_of_stop_after_and_duration() {
    let (clock, idle, rec) = setup(None, Some(600));
    idle.ready();
    clock.advance_both(secs(540));
    assert_eq!(step_status(&idle, &rec).state, IdleState::Grace);

    idle.snooze(secs(1_800));
    let snap = idle.status().unwrap();
    assert_eq!(
        (snap.state, snap.last_reason, snap.stop_at_s),
        (
            IdleState::Idle,
            Some(IdleReason::Snooze),
            Some(clock.unix_s() + 1_800)
        )
    );

    clock.advance_both(secs(600));
    let s1 = step_status(&idle, &rec);
    assert_eq!(
        (s1.state, s1.stop_at_s),
        (IdleState::Idle, Some(clock.unix_s() + 1_200))
    );

    clock.advance_both(secs(1_140));
    assert_eq!(step_status(&idle, &rec).state, IdleState::Grace);
}

#[test]
fn keep_awake_and_disabled_cancel_grace_never_stop_but_still_reclaim() {
    let (clock, idle, rec) = setup(Some(120), Some(300));
    idle.ready();
    clock.advance_both(secs(240));
    assert_eq!(step_status(&idle, &rec).state, IdleState::Grace);

    idle.set_policy(policy(Some(120), Some(300), true));
    let sk = step_status(&idle, &rec);
    assert_eq!(
        (sk.state, sk.stop_at_s, rec.give_backs()),
        (IdleState::KeepAwake, None, 1)
    );

    clock.advance_both(secs(7_200));
    assert!(!idle.step(&rec));
    assert_eq!((rec.stops(), rec.give_backs()), (0, 1));

    idle.set_policy(policy(Some(120), None, false));
    idle.touch(IdleReason::Terminal);
    let sd = step_status(&idle, &rec);
    assert_eq!((sd.state, sd.stop_at_s), (IdleState::Disabled, None));
    assert_eq!(rec.activities(), vec![true]);

    clock.advance_both(secs(120));
    assert!(!idle.step(&rec));
    assert_eq!((rec.give_backs(), rec.activities()), (2, vec![true, false]));
}

#[test]
fn probe_hides_idle_cpu_jitter_and_reports_active_cpu() {
    let (_clock, idle, rec) = setup(None, Some(300));
    idle.ready();
    idle.apply_probe_for_test(ProbeOutcome {
        active_reason: None,
        cpu_percent: 2,
    });
    assert_eq!(step_status(&idle, &rec).cpu_percent, None);
    idle.apply_probe_for_test(ProbeOutcome {
        active_reason: Some(IdleReason::Ssh),
        cpu_percent: 3,
    });
    assert_eq!(step_status(&idle, &rec).cpu_percent, None);
    idle.apply_probe_for_test(ProbeOutcome {
        active_reason: Some(IdleReason::Cpu),
        cpu_percent: 42,
    });
    let st = step_status(&idle, &rec);
    assert_eq!(st.state, IdleState::Active);
    assert_eq!(
        (st.last_reason, st.cpu_percent),
        (Some(IdleReason::Cpu), Some(42))
    );
}

#[test]
fn pre_sleep_probe_bytes_do_not_cancel_wake_time_grace() {
    #[derive(Debug)]
    struct ZeroCpu;
    impl CpuClock for ZeroCpu {
        fn process_cpu_ms(&self) -> u64 {
            0
        }
    }

    let (clock, idle, rec) = setup(None, Some(1_800));
    let net = Arc::new(AtomicU64::new(0));
    let mut probe = Some(ActivityProbe::with_clock(
        Arc::clone(&net),
        Arc::new(SshBridgeCounters::default()),
        Arc::new(AtomicU64::new(0)),
        ZeroCpu,
    ));
    let (mut next_probe, mut seen_sleep_gen) = (None, 0u64);
    idle.ready();
    assert!(!idle.step_with_probe(&rec, &mut probe, &mut next_probe, &mut seen_sleep_gen));

    net.fetch_add(8_192, Ordering::Relaxed);
    clock.advance_both(secs(16));
    clock.advance_wall(secs(10_800));
    assert!(!idle.step_with_probe(&rec, &mut probe, &mut next_probe, &mut seen_sleep_gen));
    let sg = rec.last_status().unwrap();
    assert_eq!(
        (sg.state, sg.stop_at_s),
        (IdleState::Grace, Some(clock.unix_s() + 60))
    );

    for _ in 0..3 {
        clock.advance_both(secs(15));
        assert!(!idle.step_with_probe(&rec, &mut probe, &mut next_probe, &mut seen_sleep_gen));
        assert_eq!(rec.last_status().unwrap().state, IdleState::Grace);
    }
    clock.advance_both(secs(15));
    assert!(idle.step_with_probe(&rec, &mut probe, &mut next_probe, &mut seen_sleep_gen));
    assert_eq!(rec.stops(), 1);
}
