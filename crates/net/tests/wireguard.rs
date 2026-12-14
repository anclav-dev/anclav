//! The WireGuard exit end to end without a VM or root: the guest stack of `support`
//! on one side, the userspace test peer (`anclav_net::test_peer`) on the other.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test helpers fail the test on purpose"
)]

mod support;

use std::net::{Ipv4Addr, UdpSocket};
use std::time::Duration;

use anclav_net::test_peer::{PEER_DNS, SERVER_IP, TestPeer};
use anclav_net::{Exit, WgConfig, WgKeys, Why};
use smoltcp::socket::tcp::State;

use support::{Guest, drain};

fn exit_to(port: u16) -> Exit {
    exit_allowing(port, vec![(Ipv4Addr::UNSPECIFIED, 0)])
}

fn exit_allowing(port: u16, allowed: Vec<(Ipv4Addr, u8)>) -> Exit {
    let (private_key, peer_public_key) = TestPeer::keys();
    let keys = WgKeys {
        private_key,
        peer_public_key,
        preshared_key: None,
    };
    let cfg = WgConfig::new(
        keys,
        anclav_net::test_peer::CLIENT_ADDRESS,
        vec![PEER_DNS],
        1420,
        ("127.0.0.1".into(), port),
        allowed,
        None,
    )
    .unwrap();
    Exit::WireGuard(Box::new(cfg))
}

#[test]
fn dns_udp_and_tcp_go_through_the_tunnel() {
    let peer = TestPeer::start();
    let mut g = Guest::start(exit_to(peer.port));
    // The tunnel shakes hands on its own, before the guest sends anything.
    g.until("the handshake", |g| g.log().contains("tunnel up"));

    // DNS to the guest's resolver is answered through the tunnel, as from 10.0.2.3.
    let mut query = vec![0x12, 0x34, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0];
    query.extend_from_slice(b"\x07example\x04test\x00\x00\x01\x00\x01");
    let (answer, from) = g.ask_udp(5353, (Ipv4Addr::new(10, 0, 2, 3), 53), &query);
    assert_eq!(from, Ipv4Addr::new(10, 0, 2, 3));
    assert_eq!(answer[answer.len() - 4..], SERVER_IP.octets());
    assert!(peer.seen().contains(&"dns example.test".to_owned()));

    // UDP of any kind passes (QUIC would).
    let (echo, _) = g.ask_udp(5354, (SERVER_IP, 7), &[9u8; 1200]);
    assert_eq!(echo, [9u8; 1200]);

    // A megabyte over TCP: segments fit the tunnel's MTU.
    let h = g.tcp(SERVER_IP, 80, 43000);
    g.until("the handshake", |g| g.sock(h).may_send());
    g.sock(h)
        .send_slice(b"GET /bytes/1000000 HTTP/1.1\r\nHost: x\r\n\r\n")
        .unwrap();
    let mut got = Vec::new();
    g.until_within(Duration::from_secs(20), "the download", |g| {
        drain(g.sock(h), &mut got);
        !g.sock(h).may_recv()
    });
    let body = got.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
    assert_eq!(got.len() - body, 1_000_000);

    let log = g.logged(&[r#""proto":"udp""#, r#""proto":"tcp""#]);
    assert!(
        log.contains(&format!("wireguard 127.0.0.1:{}", peer.port)),
        "{log}"
    );
}

#[test]
fn a_blocked_name_is_refused_here_and_never_asked_through_the_tunnel() {
    let peer = TestPeer::start();
    let blocked = vec![anclav_net::Blocked {
        name: "statsig.anthropic.com".into(),
        why: Why::BlockedByPreset("claude-code".into()),
    }];
    let mut g = Guest::start_blocking(exit_to(peer.port), blocked);
    g.until("the handshake", |g| g.log().contains("tunnel up"));
    let ask = |id: u16, name: &str| {
        let mut q = vec![0, 0, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0];
        q[..2].copy_from_slice(&id.to_be_bytes());
        for label in name.split('.') {
            q.push(u8::try_from(label.len()).unwrap());
            q.extend_from_slice(label.as_bytes());
        }
        q.extend_from_slice(&[0, 0, 1, 0, 1]);
        q
    };
    let resolver = (Ipv4Addr::new(10, 0, 2, 3), 53);
    let (reply, from) = g.ask_udp(5360, resolver, &ask(1, "statsig.anthropic.com"));
    assert_eq!(
        (reply[3] & 0x0F, from),
        (3, resolver.0),
        "no such name, from 10.0.2.3"
    );
    let (reply, _) = g.ask_udp(5361, resolver, &ask(2, "api.anthropic.com"));
    assert_eq!(reply[3] & 0x0F, 0, "the API host is asked through the tunnel");
    // A query to another resolver takes the same way: refused here, or answered by
    // the tunnel's resolver as from the one asked.
    let google = (Ipv4Addr::new(8, 8, 8, 8), 53);
    let (reply, from) = g.ask_udp(5362, google, &ask(3, "x.statsig.anthropic.com"));
    assert_eq!((reply[3] & 0x0F, from), (3, google.0));
    let (reply, from) = g.ask_udp(5363, google, &ask(4, "example.com"));
    assert_eq!((reply[3] & 0x0F, from), (0, google.0));
    assert_eq!(peer.seen(), ["dns api.anthropic.com", "dns example.com"]);
    g.logged(&["blocked by preset claude-code"]);
}

#[test]
fn the_lan_and_metadata_stay_refused_through_the_tunnel() {
    let peer = TestPeer::start();
    let mut g = Guest::start(exit_to(peer.port));
    for (i, dst) in [Ipv4Addr::new(192, 168, 1, 1), Ipv4Addr::new(169, 254, 169, 254)]
        .into_iter()
        .enumerate()
    {
        let h = g.tcp(dst, 80, 43100 + u16::try_from(i).unwrap());
        g.until("the reset", |g| !g.sock(h).is_open());
    }
    g.logged(&["private network address"]);
    assert!(
        peer.seen().is_empty(),
        "nothing reached the tunnel: {:?}",
        peer.seen()
    );
}

#[test]
fn a_dead_endpoint_fails_connections_instead_of_hanging() {
    let dead = UdpSocket::bind("127.0.0.1:0").unwrap();
    let port = dead.local_addr().unwrap().port();
    drop(dead);
    let mut g = Guest::start(exit_to(port));
    let first = g.tcp(SERVER_IP, 80, 43200);
    g.until_within(Duration::from_secs(10), "the tunnel to give up", |g| {
        g.log().contains("tunnel down")
    });
    // The first attempt waited for the handshake; a new one is refused at once.
    let h = g.tcp(SERVER_IP, 80, 43201);
    g.until("the reset", |g| !g.sock(h).is_open());
    assert_eq!(g.sock(h).state(), State::Closed);
    let _ = first;
    g.logged(&[r#""event":"fail""#]);
}

#[test]
fn only_the_tunnels_allowed_addresses_are_sent_through_it() {
    let peer = TestPeer::start();
    let mut g = Guest::start(exit_allowing(peer.port, vec![(Ipv4Addr::new(10, 99, 0, 0), 16)]));
    let h = g.tcp(SERVER_IP, 80, 43300);
    g.until("the reset", |g| !g.sock(h).is_open());
    g.logged(&["AllowedIPs"]);
    assert!(peer.seen().is_empty());
}

/// A peer that is unreachable when the machine starts, then comes back: the tunnel
/// goes down, keeps shaking hands, and carries traffic again.
fn come_back_after(dark_for: Duration) {
    let peer = TestPeer::start();
    peer.go_dark(true);
    let mut g = Guest::start(exit_to(peer.port));
    g.until_within(dark_for + Duration::from_secs(10), "the tunnel to give up", |g| {
        g.log().contains("tunnel down")
    });
    // While down, the guest's tries are refused at once and count as "try again".
    let h = g.tcp(SERVER_IP, 80, 43400);
    g.until("the reset", |g| !g.sock(h).is_open());
    let started = std::time::Instant::now();
    while started.elapsed() < dark_for {
        g.step();
        std::thread::sleep(Duration::from_millis(5));
    }
    peer.go_dark(false);
    g.until_within(Duration::from_secs(10), "the tunnel to come back", |g| {
        g.log().matches("tunnel up").count() == 1
    });
    let (echo, _) = g.ask_udp(5355, (SERVER_IP, 7), b"again");
    assert_eq!(echo, b"again");
}

/// A far endpoint: the handshake's answer takes `latency` each way, longer than our
/// own retry interval; the handshake still completes instead of being replaced.
fn shakes_hands_with_latency(latency: Duration) {
    let peer = TestPeer::start();
    peer.delay(latency);
    let mut g = Guest::start(exit_to(peer.port));
    g.until_within(
        latency * 2 + Duration::from_secs(10),
        "the tunnel to come up",
        |g| g.log().contains("tunnel up"),
    );
    let (echo, _) = g.ask_udp(5356, (SERVER_IP, 7), b"far");
    assert_eq!(echo, b"far");
}

#[test]
fn a_handshake_with_a_quarter_second_latency_completes() {
    shakes_hands_with_latency(Duration::from_millis(300));
}

#[test]
fn a_handshake_slower_than_our_retry_interval_completes() {
    // The answer comes 7 s after the initiation: WireGuard sends a new one after
    // 5 s and still accepts the answer to the one before; a retry of our own every
    // 3 s on top (as before) left it answering initiations already replaced twice.
    shakes_hands_with_latency(Duration::from_millis(3500));
}

#[test]
fn a_tunnel_that_went_down_comes_back() {
    come_back_after(Duration::from_secs(2));
}

/// The same past boringtun's own 90 s of trying (it then stops until something is
/// sent). Slow: `cargo test -p anclav-net --test wireguard -- --ignored`.
#[test]
#[ignore = "takes over 90 s"]
fn a_tunnel_down_longer_than_wireguards_patience_comes_back() {
    come_back_after(Duration::from_secs(100));
}
