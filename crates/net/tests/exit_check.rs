//! A proxy found down as the machine started is checked again when asked: the
//! status follows what the check found, and the asker hears once it is there.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test helpers fail the test on purpose"
)]

mod support;

use std::net::{Ipv4Addr, TcpListener, UdpSocket};
use std::os::unix::net::UnixStream;
use std::sync::mpsc;
use std::time::Duration;

use anclav_net::{Config, ExitReport, Network, Why};

use support::{GATEWAY, GUEST, GUEST_MAC, socks_exit};

const WAIT: Duration = Duration::from_secs(10);
/// Non-ephemeral loopback port range strictly below macOS (49152..=65535) and
/// Linux (32768..=60999) ephemeral ranges, so `bind("127.0.0.1:0")` in parallel
/// tests never collides with this port while the mock TCP proxy is stopped.
const PORT_BASE: u16 = 20_000;
const PORT_SPAN: u16 = 10_000;

/// Reserves a non-ephemeral loopback port for this test process using a held
/// UDP socket (blocking concurrent runs of this test from picking the same port)
/// while leaving TCP unbound so down-probes get an immediate `ECONNREFUSED`.
struct ReservedPort {
    _claim: UdpSocket,
    port: u16,
}

impl ReservedPort {
    fn reserve() -> Self {
        let start = u16::try_from(std::process::id() % u32::from(PORT_SPAN)).unwrap_or(0);
        for offset in 0..PORT_SPAN {
            let port = PORT_BASE + (start + offset) % PORT_SPAN;
            let Ok(claim) = UdpSocket::bind((Ipv4Addr::LOCALHOST, port)) else {
                continue;
            };
            if TcpListener::bind((Ipv4Addr::LOCALHOST, port)).is_ok() {
                return Self { _claim: claim, port };
            }
        }
        panic!(
            "no free non-ephemeral loopback port in {PORT_BASE}..{}",
            PORT_BASE + PORT_SPAN
        );
    }

    fn port(&self) -> u16 {
        self.port
    }

    fn listen(&self) -> TcpListener {
        TcpListener::bind((Ipv4Addr::LOCALHOST, self.port)).unwrap()
    }
}

#[test]
fn a_proxy_down_at_start_is_up_again_once_checked() {
    // A non-ephemeral port nothing listens on until the test listens there.
    let reserved = ReservedPort::reserve();
    let port = reserved.port();
    let (_guest_end, host_end) = UnixStream::pair().unwrap();
    let log = tempfile::tempdir().unwrap();
    let cfg = Config {
        exit: socks_exit(port),
        entry: anclav_net::Entry::Direct,
        guest_mac: GUEST_MAC,
        guest: GUEST,
        prefix_len: 24,
        gateway: GATEWAY,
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
    let (tx, reports) = mpsc::channel::<ExitReport>();
    net.on_status(move |r| {
        let _ = tx.send(r.clone());
    });
    let check = net.exit_check();
    std::thread::spawn(move || net.run());
    let down = reports.recv_timeout(WAIT).unwrap();
    assert_eq!(down.down, Some(Why::ProxyUnreachable), "{down:?}");

    let proxy = reserved.listen();
    assert!(check.run(WAIT), "the check is answered");
    let now = reports.try_recv().expect("the status was told before the answer");
    assert_eq!(now.down, None, "{now:?}");

    drop(proxy);
    assert!(check.run(WAIT));
    assert_eq!(reports.try_recv().unwrap().down, Some(Why::ProxyUnreachable));
}
