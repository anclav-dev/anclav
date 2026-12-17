use std::io::{Read, Write};
use std::net::{Ipv4Addr, Shutdown, TcpListener, TcpStream};
use std::os::unix::net::UnixListener;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anclav_domain::{GuestPort, PINNED_PORTS_MAX, PortStatus};
use anclav_guest_protocol::{read_target_port, write_connect_ack};
use anclav_vmm_protocol::{VmStatus, read_json};

use crate::port_forward::PortManager;
use crate::status::StatusBoard;

#[test]
fn open_binds_loopback_falls_back_when_busy_and_survives_dev_server_restart() {
    let dir = tempfile::tempdir().unwrap();
    let status_file = dir.path().join("status.json");
    let board = Arc::new(StatusBoard::new(status_file.clone()));
    let mgr = PortManager::new(dir.path().join("ports.sock"), Arc::clone(&board), &[]);

    // Grab an ephemeral port and keep it busy so PortManager must fall back to 127.0.0.1:0.
    let busy = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let busy_port = busy.local_addr().unwrap().port();

    mgr.update_detected(vec![GuestPort::new(busy_port, "node").unwrap()]);
    assert_eq!(
        board.get().ports,
        vec![PortStatus {
            guest_port: busy_port,
            process: "node".into(),
            host_port: None,
            pinned: false,
            listening: true,
        }]
    );

    let host_port = mgr.open(busy_port).unwrap();
    assert_ne!(host_port, busy_port, "must fall back to a free ephemeral port");
    assert_eq!(board.get().ports[0].host_port, Some(host_port));
    // Re-opening is idempotent and returns the same bound host port.
    assert_eq!(mgr.open(busy_port).unwrap(), host_port);

    // Status mirrored to disk includes the live forwarded port.
    let on_disk: VmStatus = read_json(&status_file).unwrap();
    assert_eq!(on_disk.ports[0].host_port, Some(host_port));
    assert!(on_disk.ports[0].listening);

    // When the guest dev server restarts (briefly disappears from detected ports),
    // the host forward stays bound to the exact same host_port with listening=false.
    mgr.update_detected(vec![]);
    assert_eq!(
        board.get().ports,
        vec![PortStatus {
            guest_port: busy_port,
            process: "node".into(),
            host_port: Some(host_port),
            pinned: false,
            listening: false,
        }]
    );
    assert!(
        TcpListener::bind((Ipv4Addr::LOCALHOST, host_port)).is_err(),
        "host port must stay bound while waiting for guest server to restart"
    );

    // When the guest dev server comes back, the same host_port seamlessly flips back to listening.
    mgr.update_detected(vec![GuestPort::new(busy_port, "vite").unwrap()]);
    assert_eq!(
        board.get().ports,
        vec![PortStatus {
            guest_port: busy_port,
            process: "vite".into(),
            host_port: Some(host_port),
            pinned: false,
            listening: true,
        }]
    );

    // Explicit close releases the host port and removes the forward.
    mgr.close(busy_port);
    assert_eq!(board.get().ports[0].host_port, None);
    assert!(
        TcpListener::bind((Ipv4Addr::LOCALHOST, host_port)).is_ok(),
        "host port should be released once explicitly closed"
    );
}

#[test]
fn pinned_ports_auto_forward_on_detect_and_live_pin_update() {
    let dir = tempfile::tempdir().unwrap();
    let board = Arc::new(StatusBoard::new(dir.path().join("status.json")));
    let p1 = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let p2 = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .unwrap()
        .local_addr()
        .unwrap()
        .port();

    let mgr = PortManager::new(dir.path().join("ports.sock"), Arc::clone(&board), &[p1]);
    mgr.update_detected(vec![
        GuestPort::new(p1, "vite").unwrap(),
        GuestPort::new(p2, "python3").unwrap(),
    ]);

    let status = board.get().ports;
    let first = status.iter().find(|s| s.guest_port == p1).unwrap();
    let second = status.iter().find(|s| s.guest_port == p2).unwrap();
    assert!(first.pinned);
    assert!(first.listening);
    assert!(first.host_port.is_some(), "pinned port must auto-forward");
    assert!(!second.pinned);
    assert!(second.listening);
    assert!(second.host_port.is_none(), "unpinned port stays unforwarded");

    // Live pin update auto-forwards already-detected p2 immediately.
    mgr.set_pinned(vec![p1, p2]);
    let after = board.get().ports;
    let second_after = after.iter().find(|s| s.guest_port == p2).unwrap();
    assert!(second_after.pinned);
    assert!(second_after.host_port.is_some());

    mgr.close_all();
    assert!(board.get().ports.is_empty());
}

#[test]
fn full_tcp_splice_round_trip_over_unix_ports_socket() {
    let dir = tempfile::tempdir().unwrap();
    let ports_sock = dir.path().join("ports.sock");
    let unix_listener = UnixListener::bind(&ports_sock).unwrap();

    let board = Arc::new(StatusBoard::new(dir.path().join("status.json")));
    let mgr = PortManager::new(ports_sock, Arc::clone(&board), &[]);
    let guest_port = 5173;
    mgr.update_detected(vec![GuestPort::new(guest_port, "vite").unwrap()]);
    let host_port = mgr.open(guest_port).unwrap();

    let guest_thread = std::thread::spawn(move || {
        let (mut stream, _) = unix_listener.accept().unwrap();
        let asked = read_target_port(&mut stream).unwrap();
        assert_eq!(asked, guest_port);
        write_connect_ack(&mut stream, true).unwrap();
        let mut req = Vec::new();
        stream.read_to_end(&mut req).unwrap();
        assert_eq!(req, b"ping-from-host");
        stream.write_all(b"pong-from-guest").unwrap();
        let _ = stream.shutdown(Shutdown::Write);
    });

    let mut client = TcpStream::connect((Ipv4Addr::LOCALHOST, host_port)).unwrap();
    client.write_all(b"ping-from-host").unwrap();
    client.shutdown(Shutdown::Write).unwrap();
    let mut reply = Vec::new();
    client.read_to_end(&mut reply).unwrap();
    assert_eq!(reply, b"pong-from-guest");

    guest_thread.join().unwrap();
    let expected = u64::try_from(b"ping-from-host".len() + b"pong-from-guest".len()).unwrap();
    assert_eq!(
        mgr.live_bytes().load(std::sync::atomic::Ordering::Relaxed),
        expected,
        "port forward byte counter must count both directions"
    );
    mgr.close(guest_port);
    assert_eq!(board.get().ports[0].host_port, None);
}

#[test]
fn closing_forward_terminates_active_keepalive_splice_and_frees_slot() {
    let dir = tempfile::tempdir().unwrap();
    let ports_sock = dir.path().join("ports.sock");
    let unix_listener = UnixListener::bind(&ports_sock).unwrap();

    let board = Arc::new(StatusBoard::new(dir.path().join("status.json")));
    let mgr = PortManager::new(ports_sock, Arc::clone(&board), &[]);
    let guest_port = 4173;
    mgr.update_detected(vec![GuestPort::new(guest_port, "node").unwrap()]);
    let host_port = mgr.open(guest_port).unwrap();

    // Guest side keeps the stream open (simulating an idle WebSocket / HTTP keep-alive)
    // and waits for EOF once the host closes the forward.
    let guest_thread = std::thread::spawn(move || {
        let (mut stream, _) = unix_listener.accept().unwrap();
        assert_eq!(read_target_port(&mut stream).unwrap(), guest_port);
        write_connect_ack(&mut stream, true).unwrap();
        let mut hello = [0u8; 4];
        stream.read_exact(&mut hello).unwrap();
        assert_eq!(&hello, b"ping");
        stream.write_all(b"pong").unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        let mut drain = [0u8; 16];
        let n = stream.read(&mut drain).unwrap_or(0);
        assert_eq!(n, 0, "guest side should see EOF immediately on PortClose");
    });

    let mut client = TcpStream::connect((Ipv4Addr::LOCALHOST, host_port)).unwrap();
    client.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
    client.write_all(b"ping").unwrap();
    let mut pong = [0u8; 4];
    client.read_exact(&mut pong).unwrap();
    assert_eq!(&pong, b"pong");
    assert_eq!(mgr.active_conns_count(), 1);

    // Closing the forward while the keep-alive stream is idle must terminate it promptly.
    mgr.close(guest_port);

    let mut eof_buf = [0u8; 16];
    let n = client.read(&mut eof_buf).unwrap_or(0);
    assert_eq!(n, 0, "host client should see EOF immediately on PortClose");
    guest_thread.join().unwrap();

    let deadline = Instant::now() + Duration::from_secs(2);
    while mgr.active_conns_count() > 0 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(
        mgr.active_conns_count(),
        0,
        "active connection slot must be released after close"
    );
}

#[test]
fn reserved_and_unlisted_ports_are_rejected_and_pinned_is_capped() {
    let dir = tempfile::tempdir().unwrap();
    let board = Arc::new(StatusBoard::new(dir.path().join("status.json")));
    let many: Vec<u16> = (4000..4000 + u16::try_from(PINNED_PORTS_MAX + 10).unwrap()).collect();
    let mgr = PortManager::new(dir.path().join("ports.sock"), Arc::clone(&board), &many);

    // Reserved ports reported by a compromised/buggy guest are dropped.
    mgr.update_detected(vec![
        GuestPort {
            port: 22,
            process: "sshd".into(),
        },
        GuestPort {
            port: 2222,
            process: "sshd".into(),
        },
        GuestPort {
            port: 5900,
            process: "Xvnc".into(),
        },
        GuestPort::new(4000 + u16::try_from(PINNED_PORTS_MAX + 5).unwrap(), "extra").unwrap(),
    ]);
    let status = board.get().ports;
    assert_eq!(status.len(), 1);
    assert!(
        !status[0].pinned,
        "ports beyond PINNED_PORTS_MAX cap must not be pinned"
    );

    for bad in [0u16, 22, 2222, 5900, 5910, 3000] {
        assert!(mgr.open(bad).is_err(), "port {bad} must fail to open");
    }
}

#[test]
fn close_while_waiting_releases_port_and_pinned_reopens_on_next_detect() {
    let dir = tempfile::tempdir().unwrap();
    let board = Arc::new(StatusBoard::new(dir.path().join("status.json")));
    let p = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let mgr = PortManager::new(dir.path().join("ports.sock"), Arc::clone(&board), &[p]);

    mgr.update_detected(vec![GuestPort::new(p, "vite").unwrap()]);
    let first_host = board.get().ports[0].host_port.unwrap();
    mgr.update_detected(vec![]);
    assert_eq!(board.get().ports[0].host_port, Some(first_host));
    assert!(!board.get().ports[0].listening);

    mgr.close(p);
    assert!(board.get().ports.is_empty());
    assert!(TcpListener::bind((Ipv4Addr::LOCALHOST, first_host)).is_ok());

    // Next time the guest server starts, the pinned port auto-forwards again.
    mgr.update_detected(vec![GuestPort::new(p, "vite").unwrap()]);
    assert!(board.get().ports[0].listening);
    assert!(board.get().ports[0].host_port.is_some());

    mgr.update_detected(vec![]);
    mgr.close_all();
    assert!(board.get().ports.is_empty());
}

#[test]
fn open_rejects_beyond_max_active_forwards_cap() {
    let dir = tempfile::tempdir().unwrap();
    let board = Arc::new(StatusBoard::new(dir.path().join("status.json")));
    let mgr = PortManager::new(dir.path().join("ports.sock"), Arc::clone(&board), &[]);
    let cap = anclav_domain::GUEST_PORTS_MAX;
    let ports: Vec<GuestPort> = (0..cap)
        .map(|i| GuestPort::new(40_000 + u16::try_from(i).unwrap(), "node").unwrap())
        .collect();
    mgr.update_detected(ports);
    for i in 0..cap {
        let gp = 40_000 + u16::try_from(i).unwrap();
        assert!(mgr.open(gp).is_ok(), "opening port {gp} within cap must succeed");
    }
    let extra = 40_000 + u16::try_from(cap).unwrap();
    mgr.update_detected(vec![GuestPort::new(extra, "node").unwrap()]);
    assert!(
        mgr.open(extra).is_err(),
        "opening beyond MAX_ACTIVE_FORWARDS must be refused"
    );
    mgr.close_all();
}

/// Whether `listener` (non-blocking) accepts a connection within a second.
fn accepts(listener: &TcpListener) -> bool {
    let until = Instant::now() + Duration::from_secs(1);
    while Instant::now() < until {
        if listener.accept().is_ok() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    false
}

#[test]
fn a_forward_never_takes_localhost_from_a_service_the_mac_runs_on_every_address() {
    for wildcard in ["0.0.0.0:0", "[::]:0"] {
        let dir = tempfile::tempdir().unwrap();
        let board = Arc::new(StatusBoard::new(dir.path().join("status.json")));
        let mgr = PortManager::new(dir.path().join("ports.sock"), Arc::clone(&board), &[]);
        // The Mac's own service, listening on every address (as Node or Postgres do).
        let service = TcpListener::bind(wildcard).unwrap();
        service.set_nonblocking(true).unwrap();
        let port = service.local_addr().unwrap().port();

        mgr.update_detected(vec![GuestPort::new(port, "node").unwrap()]);
        let host_port = mgr.open(port).unwrap();
        assert_ne!(host_port, port, "{wildcard}: the forward must take another port");
        let _client = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        assert!(
            accepts(&service),
            "{wildcard}: localhost still reaches the Mac's service"
        );
        mgr.close_all();
    }
}

#[test]
fn a_mac_service_started_after_a_forward_cannot_bind_beside_it_unseen() {
    let dir = tempfile::tempdir().unwrap();
    let board = Arc::new(StatusBoard::new(dir.path().join("status.json")));
    let mgr = PortManager::new(dir.path().join("ports.sock"), Arc::clone(&board), &[]);
    let probe = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = probe.local_addr().unwrap().port();
    drop(probe);
    mgr.update_detected(vec![GuestPort::new(port, "node").unwrap()]);
    let host_port = mgr.open(port).unwrap();
    // As most servers start: every address, with SO_REUSEADDR (std sets it).
    assert!(
        TcpListener::bind(("0.0.0.0", host_port)).is_err(),
        "IPv4 wildcard"
    );
    assert!(
        TcpListener::bind(("::", host_port)).is_err(),
        "dual-stack wildcard"
    );
    mgr.close_all();
    assert!(
        TcpListener::bind(("0.0.0.0", host_port)).is_ok(),
        "released with the forward"
    );
}
