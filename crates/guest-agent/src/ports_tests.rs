use std::io::{Read, Write};
use std::net::{Ipv4Addr, Shutdown, TcpListener};
use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::sync::atomic::AtomicUsize;
use std::time::Duration;

use anclav_domain::{GuestPort, is_reserved_port};
use anclav_guest_protocol::{read_connect_ack, write_target_port};

use crate::ports::{ConnGuard, MAX_FORWARD_CONNS, PeerStream, connect_loopback, serve_one_stream};
use crate::ports_scan::{PortScanner, parse_proc_tcp, parse_proc_tcp6, ports_now, scan_proc};

impl PeerStream for UnixStream {
    fn clone_stream(&self) -> std::io::Result<Self> {
        self.try_clone()
    }

    fn shutdown_write(&self) {
        let _ = self.shutdown(Shutdown::Write);
    }

    fn shutdown_both(&self) {
        let _ = self.shutdown(Shutdown::Both);
    }

    fn set_header_timeout(&self, timeout: Option<Duration>) {
        let _ = self.set_read_timeout(timeout);
        let _ = self.set_write_timeout(timeout);
    }
}

#[test]
fn parses_ipv4_listening_user_ports_and_filters_system_and_non_listen() {
    let table = "\
  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode
   0: 0100007F:1435 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 10001 1
   1: 00000000:0BB8 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 10002 1
   2: 0100007F:0016 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 10003 1
   3: 0100007F:08AE 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 10004 1
   4: 0100007F:170C 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 10005 1
   5: 0100007F:1F40 00000000:0000 01 00000000:00000000 00:00000000 00000000  1000        0 10006 1
   6: 0100007F:1F90 00000000:0000 0A 00000000:00000000 00:00000000 00000000     0        0 10007 1
   7: 0F02000A:1F91 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 10008 1
   8: 0100007F:1F92 00000000:0000 0A 00000000:00000000 00:00000000 00000000 65534        0 10009 1
";
    let parsed = parse_proc_tcp(table);
    let ports: Vec<(u16, u64)> = parsed.iter().map(|s| (s.port, s.inode)).collect();
    assert_eq!(ports, vec![(5173, 10001), (3000, 10002)]);
}

#[test]
fn parses_ipv6_loopback_wildcard_and_mapped_v4_sockets() {
    let table = "\
  sl  local_address                         remote_address                        st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode
   0: 00000000000000000000000001000000:1435 00000000000000000000000000000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 20001 1
   1: 00000000000000000000000000000000:1F40 00000000000000000000000000000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 20002 1
   2: 0000000000000000FFFF00000100007F:0BB8 00000000000000000000000000000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 20003 1
   3: 00000000000000000000000001000000:1716 00000000000000000000000000000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 20004 1
";
    let parsed = parse_proc_tcp6(table);
    let ports: Vec<(u16, u64)> = parsed.iter().map(|s| (s.port, s.inode)).collect();
    // 0x1716 = 5910 (reserved VNC range) is excluded.
    assert_eq!(ports, vec![(5173, 20001), (8000, 20002), (3000, 20003)]);
    assert!(is_reserved_port(22));
    assert!(is_reserved_port(2222));
    assert!(is_reserved_port(5900));
    assert!(is_reserved_port(5910));
    assert!(!is_reserved_port(5911));
}

#[test]
fn scans_proc_fixture_resolving_process_names_and_deduplicating_dual_stack() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("net")).unwrap();
    std::fs::write(
        root.join("net/tcp"),
        "  sl local rem st tx tr ret uid timeout inode\n\
           0: 0100007F:0BB8 00000000:0000 0A 0:0 0:0 0 1000 0 55555 1\n\
           1: 0100007F:1435 00000000:0000 0A 0:0 0:0 0 1000 0 66666 1\n",
    )
    .unwrap();
    std::fs::write(
        root.join("net/tcp6"),
        "  sl local rem st tx tr ret uid timeout inode\n\
           0: 00000000000000000000000001000000:0BB8 00000000000000000000000000000000:0000 0A 0:0 0:0 0 1000 0 77777 1\n",
    )
    .unwrap();

    let pid_dir = root.join("4242");
    std::fs::create_dir_all(pid_dir.join("fd")).unwrap();
    std::fs::write(pid_dir.join("comm"), "node\n").unwrap();
    std::os::unix::fs::symlink("socket:[55555]", pid_dir.join("fd/7")).unwrap();

    let pid_dir2 = root.join("5151");
    std::fs::create_dir_all(pid_dir2.join("fd")).unwrap();
    std::fs::write(pid_dir2.join("comm"), "vite-dev\n").unwrap();
    std::os::unix::fs::symlink("socket:[66666]", pid_dir2.join("fd/9")).unwrap();

    let ports = scan_proc(root);
    assert_eq!(
        ports,
        vec![
            GuestPort::new(3000, "node").unwrap(),
            GuestPort::new(5173, "vite-dev").unwrap(),
        ]
    );

    // Scanned again with nothing new listening: no process's files are walked
    // (here they are gone, yet the names stay).
    let mut scanner = PortScanner::default();
    let first = scanner.scan(root);
    std::fs::remove_dir_all(&pid_dir).unwrap();
    std::fs::remove_dir_all(&pid_dir2).unwrap();
    assert_eq!(scanner.scan(root), first);
    assert_eq!(ports_now(root).len(), 2, "the ports alone, without a walk");
}

#[test]
fn loopback_splice_forwards_bytes_and_propagates_half_close() {
    let server = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let target_port = server.local_addr().unwrap().port();
    let echo = std::thread::spawn(move || {
        let (mut sock, _) = server.accept().unwrap();
        let mut req = Vec::new();
        sock.read_to_end(&mut req).unwrap();
        assert_eq!(req, b"GET / HTTP/1.1\r\n\r\n");
        sock.write_all(b"HTTP/1.1 200 OK\r\n\r\nhello").unwrap();
    });

    let (mut host_side, guest_side) = UnixStream::pair().unwrap();
    let relay = std::thread::spawn(move || {
        serve_one_stream(guest_side, |p| p == target_port, connect_loopback);
    });

    write_target_port(&mut host_side, target_port).unwrap();
    assert!(read_connect_ack(&mut host_side).unwrap());
    host_side.write_all(b"GET / HTTP/1.1\r\n\r\n").unwrap();
    host_side.shutdown(Shutdown::Write).unwrap();

    let mut resp = Vec::new();
    host_side.read_to_end(&mut resp).unwrap();
    assert_eq!(resp, b"HTTP/1.1 200 OK\r\n\r\nhello");
    relay.join().unwrap();
    echo.join().unwrap();
}

#[test]
fn reserved_or_unlisted_ports_receive_refused_ack() {
    assert_eq!(crate::ports::CONNECT_TIMEOUT, Duration::from_secs(2));
    for port in [0u16, 22, 80, 443, 1023, 2222, 2375, 2376, 5900, 9222, 9999] {
        let (mut host_side, guest_side) = UnixStream::pair().unwrap();
        let relay = std::thread::spawn(move || {
            serve_one_stream(guest_side, |p| p == 5173, connect_loopback);
        });
        write_target_port(&mut host_side, port).unwrap();
        assert!(
            !read_connect_ack(&mut host_side).unwrap(),
            "port {port} must be refused"
        );
        relay.join().unwrap();
    }
}

#[test]
fn peer_disconnect_shuts_down_half_open_target_and_releases_splice() {
    let server = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let target_port = server.local_addr().unwrap().port();
    let server_thread = std::thread::spawn(move || {
        let (mut sock, _) = server.accept().unwrap();
        // Keep writing chunks after host peer vanishes; splice must shut target down cleanly.
        for _ in 0..64 {
            if sock.write_all(&[b'x'; 4096]).is_err() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    });

    let (mut host_side, guest_side) = UnixStream::pair().unwrap();
    let relay = std::thread::spawn(move || {
        serve_one_stream(guest_side, |p| p == target_port, connect_loopback);
    });

    write_target_port(&mut host_side, target_port).unwrap();
    assert!(read_connect_ack(&mut host_side).unwrap());
    // Drop host peer abruptly without reading.
    drop(host_side);

    relay.join().unwrap();
    server_thread.join().unwrap();
}

#[test]
fn connection_guard_caps_concurrency_and_releases_on_drop() {
    let active = Arc::new(AtomicUsize::new(0));
    let mut guards = Vec::new();
    for _ in 0..MAX_FORWARD_CONNS {
        guards.push(ConnGuard::acquire(&active, MAX_FORWARD_CONNS).unwrap());
    }
    assert!(ConnGuard::acquire(&active, MAX_FORWARD_CONNS).is_none());
    guards.pop();
    assert!(ConnGuard::acquire(&active, MAX_FORWARD_CONNS).is_some());
}
