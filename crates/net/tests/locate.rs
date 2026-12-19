//! Where the exit is, asked from the host's side through the exit the network runs
//! with (a WireGuard tunnel, whose userspace test peer answers the address
//! service's page; a proxy), never by the guest.
#![allow(clippy::unwrap_used, reason = "test helpers fail the test on purpose")]

mod support;

use std::net::{IpAddr, Ipv4Addr};
use std::os::unix::net::UnixStream;
use std::sync::mpsc;
use std::time::Duration;

use anclav_net::test_peer::{CLIENT_ADDRESS, COUNTRY, PEER_DNS, TestPeer};
use anclav_net::{Config, ECHO, Exit, Location, Network, WgConfig, WgKeys, Why};

const WAIT: Duration = Duration::from_secs(10);

fn tunnel_to(port: u16) -> Exit {
    let (private_key, peer_public_key) = TestPeer::keys();
    let keys = WgKeys {
        private_key,
        peer_public_key,
        preshared_key: None,
    };
    let cfg = WgConfig::new(
        keys,
        CLIENT_ADDRESS,
        vec![PEER_DNS],
        1420,
        ("127.0.0.1".into(), port),
        vec![(Ipv4Addr::UNSPECIFIED, 0)],
        None,
    )
    .unwrap();
    Exit::WireGuard(Box::new(cfg))
}

#[test]
fn the_exits_address_is_asked_once_at_start_and_again_when_asked() {
    let peer = TestPeer::start();
    let (_guest_end, host_end) = UnixStream::pair().unwrap();
    let log = tempfile::tempdir().unwrap();
    let cfg = Config {
        exit: tunnel_to(peer.port),
        entry: anclav_net::Entry::Direct,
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
        echo: Some(ECHO),
        exit_pin: anclav_net::ExitPin::Off,
        pin_check_interval: None,
        journal: None,
    };
    let mut net = Network::new(host_end, &cfg).unwrap();
    net.with_test_locate_ca(peer.ca_der());
    let (tx, found) = mpsc::channel::<Location>();
    net.on_located(move |l| {
        let _ = tx.send(l.clone());
    });
    let again = net.locate();
    std::thread::spawn(move || net.run());

    // Once as the network starts, with nothing asked by the guest.
    let first = found.recv_timeout(WAIT).unwrap().unwrap();
    assert_eq!(first.ip, IpAddr::V4(CLIENT_ADDRESS));
    assert_eq!(first.country.as_deref(), Some(COUNTRY));
    // Again only when asked: one more cross-checked HTTPS lookup.
    assert!(again.run(WAIT));
    assert!(found.try_recv().unwrap().is_ok(), "told before the answer");
    let seen = peer.seen();
    assert!(
        !seen.iter().any(|s| s.starts_with("http ")),
        "WireGuard locate must never use plaintext HTTP: {seen:?}"
    );
    let ipinfo_https = seen.iter().filter(|s| *s == "https ipinfo.io /json").count();
    let country_https = seen.iter().filter(|s| *s == "https api.country.is /").count();
    assert_eq!(ipinfo_https, 2, "expected 2 HTTPS ipinfo.io probes: {seen:?}");
    assert_eq!(
        country_https, 2,
        "expected 2 HTTPS api.country.is cross-checks: {seen:?}"
    );
    // None of it is the guest's: its log has no connection.
    let lines = std::fs::read_to_string(log.path().join("net.log")).unwrap_or_default();
    assert!(!lines.contains("connect"), "{lines}");
}

#[test]
fn wireguard_locate_refuses_untrusted_tls_and_never_falls_back_to_plaintext() {
    let peer = TestPeer::start();
    let (_guest_end, host_end) = UnixStream::pair().unwrap();
    let log = tempfile::tempdir().unwrap();
    let cfg = Config {
        exit: tunnel_to(peer.port),
        entry: anclav_net::Entry::Direct,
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
        echo: Some(ECHO),
        exit_pin: anclav_net::ExitPin::Off,
        pin_check_interval: None,
        journal: None,
    };
    // Intentionally do NOT call `with_test_locate_ca`: production Mozilla roots reject TestPeer's self-signed CA.
    let mut net = Network::new(host_end, &cfg).unwrap();
    let (tx, found) = mpsc::channel::<Location>();
    net.on_located(move |l| {
        let _ = tx.send(l.clone());
    });
    std::thread::spawn(move || net.run());

    let err = found.recv_timeout(WAIT).unwrap().unwrap_err();
    assert_eq!(err.why, Why::EchoUntrusted);
    let seen = peer.seen();
    assert!(
        !seen.iter().any(|s| s.starts_with("http ")),
        "untrusted TLS must never fall back to plaintext port 80: {seen:?}"
    );
}

/// The network asks through the exit it runs with, by name on 443, and nowhere
/// else: a proxy whose page cannot be trusted is not passed over for the
/// computer's own network.
#[test]
fn the_exit_the_network_runs_with_is_the_one_asked() {
    let (port, asked) = support::socks5_with(Duration::ZERO, |c, _| drop(c));
    let (_guest_end, host_end) = UnixStream::pair().unwrap();
    let log = tempfile::tempdir().unwrap();
    let cfg = Config {
        exit: support::socks_exit(port),
        entry: anclav_net::Entry::Direct,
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
        echo: Some(ECHO),
        exit_pin: anclav_net::ExitPin::Off,
        pin_check_interval: None,
        journal: None,
    };
    let mut net = Network::new(host_end, &cfg).unwrap();
    let (tx, found) = mpsc::channel::<Location>();
    net.on_located(move |l| {
        let _ = tx.send(l.clone());
    });
    std::thread::spawn(move || net.run());

    assert_eq!(asked.recv_timeout(WAIT).unwrap(), "ipinfo.io:443");
    assert_eq!(asked.recv_timeout(WAIT).unwrap(), "api.country.is:443");
    assert_eq!(asked.recv_timeout(WAIT).unwrap(), "cloudflare.com:443");
    let missed = found.recv_timeout(WAIT).unwrap().unwrap_err();
    assert!(
        missed.detail.contains(&format!("socks5 127.0.0.1:{port}")),
        "{}",
        missed.detail
    );
    assert!(
        asked.try_recv().is_err(),
        "each provider asked once, through this exit only"
    );
}
