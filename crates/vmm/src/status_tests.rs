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
    let running = BrowserState::Running { opened: 0, run: 1 };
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
