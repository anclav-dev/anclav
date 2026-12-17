use anclav_guest_protocol::BrowserState;

use super::*;
use anclav_vmm_protocol::read_json;

fn board() -> (tempfile::TempDir, StatusBoard) {
    let dir = tempfile::tempdir().unwrap();
    let b = StatusBoard::new(dir.path().join("status.json"));
    (dir, b)
}

#[test]
fn good_news_clears_an_old_error_and_stopping_keeps_it() {
    let (_d, b) = board();
    b.fail(Fault::AgentSilent, "agent crashed");
    b.set(Phase::Booting, |_| {});
    assert_eq!((b.get().error, b.get().fault), (None, None));
    b.fail(Fault::AgentFailed, "bad locale");
    b.set(Phase::Stopping, |_| {});
    assert_eq!(b.get().error.as_deref(), Some("bad locale"));
    assert_eq!(b.get().fault, Some(Fault::AgentFailed));
}

#[test]
fn a_project_report_reaches_the_file_capped_and_only_when_it_changed() {
    let (d, b) = board();
    let file = d.path().join("status.json");
    let paths: Vec<String> = (0..50).map(|i| format!("c{i}")).collect();
    let status = ProjectStatus {
        name: "web".into(),
        state: "synced".into(),
        report: Some(SyncReport {
            conflicts: paths.clone(),
            ..SyncReport::default()
        }),
    };
    b.set_project("web", Some(status.clone()));
    let on_disk: VmStatus = read_json(&file).unwrap();
    let shown = on_disk.projects[0].report.clone().unwrap();
    assert_eq!(shown.conflicts.len(), anclav_domain::REPORT_PATHS);
    assert_eq!(shown.conflicts_total(), 50);
    assert_eq!(b.project_report("web").unwrap().conflicts, paths);
    // The same report again leaves the file alone.
    std::fs::remove_file(&file).unwrap();
    b.set_project("web", Some(status));
    assert!(!file.exists());
    b.set_project("web", None);
    assert!(file.exists());
    assert_eq!(b.project_report("web"), None);
}

#[test]
fn where_the_exit_is_stays_in_memory() {
    let (d, b) = board();
    assert_eq!(b.located(Duration::ZERO), None);
    let found = ExitAddress::Found {
        ip: [203, 0, 113, 7].into(),
        country: Some("NL".into()),
        city: None,
        timezone: None,
        coords: None,
    };
    b.set_located(found.clone());
    b.set(Phase::Ready, |_| {});
    assert_eq!(b.located(Duration::ZERO), Some(found));
    let file = std::fs::read_to_string(d.path().join("status.json")).unwrap();
    assert!(!file.contains("203.0.113.7"), "{file}");
}

#[test]
fn pin_mismatch_stays_in_memory_and_never_reaches_status_file() {
    let (d, b) = board();
    let mismatch = anclav_net::PinMismatch {
        mode: anclav_net::PinMode::Ip,
        expected: "203.0.113.7".into(),
        observed: "198.51.100.9".into(),
    };
    let report = ExitReport::from_pin_gate(&anclav_net::PinGate::Mismatch(mismatch)).unwrap();
    b.set_network(&report);
    let live = b.get();
    assert_eq!(live.exit_why.as_deref(), Some("exitPinMismatch"));
    assert_eq!(
        live.pin_mismatch,
        Some(PinMismatch {
            mode: PinMode::Ip,
            expected: "203.0.113.7".into(),
            observed: "198.51.100.9".into(),
        })
    );
    let file = std::fs::read_to_string(d.path().join("status.json")).unwrap();
    assert!(!file.contains("203.0.113.7"), "{file}");
    assert!(!file.contains("198.51.100.9"), "{file}");
    assert!(!file.contains("pin_mismatch"), "{file}");
    assert!(file.contains("exitPinMismatch"), "{file}");
}

#[test]
fn failures_reach_the_status_file() {
    let (d, b) = board();
    b.try_fail("libkrun start_enter failed");
    let on_disk: VmStatus = read_json(&d.path().join("status.json")).unwrap();
    assert_eq!(on_disk.phase, Phase::Failed);
    assert_eq!(on_disk.error.as_deref(), Some("libkrun start_enter failed"));
    assert_eq!(b.wait_settled(Duration::from_secs(1)).phase, Phase::Failed);
}

#[test]
fn a_new_open_forgets_the_browsers_last_failure_only() {
    let (_d, b) = board();
    let running = BrowserState::Running {
        opened: 0,
        run: 1,
        limited: false,
        dialog: false,
    };
    b.set_browser(running.clone());
    b.forget_browser_failure();
    assert_eq!(b.get().browser, Some(running));
    b.set_browser(BrowserState::Failed {
        error: "no display".into(),
        why: anclav_domain::BrowserFault::Failed,
    });
    b.forget_browser_failure();
    assert_eq!(b.get().browser, None);
}

#[test]
fn idle_status_mirrors_only_on_meaningful_transitions_or_15s_deadline_shifts() {
    use anclav_domain::{IdleReason, IdleState};
    let (d, b) = board();
    let file = d.path().join("status.json");
    let base = IdleStatus {
        state: IdleState::Idle,
        last_reason: Some(IdleReason::Ssh),
        stop_at_s: Some(1_800_001_000),
        cpu_percent: Some(2),
    };
    b.set_idle(Some(base));
    let on_disk: VmStatus = read_json(&file).unwrap();
    assert_eq!(on_disk.idle, Some(base));

    // Small deadline shift (< 15s) does NOT rewrite status.json.
    std::fs::remove_file(&file).unwrap();
    b.set_idle(Some(IdleStatus {
        stop_at_s: Some(1_800_001_014),
        ..base
    }));
    assert!(!file.exists(), "must not mirror small stop_at_s drift");

    // Shift >= 15s mirrors immediately.
    b.set_idle(Some(IdleStatus {
        stop_at_s: Some(1_800_001_015),
        ..base
    }));
    assert!(file.exists(), "shift >= 15s must mirror");

    // Entering Grace or KeepAwake mirrors immediately regardless of stop_at_s.
    std::fs::remove_file(&file).unwrap();
    b.set_idle(Some(IdleStatus {
        state: IdleState::Grace,
        stop_at_s: Some(1_800_001_015),
        ..base
    }));
    assert!(file.exists(), "entering Grace must mirror immediately");

    std::fs::remove_file(&file).unwrap();
    b.set_idle(Some(IdleStatus {
        state: IdleState::KeepAwake,
        stop_at_s: None,
        ..base
    }));
    assert!(file.exists(), "entering KeepAwake must mirror immediately");

    // CPU percentage or reason change mirrors immediately.
    std::fs::remove_file(&file).unwrap();
    b.set_idle(Some(IdleStatus {
        state: IdleState::KeepAwake,
        last_reason: Some(IdleReason::Network),
        stop_at_s: None,
        cpu_percent: Some(2),
    }));
    assert!(file.exists(), "last_reason change must mirror");

    // CPU jitter < 5% does NOT mirror; >= 5% or Option presence flip mirrors immediately.
    std::fs::remove_file(&file).unwrap();
    b.set_idle(Some(IdleStatus {
        state: IdleState::KeepAwake,
        last_reason: Some(IdleReason::Network),
        stop_at_s: None,
        cpu_percent: Some(6),
    }));
    assert!(!file.exists(), "cpu_percent jitter < 5% must not mirror");

    b.set_idle(Some(IdleStatus {
        state: IdleState::KeepAwake,
        last_reason: Some(IdleReason::Network),
        stop_at_s: None,
        cpu_percent: Some(7),
    }));
    assert!(file.exists(), "cpu_percent shift >= 5% must mirror");

    std::fs::remove_file(&file).unwrap();
    b.set_idle(Some(IdleStatus {
        state: IdleState::KeepAwake,
        last_reason: Some(IdleReason::Network),
        stop_at_s: None,
        cpu_percent: None,
    }));
    assert!(file.exists(), "cpu_percent Some -> None flip must mirror");
}

#[test]
fn a_guest_failure_text_is_cut_before_the_status_keeps_it() {
    let (_d, b) = board();
    let huge = "é".repeat(1 << 19);
    b.fail(Fault::AgentFailed, &huge);
    let kept = b.get().error.unwrap();
    assert!(kept.len() <= GUEST_TEXT_MAX && kept.len() > GUEST_TEXT_MAX - 2);
    b.set_browser(BrowserState::Failed {
        error: huge,
        why: anclav_domain::BrowserFault::default(),
    });
    assert!(matches!(
        b.get().browser,
        Some(BrowserState::Failed { ref error, .. }) if error.len() <= GUEST_TEXT_MAX
    ));
}

#[test]
fn a_stream_of_guest_progress_rewrites_the_status_file_only_at_its_pace() {
    use anclav_domain::{InstallStep, PlainName};
    let (d, b) = board();
    let file = d.path().join("status.json");
    let at = |done| InstallProgress {
        package: PlainName::try_from("node".to_owned()).unwrap(),
        step: InstallStep::Downloading { done, total: None },
    };
    b.set_install(Some(at(0)));
    std::fs::remove_file(&file).unwrap();
    let start = Instant::now();
    for done in 1..=1000 {
        b.set_install(Some(at(done)));
    }
    if start.elapsed() < PROGRESS_EVERY {
        assert!(!file.exists(), "a thousand ticks within one pace: no rewrite");
    }
    assert_eq!(
        b.get().install,
        Some(at(1000)),
        "the control socket has the latest"
    );
    b.set_install(None);
    assert!(file.exists(), "the install's end always reaches the file");
    std::fs::remove_file(&file).unwrap();
    b.set_browser(BrowserState::Stopped);
    std::fs::remove_file(&file).unwrap();
    b.set_browser(BrowserState::Stopped);
    assert!(!file.exists(), "the same browser state again changes nothing");
}

#[test]
fn a_guest_flipping_its_status_rewrites_the_file_at_a_bounded_pace_and_the_last_one_lands() {
    let (d, b) = board();
    for i in 0..1000 {
        b.fail(Fault::AgentFailed, if i % 2 == 0 { "a" } else { "b" });
    }
    let written = b.file.written.load(std::sync::atomic::Ordering::Relaxed);
    assert!(written <= 25, "{written} rewrites for 1000 changes");
    std::thread::sleep(Duration::from_millis(400));
    let on_disk: VmStatus = read_json(&d.path().join("status.json")).unwrap();
    assert_eq!(
        on_disk.error.as_deref(),
        Some("b"),
        "the latest status is written"
    );
}

#[test]
fn the_last_status_before_the_process_ends_is_on_disk_at_once() {
    let (d, b) = board();
    // A guest that spent the burst: the next status waits for its pace.
    for i in 0..100 {
        b.fail(Fault::AgentFailed, if i % 2 == 0 { "a" } else { "b" });
    }
    b.set(Phase::Stopping, |s| s.stopped_idle = true);
    b.flush();
    let on_disk: VmStatus = read_json(&d.path().join("status.json")).unwrap();
    assert_eq!(on_disk.phase, Phase::Stopping);
    assert!(on_disk.stopped_idle);
}
