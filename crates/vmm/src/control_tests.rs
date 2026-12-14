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
        host_build_projects: None,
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
