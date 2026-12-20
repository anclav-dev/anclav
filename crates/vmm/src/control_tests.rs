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
        routes: RouteTable::default(),
        book: Arc::new(crate::activity::Book::open(
            dir.path().join("activity.json"),
            jiff::tz::TimeZone::UTC,
        )),
        journal: Arc::new(crate::journal::Journal::new(dir.path(), false, &[])),
        host_build: None,
        host_build_relay: None,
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
        routes: RouteTable::default(),
        book: Arc::new(crate::activity::Book::open(
            dir.path().join("activity.json"),
            jiff::tz::TimeZone::UTC,
        )),
        journal: Arc::new(crate::journal::Journal::new(dir.path(), false, &[])),
        host_build: None,
        host_build_relay: None,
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

fn disconnected_machine(dir: &std::path::Path) -> Machine {
    let board = Arc::new(StatusBoard::new(dir.join("status.json")));
    let idle = Arc::new(Idle::new(anclav_vmm_protocol::IdlePolicy::default()));
    let ports = crate::port_forward::PortManager::new(dir.join("ports.sock"), Arc::clone(&board), &[]);
    Machine {
        run_dir: dir.to_owned(),
        projects: Projects::new(
            dir.to_owned(),
            dir.to_owned(),
            vec![],
            Arc::clone(&board),
            Arc::clone(&idle),
        ),
        board,
        link: Arc::new(AgentLink::default()),
        net: NetAsks::default(),
        idle,
        routes: RouteTable::default(),
        book: Arc::new(crate::activity::Book::open(
            dir.join("activity.json"),
            jiff::tz::TimeZone::UTC,
        )),
        journal: Arc::new(crate::journal::Journal::new(dir, false, &[])),
        host_build: None,
        host_build_relay: None,
        ports,
    }
}

fn make_test_machine(
    dir: &std::path::Path,
    host_build: Option<crate::host_build::Live>,
    host_build_relay: Option<Arc<std::sync::atomic::AtomicU64>>,
) -> (Machine, UnixStream) {
    let mut machine = disconnected_machine(dir);
    let (guest_host, guest_agent) = UnixStream::pair().unwrap();
    machine.link.connected_for_test(guest_host);
    machine.host_build = host_build;
    machine.host_build_relay = host_build_relay;
    (machine, guest_agent)
}

#[test]
fn computer_tools_control_requests_update_live_state_and_push_to_guest() {
    use std::collections::BTreeMap;
    use std::path::PathBuf;

    use anclav_domain::{Answer, Grant, HostBuildMode};
    use anclav_vmm_protocol::{EnabledToolSpec, HostBuildSpec};

    let dir = tempfile::tempdir().unwrap();
    let spec = HostBuildSpec {
        enabled: true,
        mode: HostBuildMode::Restricted,
        profile_id: "p1".into(),
        enabled_tools: vec![],
        read_roots: vec![],
        permissions_path: dir.path().join("permissions.json"),
        projects: BTreeMap::new(),
        trust_store_path: dir.path().join("trust.json"),
        anclav_home: dir.path().to_path_buf(),
        scratch_root: dir.path().join("scratch"),
        host_home: dir.path().to_path_buf(),
        host_username: "user".into(),
        host_hostname: "host".into(),
        extra_readonly_roots: vec![],
        developer_dir: None,
        cargo_home_readonly: None,
        rustup_home_readonly: None,
        tool_search_path: None,
        tool_dirs: vec![],
    };
    let (machine, guest_agent) =
        make_test_machine(dir.path(), Some(crate::host_build::Live::new(&spec)), None);
    let (host, client) = UnixStream::pair().unwrap();
    std::thread::scope(|s| {
        s.spawn(|| handle(&host, &machine, None));
        let mut r = BufReader::new(client.try_clone().unwrap());
        let mut w = &client;
        let mut guest_r = BufReader::new(guest_agent);

        send(
            &mut w,
            &ControlRequest::ComputerTools {
                enabled_tools: vec![EnabledToolSpec {
                    id: "rust/cargo".into(),
                    name: "cargo".into(),
                    program_path: PathBuf::from("/usr/bin/cargo"),
                }],
                read_roots: vec![PathBuf::from("/opt/sdk")],
            },
        )
        .unwrap();
        assert_eq!(recv::<ControlResponse>(&mut r).unwrap(), ControlResponse::Ok);
        assert_eq!(
            recv::<HostMessage>(&mut guest_r).unwrap(),
            HostMessage::ComputerTools {
                tools: vec!["cargo".into()]
            }
        );

        send(
            &mut w,
            &ControlRequest::ToolGrant {
                tool_id: "rust/cargo".into(),
                grant: Grant::Session,
            },
        )
        .unwrap();
        assert_eq!(recv::<ControlResponse>(&mut r).unwrap(), ControlResponse::Ok);

        send(&mut w, &ControlRequest::ToolAsks).unwrap();
        assert_eq!(
            recv::<ControlResponse>(&mut r).unwrap(),
            ControlResponse::ToolAsks { asks: vec![] }
        );

        send(
            &mut w,
            &ControlRequest::AnswerToolAsk {
                ask_id: "missing".into(),
                answer: Answer::Deny,
            },
        )
        .unwrap();
        assert_eq!(recv::<ControlResponse>(&mut r).unwrap(), ControlResponse::Ok);

        send(&mut w, &ControlRequest::DrainToolRuns).unwrap();
        assert_eq!(
            recv::<ControlResponse>(&mut r).unwrap(),
            ControlResponse::ToolRuns { runs: vec![] }
        );
        client.shutdown(std::net::Shutdown::Both).unwrap();
    });
}

#[test]
fn computer_tools_in_relay_mode_pushes_plain_names_with_monotonic_generation() {
    use std::path::PathBuf;
    use std::sync::atomic::AtomicU64;

    use anclav_vmm_protocol::EnabledToolSpec;

    let dir = tempfile::tempdir().unwrap();
    let (machine, guest_agent) = make_test_machine(dir.path(), None, Some(Arc::new(AtomicU64::new(0))));
    let (host, client) = UnixStream::pair().unwrap();
    std::thread::scope(|s| {
        s.spawn(|| handle(&host, &machine, None));
        let mut r = BufReader::new(client.try_clone().unwrap());
        let mut w = &client;
        let mut guest_r = BufReader::new(guest_agent);

        for name in ["cargo", "swift"] {
            send(
                &mut w,
                &ControlRequest::ComputerTools {
                    enabled_tools: vec![EnabledToolSpec {
                        id: format!("tool/{name}"),
                        name: name.into(),
                        program_path: PathBuf::from(format!("/usr/bin/{name}")),
                    }],
                    read_roots: vec![],
                },
            )
            .unwrap();
            assert_eq!(recv::<ControlResponse>(&mut r).unwrap(), ControlResponse::Ok);
            assert_eq!(
                recv::<HostMessage>(&mut guest_r).unwrap(),
                HostMessage::ComputerTools {
                    tools: vec![name.into()]
                }
            );
        }
        client.shutdown(std::net::Shutdown::Both).unwrap();
    });
}

#[test]
fn stop_retry_preserves_origin_stopped_idle() {
    // 1. Manual stop fails transiently -> idle_loop retry preserves stopped_idle = false.
    let dir = tempfile::tempdir().unwrap();
    let m = disconnected_machine(dir.path());
    m.idle.ready();
    assert!(stop_machine(&m, None, false).is_err());
    let key = Arc::new(File::create(dir.path().join("power-key")).unwrap());
    let unused = Unused {
        machine: m.clone(),
        shutdown: Some(key),
    };
    assert!(m.idle.step(&unused));
    let st = m.board.get();
    assert_eq!((st.phase, st.stopped_idle), (Phase::Stopping, false));

    // 2. Idle stop fails transiently -> idle_loop or manual retry preserves stopped_idle = true.
    for retry_via_idle in [true, false] {
        let dir = tempfile::tempdir().unwrap();
        let m = disconnected_machine(dir.path());
        m.idle.ready();
        assert!(stop_machine(&m, None, true).is_err());
        let key = File::create(dir.path().join("power-key")).unwrap();
        if retry_via_idle {
            let unused = Unused {
                machine: m.clone(),
                shutdown: Some(Arc::new(key)),
            };
            assert!(m.idle.step(&unused));
        } else {
            assert!(stop_machine(&m, Some(&key), false).is_ok());
        }
        let st = m.board.get();
        assert_eq!((st.phase, st.stopped_idle), (Phase::Stopping, true));
    }
}
