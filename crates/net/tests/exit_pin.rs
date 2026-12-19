//! End-to-end fail-closed exit IP / country pinning tests over a real userspace
//! guest + network + mock SOCKS5 exit whose observed IP/country changes mid-session.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test helpers fail the test on purpose"
)]

mod support;

use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, TcpListener};
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, SystemTime};

use anclav_net::{
    Authority, Config, ECHO, Exit, ExitPin, ExitReport, Network, PinMismatch, PinMode, Proxy, Why,
};
use rustls::ServerConfig;
use rustls::server::{ClientHello, ResolvesServerCert};
use rustls::sign::CertifiedKey;

const WAIT: Duration = Duration::from_secs(10);

#[derive(Debug)]
struct TestLeaves(Arc<Authority>);

impl ResolvesServerCert for TestLeaves {
    fn resolve(&self, hello: ClientHello<'_>) -> Option<Arc<CertifiedKey>> {
        self.0.leaf(hello.server_name()?)
    }
}

/// Mock SOCKS5 exit proxy that serves live-switchable `(ip, country)` for the
/// echo providers over TLS, and echoes bytes for any guest destination while
/// counting how many guest connections reached the upstream.
struct SwitchingExit {
    port: u16,
    ca_der: Vec<u8>,
    current: Arc<Mutex<(String, String)>>,
    guest_hits: Arc<AtomicUsize>,
}

impl SwitchingExit {
    fn start(ip: &str, country: &str) -> Self {
        let names: Vec<String> = ["cloudflare.com", "api.country.is", "ipinfo.io"]
            .into_iter()
            .map(str::to_owned)
            .collect();
        let authority = Arc::new(Authority::new(&names, SystemTime::now()).unwrap());
        let ca_der = authority.certificate().to_vec();
        #[allow(deprecated, reason = "matches crate::locate ring provider")]
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let server_cfg = Arc::new(
            ServerConfig::builder_with_provider(provider)
                .with_protocol_versions(&[&rustls::version::TLS13])
                .unwrap()
                .with_no_client_auth()
                .with_cert_resolver(Arc::new(TestLeaves(authority))),
        );
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let current = Arc::new(Mutex::new((ip.to_owned(), country.to_owned())));
        let guest_hits = Arc::new(AtomicUsize::new(0));

        let cur = Arc::clone(&current);
        let hits = Arc::clone(&guest_hits);
        std::thread::spawn(move || {
            for conn in listener.incoming().flatten() {
                let server_cfg = Arc::clone(&server_cfg);
                let cur = Arc::clone(&cur);
                let hits = Arc::clone(&hits);
                std::thread::spawn(move || handle_socks(conn, &server_cfg, &cur, &hits));
            }
        });
        Self {
            port,
            ca_der,
            current,
            guest_hits,
        }
    }

    fn switch(&self, ip: &str, country: &str) {
        *self.current.lock().unwrap() = (ip.to_owned(), country.to_owned());
    }
}

fn handle_socks(
    mut s: std::net::TcpStream,
    server_cfg: &Arc<ServerConfig>,
    current: &Arc<Mutex<(String, String)>>,
    guest_hits: &Arc<AtomicUsize>,
) {
    let mut b = [0u8; 512];
    if s.read_exact(&mut b[..3]).is_err() || s.write_all(&[5, 0]).is_err() {
        return;
    }
    if s.read_exact(&mut b[..4]).is_err() {
        return;
    }
    let host = if b[3] == 3 {
        if s.read_exact(&mut b[..1]).is_err() {
            return;
        }
        let n = usize::from(b[0]);
        if s.read_exact(&mut b[..n]).is_err() {
            return;
        }
        String::from_utf8_lossy(&b[..n]).into_owned()
    } else {
        if s.read_exact(&mut b[..4]).is_err() {
            return;
        }
        Ipv4Addr::new(b[0], b[1], b[2], b[3]).to_string()
    };
    if s.read_exact(&mut b[..2]).is_err() || s.write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0]).is_err() {
        return;
    }
    match host.as_str() {
        "cloudflare.com" | "api.country.is" | "ipinfo.io" => {
            let Ok(conn) = rustls::ServerConnection::new(Arc::clone(server_cfg)) else {
                return;
            };
            let mut tls = rustls::StreamOwned::new(conn, s);
            let mut req = [0u8; 1024];
            let _ = tls.read(&mut req);
            let (ip, cc) = current.lock().unwrap().clone();
            let resp = if host == "cloudflare.com" {
                format!("HTTP/1.0 200 OK\r\nContent-Type: text/plain\r\n\r\nip={ip}\nloc={cc}\n")
            } else {
                format!(
                    "HTTP/1.0 200 OK\r\nContent-Type: application/json\r\n\r\n{{\"ip\":\"{ip}\",\"country\":\"{cc}\"}}"
                )
            };
            let _ = tls.write_all(resp.as_bytes());
            tls.conn.send_close_notify();
            let _ = tls.flush();
        }
        _ => {
            guest_hits.fetch_add(1, Ordering::SeqCst);
            let mut buf = [0u8; 256];
            if let Ok(n) = s.read(&mut buf)
                && n > 0
            {
                let _ = s.write_all(&buf[..n]);
            }
        }
    }
}

fn wait_report(rx: &mpsc::Receiver<ExitReport>, pred: impl Fn(&ExitReport) -> bool) -> ExitReport {
    let start = std::time::Instant::now();
    loop {
        let left = WAIT.saturating_sub(start.elapsed());
        let report = rx.recv_timeout(left).unwrap();
        if pred(&report) {
            return report;
        }
    }
}

#[test]
fn mid_session_country_change_pauses_fail_closed_and_live_update_unpauses() {
    let upstream = SwitchingExit::start("203.0.113.7", "NL");
    let (guest_end, host_end) = UnixStream::pair().unwrap();
    let log_dir = tempfile::tempdir().unwrap();
    let cfg = Config {
        exit: Exit::Socks5(
            Proxy::new("127.0.0.1", upstream.port, None)
                .unwrap()
                .as_if_remote(),
        ),
        entry: anclav_net::Entry::Direct,
        guest_mac: support::GUEST_MAC,
        guest: support::GUEST,
        prefix_len: 24,
        gateway: support::GATEWAY,
        dns: Ipv4Addr::new(10, 0, 2, 3),
        log: log_dir.path().join("net.log"),
        log_keep_days: 7,
        log_rotate_bytes: anclav_net::ROTATE_AT,
        blocked: vec![],
        local: anclav_net::LocalRoutes::default(),
        echo: Some(ECHO),
        exit_pin: ExitPin::Country { expected: None },
        pin_check_interval: Some(Duration::from_millis(60)),
        journal: None,
    };
    let mut net = Network::new(host_end, &cfg).unwrap();
    net.with_test_locate_ca(upstream.ca_der.clone());
    let (status_tx, status_rx) = mpsc::channel::<ExitReport>();
    net.on_status(move |r| {
        let _ = status_tx.send(r.clone());
    });
    let (loc_tx, loc_rx) = mpsc::channel();
    net.on_located(move |l| {
        let _ = loc_tx.send(l.clone());
    });
    let pin_ctrl = net.pin_control();
    std::thread::spawn(move || net.run());

    // First verified lookup locks onto NL.
    let first = loc_rx.recv_timeout(WAIT).unwrap().unwrap();
    assert_eq!(first.country.as_deref(), Some("NL"));

    // Mid-session: exit silently switches to RU -> periodic pin check trips fail-closed pause.
    upstream.switch("198.51.100.9", "RU");
    let paused = wait_report(&status_rx, |r| r.pin_mismatch.is_some());
    assert_eq!(
        paused.pin_mismatch,
        Some(PinMismatch {
            mode: PinMode::Country,
            expected: "NL".into(),
            observed: "RU".into(),
        })
    );
    assert_eq!(paused.down, Some(Why::ExitPinMismatch));
    assert!(!paused.text.contains("203.0.113.7") && !paused.text.contains("198.51.100.9"));

    // Try opening a guest TCP connection while paused -> must be refused without touching upstream.
    let before = upstream.guest_hits.load(Ordering::SeqCst);
    let mut guest = support::Guest::from_nic(guest_end, log_dir);
    let h = guest.tcp(Ipv4Addr::new(93, 184, 216, 34), 443, 41000);
    guest.until("refused reset", |g| {
        g.sock(h).state() == smoltcp::socket::tcp::State::Closed
    });
    assert_eq!(
        upstream.guest_hits.load(Ordering::SeqCst),
        before,
        "no guest connection may reach the exit while paused by pin mismatch"
    );
    let log = guest.logged(&["exitPinMismatch"]);
    assert!(log.contains("exitPinMismatch"), "{log}");
    assert!(
        !log.contains("203.0.113.7") && !log.contains("198.51.100.9"),
        "{log}"
    );

    // Live-accept the new country ("RU") -> network unpauses immediately.
    assert!(pin_ctrl.set(
        ExitPin::Country {
            expected: Some("RU".into()),
        },
        WAIT
    ));
    let unpaused = wait_report(&status_rx, |r| r.pin_mismatch.is_none());
    assert_eq!(unpaused.down, None);

    // Now a new guest TCP connection succeeds and echoes data through the exit.
    let h2 = guest.tcp(Ipv4Addr::new(93, 184, 216, 34), 443, 41001);
    guest.until("connected after unpause", |g| g.sock(h2).may_send());
    guest.sock(h2).send_slice(b"hi").unwrap();
    guest.until("echoed", |g| g.sock(h2).can_recv());
    assert_eq!(upstream.guest_hits.load(Ordering::SeqCst), before + 1);

    // Switching to an IP pin that doesn't match immediately pauses, and Off unpauses.
    assert!(pin_ctrl.set(
        ExitPin::Ip {
            expected: Some(IpAddr::from([203, 0, 113, 7])),
        },
        WAIT
    ));
    let ip_paused = wait_report(&status_rx, |r| {
        r.pin_mismatch.as_ref().is_some_and(|m| m.mode == PinMode::Ip)
    });
    assert_eq!(ip_paused.pin_mismatch.unwrap().observed, "198.51.100.9");
    assert!(pin_ctrl.set(ExitPin::Off, WAIT));
    let cleared = wait_report(&status_rx, |r| r.pin_mismatch.is_none());
    assert_eq!(cleared.down, None);
}

#[test]
fn failed_lookup_with_active_pin_stays_fail_closed_and_blocks_guest() {
    // SOCKS5 proxy that closes every echo connection (lookup fails) while counting guest hits.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let guest_hits = Arc::new(AtomicUsize::new(0));
    let hits = Arc::clone(&guest_hits);
    std::thread::spawn(move || {
        for conn in listener.incoming().flatten() {
            let hits = Arc::clone(&hits);
            std::thread::spawn(move || {
                let mut s = conn;
                let mut b = [0u8; 512];
                if s.read_exact(&mut b[..3]).is_err() || s.write_all(&[5, 0]).is_err() {
                    return;
                }
                if s.read_exact(&mut b[..4]).is_err() {
                    return;
                }
                let host = if b[3] == 3 {
                    if s.read_exact(&mut b[..1]).is_err() {
                        return;
                    }
                    let n = usize::from(b[0]);
                    if s.read_exact(&mut b[..n]).is_err() {
                        return;
                    }
                    String::from_utf8_lossy(&b[..n]).into_owned()
                } else {
                    if s.read_exact(&mut b[..4]).is_err() {
                        return;
                    }
                    Ipv4Addr::new(b[0], b[1], b[2], b[3]).to_string()
                };
                if s.read_exact(&mut b[..2]).is_err() {
                    return;
                }
                if matches!(host.as_str(), "cloudflare.com" | "api.country.is" | "ipinfo.io") {
                    let _ = s.write_all(&[5, 2, 0, 1, 0, 0, 0, 0, 0, 0]);
                } else {
                    hits.fetch_add(1, Ordering::SeqCst);
                    let _ = s.write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0]);
                }
            });
        }
    });

    let (guest_end, host_end) = UnixStream::pair().unwrap();
    let log_dir = tempfile::tempdir().unwrap();
    let cfg = Config {
        exit: Exit::Socks5(Proxy::new("127.0.0.1", port, None).unwrap().as_if_remote()),
        entry: anclav_net::Entry::Direct,
        guest_mac: support::GUEST_MAC,
        guest: support::GUEST,
        prefix_len: 24,
        gateway: support::GATEWAY,
        dns: Ipv4Addr::new(10, 0, 2, 3),
        log: log_dir.path().join("net.log"),
        log_keep_days: 7,
        log_rotate_bytes: anclav_net::ROTATE_AT,
        blocked: vec![],
        local: anclav_net::LocalRoutes::default(),
        echo: Some(ECHO),
        exit_pin: ExitPin::Country {
            expected: Some("NL".into()),
        },
        pin_check_interval: Some(Duration::from_secs(60)),
        journal: None,
    };
    let mut net = Network::new(host_end, &cfg).unwrap();
    let (status_tx, status_rx) = mpsc::channel::<ExitReport>();
    net.on_status(move |r| {
        let _ = status_tx.send(r.clone());
    });
    std::thread::spawn(move || net.run());

    // First enters Pending, then Unverified(ProxyFailed) once all echo providers are refused.
    let unverified = wait_report(&status_rx, |r| r.down == Some(Why::ProxyFailed));
    assert_eq!(unverified.text, "exit paused");
    assert_eq!(unverified.pin_mismatch, None);

    let mut guest = support::Guest::from_nic(guest_end, log_dir);
    let h = guest.tcp(Ipv4Addr::new(93, 184, 216, 34), 443, 42000);
    guest.until("refused reset while unverified", |g| {
        g.sock(h).state() == smoltcp::socket::tcp::State::Closed
    });
    assert_eq!(
        guest_hits.load(Ordering::SeqCst),
        0,
        "no guest traffic may leave when exit pin verification failed"
    );
}
