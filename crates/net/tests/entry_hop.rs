//! Integration tests for fail-closed `Entry -> Exit` chaining (ADR 0029):
//! - traffic flows `client -> entry -> exit -> target`
//! - killing the entry hop fails closed with `EntryDown` and ZERO direct packets
//!   to the exit proxy or target
//! - `ExitReport` and `net.log` distinguish `entry` vs `exit` failures
//! - Unix SOCKS5 (SSH entry) works and fails closed with `EntrySshDown`
//! - incompatible `Entry + WireGuard exit` is rejected at setup.
#![allow(clippy::unwrap_used, reason = "integration test helpers")]

mod support;

use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use anclav_net::{
    Auth, Config, Entry, Exit, ExitReport, Hop, Host, Network, Proxy, Reached, Target, Why, reach_via,
};

/// Minimal relaying SOCKS5 server over TCP that counts connections and forwards
/// bytes to whatever IPv4/name:port the client asked for.
struct MockSocks5 {
    port: u16,
    hits: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl MockSocks5 {
    fn start(require_auth: Option<(&'static str, &'static str)>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        listener.set_nonblocking(true).unwrap();
        let hits = Arc::new(AtomicUsize::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let (h, s) = (Arc::clone(&hits), Arc::clone(&stop));
        let thread = std::thread::spawn(move || {
            while !s.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let _ = stream.set_nonblocking(false);
                        h.fetch_add(1, Ordering::SeqCst);
                        std::thread::spawn(move || serve_socks5(stream, require_auth));
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        Self {
            port,
            hits,
            stop,
            thread: Some(thread),
        }
    }

    fn kill(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for MockSocks5 {
    fn drop(&mut self) {
        self.kill();
    }
}

fn read_vec(r: &mut impl Read, len: usize) -> Option<Vec<u8>> {
    let mut v = vec![0u8; len];
    r.read_exact(&mut v).ok()?;
    Some(v)
}

fn serve_socks5<S: Read + Write + TryClone + Send + 'static>(
    mut client: S,
    require_auth: Option<(&'static str, &'static str)>,
) {
    let _ = serve_socks5_inner(&mut client, require_auth);
}

fn serve_socks5_inner<S: Read + Write + TryClone + Send + 'static>(
    client: &mut S,
    require_auth: Option<(&'static str, &'static str)>,
) -> Option<()> {
    let head = read_vec(client, 2)?;
    if head[0] != 5 {
        return None;
    }
    let methods = read_vec(client, usize::from(head[1]))?;
    if let Some((want_u, want_p)) = require_auth {
        if !methods.contains(&2) {
            let _ = client.write_all(&[5, 0xFF]);
            return None;
        }
        client.write_all(&[5, 2]).ok()?;
        let ah = read_vec(client, 2)?;
        let u = read_vec(client, usize::from(ah[1]))?;
        let pl = read_vec(client, 1)?;
        let p = read_vec(client, usize::from(pl[0]))?;
        let ok = u == want_u.as_bytes() && p == want_p.as_bytes();
        client.write_all(&[1, u8::from(!ok)]).ok()?;
        if !ok {
            return None;
        }
    } else {
        client.write_all(&[5, 0]).ok()?;
    }
    let req = read_vec(client, 4)?;
    let dest = match req[3] {
        1 => {
            let a = read_vec(client, 4)?;
            Ipv4Addr::new(a[0], a[1], a[2], a[3]).to_string()
        }
        3 => {
            let l = read_vec(client, 1)?;
            String::from_utf8_lossy(&read_vec(client, usize::from(l[0]))?).into_owned()
        }
        _ => return None,
    };
    let pb = read_vec(client, 2)?;
    let port = u16::from_be_bytes([pb[0], pb[1]]);
    let Ok(mut up) = TcpStream::connect((dest.as_str(), port)) else {
        let _ = client.write_all(&[5, 5, 0, 1, 0, 0, 0, 0, 0, 0]);
        return None;
    };
    client.write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0]).ok()?;
    let mut c2 = client.try_clone_stream().ok()?;
    let mut u2 = up.try_clone().ok()?;
    let t = std::thread::spawn(move || {
        let _ = std::io::copy(&mut c2, &mut u2);
    });
    let _ = std::io::copy(&mut up, client);
    let _ = t.join();
    Some(())
}

trait TryClone: Sized {
    fn try_clone_stream(&self) -> std::io::Result<Self>;
}

impl TryClone for TcpStream {
    fn try_clone_stream(&self) -> std::io::Result<Self> {
        self.try_clone()
    }
}

impl TryClone for UnixStream {
    fn try_clone_stream(&self) -> std::io::Result<Self> {
        self.try_clone()
    }
}

/// Echo target server that counts connections.
fn start_target() -> (u16, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let hits = Arc::new(AtomicUsize::new(0));
    let h = Arc::clone(&hits);
    std::thread::spawn(move || {
        while let Ok((mut s, _)) = listener.accept() {
            h.fetch_add(1, Ordering::SeqCst);
            std::thread::spawn(move || {
                let mut buf = [0u8; 64];
                if let Ok(n) = s.read(&mut buf) {
                    let _ = s.write_all(&buf[..n]);
                }
            });
        }
    });
    (port, hits)
}

#[tokio::test]
async fn traffic_flows_entry_to_exit_to_target_and_killing_entry_fails_closed() {
    let mut entry_srv = MockSocks5::start(None);
    let exit_srv = MockSocks5::start(None);
    let (target_port, target_hits) = start_target();

    let entry = Entry::socks5(Proxy::new("127.0.0.1", entry_srv.port, None).unwrap());
    let exit = Exit::Socks5(Proxy::new("127.0.0.1", exit_srv.port, None).unwrap());
    let target = Target {
        host: Host::Ip(Ipv4Addr::LOCALHOST),
        port: target_port,
    };

    // 1. Healthy chain: client -> entry -> exit -> target.
    let res = reach_via(&entry, &exit, std::slice::from_ref(&target)).await;
    assert_eq!(res, vec![Reached::Open]);
    assert!(
        entry_srv.hits.load(Ordering::SeqCst) >= 2,
        "probe + connect hit entry"
    );
    assert!(
        exit_srv.hits.load(Ordering::SeqCst) >= 2,
        "probe + connect hit exit"
    );
    assert_eq!(target_hits.load(Ordering::SeqCst), 1, "target reached via chain");

    // 2. Kill the entry hop: MUST fail closed with EntryUnreachable and ZERO direct hits to exit or target!
    entry_srv.kill();
    let exit_before = exit_srv.hits.load(Ordering::SeqCst);
    let target_before = target_hits.load(Ordering::SeqCst);

    let failed = reach_via(&entry, &exit, std::slice::from_ref(&target)).await;
    assert!(
        matches!(&failed[0], Reached::ExitDown(Why::EntryUnreachable, _)),
        "expected EntryUnreachable, got {:?}",
        failed[0]
    );
    assert_eq!(
        exit_srv.hits.load(Ordering::SeqCst),
        exit_before,
        "exit must receive ZERO direct connections when entry is down"
    );
    assert_eq!(
        target_hits.load(Ordering::SeqCst),
        target_before,
        "target must receive ZERO direct connections when entry is down"
    );
}

#[tokio::test]
async fn entry_auth_failure_and_exit_unreachable_report_distinct_hops() {
    let entry_srv = MockSocks5::start(Some(("alice", "good")));
    let closed_exit = TcpListener::bind("127.0.0.1:0").unwrap();
    let dead_exit_port = closed_exit.local_addr().unwrap().port();
    drop(closed_exit);
    let target = Target {
        host: Host::Name("example.com".into()),
        port: 443,
    };

    // Wrong entry password -> EntryLoginRefused (hop = Entry).
    let bad_entry = Entry::socks5(
        Proxy::new(
            "127.0.0.1",
            entry_srv.port,
            Some(Auth {
                user: "alice".into(),
                password: "wrong".into(),
            }),
        )
        .unwrap(),
    );
    let exit = Exit::Socks5(Proxy::new("127.0.0.1", dead_exit_port, None).unwrap());
    let res = reach_via(&bad_entry, &exit, std::slice::from_ref(&target)).await;
    assert!(
        matches!(&res[0], Reached::ExitDown(Why::EntryLoginRefused, _)),
        "got {:?}",
        res[0]
    );
    assert_eq!(Why::EntryLoginRefused.hop(), Some(Hop::Entry));

    // Good entry password, dead exit -> ProxyUnreachable (hop = Exit).
    let good_entry = Entry::socks5(
        Proxy::new(
            "127.0.0.1",
            entry_srv.port,
            Some(Auth {
                user: "alice".into(),
                password: "good".into(),
            }),
        )
        .unwrap(),
    );
    let res = reach_via(&good_entry, &exit, std::slice::from_ref(&target)).await;
    assert!(
        matches!(&res[0], Reached::ExitDown(Why::ProxyUnreachable, _)),
        "got {:?}",
        res[0]
    );
    assert_eq!(Why::ProxyUnreachable.hop(), Some(Hop::Exit));
}

#[tokio::test]
async fn unix_socks5_entry_chains_and_fails_closed_when_socket_removed() {
    let dir = tempfile::tempdir().unwrap();
    let sock_path = dir.path().join("entry-ssh.sock");
    let listener = UnixListener::bind(&sock_path).unwrap();
    listener.set_nonblocking(true).unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let s = Arc::clone(&stop);
    std::thread::spawn(move || {
        while !s.load(Ordering::Acquire) {
            match listener.accept() {
                Ok((stream, _)) => {
                    let _ = stream.set_nonblocking(false);
                    std::thread::spawn(move || serve_socks5(stream, None));
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(_) => break,
            }
        }
    });

    let exit_srv = MockSocks5::start(None);
    let (target_port, target_hits) = start_target();
    let entry = Entry::UnixSocks5 {
        socket: sock_path.clone(),
        server: Vec::new(),
    };
    let exit = Exit::Socks5(Proxy::new("127.0.0.1", exit_srv.port, None).unwrap());
    let target = Target {
        host: Host::Ip(Ipv4Addr::LOCALHOST),
        port: target_port,
    };

    let ok = reach_via(&entry, &exit, std::slice::from_ref(&target)).await;
    assert_eq!(ok, vec![Reached::Open]);
    assert_eq!(target_hits.load(Ordering::SeqCst), 1);

    // Stop SSH socket and remove it -> EntrySshDown, zero direct connections.
    stop.store(true, Ordering::Release);
    let _ = std::fs::remove_file(&sock_path);
    let exit_before = exit_srv.hits.load(Ordering::SeqCst);
    let failed = reach_via(&entry, &exit, std::slice::from_ref(&target)).await;
    assert!(
        matches!(&failed[0], Reached::ExitDown(Why::EntrySshDown, _)),
        "{:?}",
        failed[0]
    );
    assert_eq!(exit_srv.hits.load(Ordering::SeqCst), exit_before);
}

#[test]
fn network_reports_entry_hop_on_down_probe_and_rejects_wireguard_exit_with_entry() {
    let dead_port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let (_guest_end, host_end) = UnixStream::pair().unwrap();
    let log = tempfile::tempdir().unwrap();
    let cfg = Config {
        exit: Exit::Socks5(Proxy::new("127.0.0.1", 1080, None).unwrap()),
        entry: Entry::tor(dead_port, None).unwrap(),
        guest_mac: support::GUEST_MAC,
        guest: support::GUEST,
        prefix_len: 24,
        gateway: support::GATEWAY,
        dns: Ipv4Addr::new(10, 0, 2, 3),
        log: log.path().join("net.log"),
        log_keep_days: 7,
        log_rotate_bytes: anclav_net::ROTATE_AT,
        blocked: vec![],
        local: anclav_net::LocalRoutes::default(),
        echo: None,
        exit_pin: anclav_net::ExitPin::Off,
        pin_check_interval: None,
        journal: None,
    };
    let mut net = Network::new(host_end, &cfg).unwrap();
    let (tx, rx) = std::sync::mpsc::channel::<ExitReport>();
    net.on_status(move |r| {
        let _ = tx.send(r.clone());
    });
    std::thread::spawn(move || net.run());
    let report = rx.recv_timeout(Duration::from_secs(3)).unwrap();
    assert_eq!(
        (report.down, report.hop),
        (Some(Why::EntryUnreachable), Some(Hop::Entry))
    );
    assert!(report.text.starts_with("entry down:"), "{}", report.text);

    // Incompatible: Entry::tor + Exit::WireGuard must fail closed at Network::new.
    let (_g2, h2) = UnixStream::pair().unwrap();
    let keys = anclav_net::WgKeys {
        private_key: [1; 32],
        peer_public_key: [2; 32],
        preshared_key: None,
    };
    let wg = anclav_net::WgConfig::new(
        keys,
        Ipv4Addr::new(10, 66, 0, 2),
        vec![Ipv4Addr::new(10, 66, 0, 1)],
        1420,
        ("127.0.0.1".into(), 51820),
        vec![(Ipv4Addr::UNSPECIFIED, 0)],
        None,
    )
    .unwrap();
    let bad_cfg = Config {
        exit: Exit::WireGuard(Box::new(wg)),
        ..cfg
    };
    assert!(Network::new(h2, &bad_cfg).is_err());
}
