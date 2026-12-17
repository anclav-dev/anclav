#![allow(clippy::panic, reason = "a test fails by panicking")]

use super::*;
use std::io::Read;

#[test]
fn status_and_stop_without_an_agent_use_the_power_key() {
    let dir = tempfile::tempdir().unwrap();
    let board = Arc::new(StatusBoard::new(dir.path().join("status.json")));
    let idle = Arc::new(Idle::new(anclav_vmm_protocol::IdlePolicy::default()));
    let ports = crate::port_forward::PortManager::new(dir.path().join("ports.sock"), Arc::clone(&board), &[]);
    let machine = Machine {
        run_dir: dir.path().to_owned(),
        projects: Projects::new(
            dir.path().to_owned(),
            dir.path().to_owned(),
            vec![],
            Arc::clone(&board),
            Arc::clone(&idle),
        ),
        board,
        link: Arc::new(AgentLink::default()),
        net: NetAsks::default(),
        idle,
        routes: anclav_net::LocalRoutes::default(),
        book: Arc::new(crate::activity::Book::open(
            dir.path().join("activity.json"),
            jiff::tz::TimeZone::UTC,
        )),
        journal: Arc::new(crate::journal::Journal::new(dir.path(), false, &[])),
        host_build: None,
        ports,
    };
    let key_path = dir.path().join("power-key");
    let key = File::create(&key_path).unwrap();
    let (host, client) = UnixStream::pair().unwrap();
    std::thread::scope(|s| {
        s.spawn(|| handle(&host, &machine, Some(&key)));
        let mut r = BufReader::new(client.try_clone().unwrap());
        let mut w = &client;
        send(&mut w, &ControlRequest::Status).unwrap();
        let ControlResponse::Status { status } = recv(&mut r).unwrap() else {
            panic!("no status");
        };
        assert_eq!(status.phase, Phase::Booting);
        send(&mut w, &ControlRequest::CheckExit).unwrap();
        let ControlResponse::Status { status } = recv(&mut r).unwrap() else {
            panic!("no status after a check without a network");
        };
        assert_eq!(status.network, None);
        let policy = anclav_vmm_protocol::IdlePolicy {
            reclaim_after_ms: None,
            stop_after_ms: Some(60_000),
            keep_awake: false,
            browser_sleep_after_ms: None,
        };
        send(&mut w, &ControlRequest::Idle { policy }).unwrap();
        assert!(matches!(recv(&mut r).unwrap(), ControlResponse::Status { .. }));
        send(&mut w, &ControlRequest::Stop).unwrap();
        let ControlResponse::Status { status } = recv(&mut r).unwrap() else {
            panic!("no status");
        };
        assert_eq!(status.phase, Phase::Stopping);
        assert!(!status.stopped_idle, "the person stopped it");
        client.shutdown(std::net::Shutdown::Both).unwrap();
    });
    let mut pressed = Vec::new();
    File::open(&key_path).unwrap().read_to_end(&mut pressed).unwrap();
    assert_eq!(pressed, 1u64.to_ne_bytes());
}

#[test]
fn touch_activity_and_snooze_update_idle_status_and_clamp_duration() {
    use anclav_domain::IdleState;
    let dir = tempfile::tempdir().unwrap();
    let board = Arc::new(StatusBoard::new(dir.path().join("status.json")));
    let idle = Arc::new(Idle::new(anclav_vmm_protocol::IdlePolicy {
        reclaim_after_ms: None,
        stop_after_ms: Some(300_000),
        keep_awake: false,
        browser_sleep_after_ms: None,
    }));
    idle.ready();
    let ports = crate::port_forward::PortManager::new(dir.path().join("ports.sock"), Arc::clone(&board), &[]);
    let machine = Machine {
        run_dir: dir.path().to_owned(),
        projects: Projects::new(
            dir.path().to_owned(),
            dir.path().to_owned(),
            vec![],
            Arc::clone(&board),
            Arc::clone(&idle),
        ),
        board,
        link: Arc::new(AgentLink::default()),
        net: NetAsks::default(),
        idle: Arc::clone(&idle),
        routes: anclav_net::LocalRoutes::default(),
        book: Arc::new(crate::activity::Book::open(
            dir.path().join("activity.json"),
            jiff::tz::TimeZone::UTC,
        )),
        journal: Arc::new(crate::journal::Journal::new(dir.path(), false, &[])),
        host_build: None,
        ports,
    };
    let (host, client) = UnixStream::pair().unwrap();
    std::thread::scope(|s| {
        s.spawn(|| handle(&host, &machine, None));
        let mut r = BufReader::new(client.try_clone().unwrap());
        let mut w = &client;

        send(
            &mut w,
            &ControlRequest::TouchActivity {
                reason: IdleReason::Terminal,
            },
        )
        .unwrap();
        assert_eq!(recv::<ControlResponse>(&mut r).unwrap(), ControlResponse::Ok);
        let after_touch = idle.status().unwrap();
        assert_eq!(after_touch.state, IdleState::Active);
        assert_eq!(after_touch.last_reason, Some(IdleReason::Terminal));

        send(&mut w, &ControlRequest::BrowserViewer { active: true }).unwrap();
        assert_eq!(recv::<ControlResponse>(&mut r).unwrap(), ControlResponse::Ok);
        assert_eq!(idle.status().unwrap().last_reason, Some(IdleReason::Browser));
        send(&mut w, &ControlRequest::BrowserViewer { active: false }).unwrap();
        assert_eq!(recv::<ControlResponse>(&mut r).unwrap(), ControlResponse::Ok);

        // Out-of-range snooze (100 days) is clamped to 24h (86_400s).
        send(
            &mut w,
            &ControlRequest::Snooze {
                duration_ms: u64::MAX,
            },
        )
        .unwrap();
        let ControlResponse::Status { status } = recv(&mut r).unwrap() else {
            panic!("expected status after snooze");
        };
        let snoozed = status.idle.unwrap();
        assert_eq!(snoozed.state, IdleState::Idle);
        assert_eq!(snoozed.last_reason, Some(IdleReason::Snooze));
        let now_s = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let stop_at = snoozed.stop_at_s.unwrap();
        assert!(
            (now_s + 86_390..=now_s + 86_410).contains(&stop_at),
            "snooze must clamp to 24h: stop_at={stop_at}, now={now_s}"
        );
        client.shutdown(std::net::Shutdown::Both).unwrap();
    });
}
