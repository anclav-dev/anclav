//! End-to-end resilience tests for `PinGate` over a real userspace guest +
//! live established TCP stream: verifies a transient HTTP 429 rate-limit blip
//! does NOT emit `RST` or tear down active streams, while a genuine IP/country
//! mismatch aborts active streams immediately fail-closed.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test helpers fail the test on purpose"
)]

mod support;

use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener};
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, SystemTime};

use anclav_net::{Authority, Config, ECHO, Exit, ExitPin, ExitReport, Location, Network, Proxy, Why};
use rustls::ServerConfig;
use rustls::server::{ClientHello, ResolvesServerCert};
use rustls::sign::CertifiedKey;
use smoltcp::socket::tcp::State;

const WAIT: Duration = Duration::from_secs(10);

#[derive(Debug)]
struct TestLeaves(Arc<Authority>);

impl ResolvesServerCert for TestLeaves {
    fn resolve(&self, hello: ClientHello<'_>) -> Option<Arc<CertifiedKey>> {
        self.0.leaf(hello.server_name()?)
    }
}

#[derive(Clone)]
enum EchoMode {
    Ok(String, String),
    RateLimit429,
}

/// Mock SOCKS5 exit whose echo endpoints can be switched between valid answers,
/// HTTP 429 rate limits, and a different country; guest connections echo bytes
/// continuously on a persistent TCP stream until closed.
struct ResilientExit {
    port: u16,
    ca_der: Vec<u8>,
    mode: Arc<Mutex<EchoMode>>,
}

impl ResilientExit {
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
        let mode = Arc::new(Mutex::new(EchoMode::Ok(ip.to_owned(), country.to_owned())));
        let m = Arc::clone(&mode);
        std::thread::spawn(move || {
            for conn in listener.incoming().flatten() {
                let server_cfg = Arc::clone(&server_cfg);
                let m = Arc::clone(&m);
                std::thread::spawn(move || handle_socks(conn, &server_cfg, &m));
            }
        });
        Self { port, ca_der, mode }
    }

    fn set_mode(&self, next: EchoMode) {
        *self.mode.lock().unwrap() = next;
    }
}

fn handle_socks(mut s: std::net::TcpStream, server_cfg: &Arc<ServerConfig>, mode: &Arc<Mutex<EchoMode>>) {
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
            let resp = match mode.lock().unwrap().clone() {
                EchoMode::RateLimit429 => "HTTP/1.1 429 Too Many Requests\r\n\r\n{}".to_owned(),
                EchoMode::Ok(ip, cc) if host == "cloudflare.com" => {
                    format!("HTTP/1.0 200 OK\r\nContent-Type: text/plain\r\n\r\nip={ip}\nloc={cc}\n")
                }
                EchoMode::Ok(ip, cc) => format!(
                    "HTTP/1.0 200 OK\r\nContent-Type: application/json\r\n\r\n{{\"ip\":\"{ip}\",\"country\":\"{cc}\"}}"
                ),
            };
            let _ = tls.write_all(resp.as_bytes());
            tls.conn.send_close_notify();
            let _ = tls.flush();
        }
        _ => {
            let mut buf = [0u8; 256];
            while let Ok(n) = s.read(&mut buf) {
                if n == 0 || s.write_all(&buf[..n]).is_err() {
                    break;
                }
            }
        }
    }
}

#[test]
fn transient_429_does_not_rst_live_stream_while_mismatch_aborts_immediately() {
    let upstream = ResilientExit::start("203.0.113.7", "NL");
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
        // Large interval so we drive each lookup explicitly via `locate.run(WAIT)`.
        pin_check_interval: Some(Duration::from_secs(300)),
        journal: None,
    };
    let mut net = Network::new(host_end, &cfg).unwrap();
    net.with_test_locate_ca(upstream.ca_der.clone());
    let (status_tx, status_rx) = mpsc::channel::<ExitReport>();
    net.on_status(move |r| {
        let _ = status_tx.send(r.clone());
    });
    let (loc_tx, loc_rx) = mpsc::channel::<Location>();
    net.on_located(move |l| {
        let _ = loc_tx.send(l.clone());
    });
    let locate = net.locate();
    std::thread::spawn(move || net.run());

    // 1. Initial verified lookup opens the pin and locks onto NL.
    let first = loc_rx.recv_timeout(WAIT).unwrap().unwrap();
    assert_eq!(first.country.as_deref(), Some("NL"));

    // 2. Establish a long-lived guest TCP stream and confirm bidirectional echo.
    let mut guest = support::Guest::from_nic(guest_end, log_dir);
    let h = guest.tcp(Ipv4Addr::new(93, 184, 216, 34), 443, 44000);
    guest.until("stream established", |g| g.sock(h).may_send());
    guest.sock(h).send_slice(b"ping1").unwrap();
    let mut got = Vec::new();
    guest.until("first echo", |g| {
        support::drain(g.sock(h), &mut got);
        got == b"ping1"
    });

    // 3. All providers briefly return HTTP 429 -> one transient verification failure
    //    must NOT trip Unverified or send RST to the established stream!
    upstream.set_mode(EchoMode::RateLimit429);
    assert!(locate.run(WAIT));
    let rate_err = loc_rx.recv_timeout(WAIT).unwrap().unwrap_err();
    assert!(
        rate_err.is_transient_http(),
        "expected 429 transient: {rate_err:?}"
    );

    got.clear();
    guest.sock(h).send_slice(b"ping2").unwrap();
    guest.until("stream survives transient 429 without RST", |g| {
        support::drain(g.sock(h), &mut got);
        got == b"ping2"
    });
    assert_eq!(guest.sock(h).state(), State::Established);
    while let Ok(rep) = status_rx.try_recv() {
        assert_ne!(
            rep.down,
            Some(Why::EchoUnreadable),
            "single transient 429 must not pause the exit: {rep:?}"
        );
    }

    // 4. Genuine country change (NL -> RU) MUST immediately trip Mismatch and RST the live stream.
    upstream.set_mode(EchoMode::Ok("198.51.100.9".into(), "RU".into()));
    assert!(locate.run(WAIT));
    let _ = loc_rx.recv_timeout(WAIT).unwrap().unwrap();
    guest.until("live stream aborted on genuine mismatch", |g| {
        g.sock(h).state() == State::Closed
    });
    let start = std::time::Instant::now();
    loop {
        let rep = status_rx
            .recv_timeout(WAIT.saturating_sub(start.elapsed()))
            .unwrap();
        if rep.down == Some(Why::ExitPinMismatch) {
            assert!(rep.pin_mismatch.is_some());
            break;
        }
    }
}
