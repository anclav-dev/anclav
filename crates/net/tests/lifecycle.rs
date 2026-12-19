//! How a carried connection ends, on either side, and what it costs while it lives.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test helpers fail the test on purpose"
)]

mod support;

use std::io::{Read, Write};
use std::net::{Ipv4Addr, Shutdown, TcpStream};
use std::os::unix::net::UnixStream;
use std::sync::mpsc;
use std::time::Duration;

use anclav_net::test_peer::{CLIENT_ADDRESS, PEER_DNS, TestPeer};
use anclav_net::{Config, Entry, Exit, Network, Proxy, WgConfig, WgKeys};
use smoltcp::socket::tcp::State;

use support::{GATEWAY, GUEST, GUEST_MAC, Guest, drain, echo, socks_exit, socks5_with};

const SOMEWHERE: Ipv4Addr = Ipv4Addr::new(93, 184, 215, 14);

#[test]
fn a_guest_that_gives_up_before_the_exit_connects_leaves_nothing_behind() {
    let (port, events) = socks5_with(Duration::from_millis(400), echo);
    let mut g = Guest::start(socks_exit(port));
    let h = g.tcp(SOMEWHERE, 80, 41000);
    g.until("the SYN to leave", |g| g.sock(h).state() == State::SynSent);
    assert_eq!(g.event(&events), "93.184.215.14:80");
    // The guest gives up while its SYN is held; its stack forgets the connection.
    g.sock(h).abort();
    g.sockets.remove(h);
    g.until("the exit's side to be reset", |g| {
        g.log().contains(r#""reset":true"#)
    });
    assert_eq!(g.event(&events), "reset");
}

#[test]
fn a_guest_reset_resets_the_exit_connection() {
    let (port, events) = socks5_with(Duration::ZERO, echo);
    let mut g = Guest::start(socks_exit(port));
    let h = g.tcp(SOMEWHERE, 80, 41001);
    g.until("the handshake", |g| g.sock(h).may_send());
    g.event(&events);
    g.sock(h).abort();
    g.until("the RST to leave", |g| g.sock(h).state() == State::Closed);
    assert_eq!(g.event(&events), "reset");
}

/// Reads until the guest closes its side, then answers and closes too.
fn answer_after_eof(mut c: TcpStream, events: &mpsc::Sender<String>) {
    let mut got = Vec::new();
    c.read_to_end(&mut got).unwrap();
    events.send(String::from_utf8(got).unwrap()).unwrap();
    c.write_all(b"bye").unwrap();
}

#[test]
fn a_half_close_from_the_guest_passes_through() {
    let (port, events) = socks5_with(Duration::ZERO, answer_after_eof);
    let mut g = Guest::start(socks_exit(port));
    let h = g.tcp(SOMEWHERE, 80, 41002);
    g.until("the handshake", |g| g.sock(h).may_send());
    g.event(&events);
    g.sock(h).send_slice(b"request").unwrap();
    g.sock(h).close();
    let mut got = Vec::new();
    g.until("the answer and the close", |g| {
        drain(g.sock(h), &mut got);
        !g.sock(h).may_recv()
    });
    assert_eq!(g.event(&events), "request");
    assert_eq!(got, b"bye");
}

/// Closes its sending side first, then reads what the guest still sends.
fn close_first(mut c: TcpStream, events: &mpsc::Sender<String>) {
    c.write_all(b"done").unwrap();
    c.shutdown(Shutdown::Write).unwrap();
    let mut got = Vec::new();
    c.read_to_end(&mut got).unwrap();
    events.send(String::from_utf8(got).unwrap()).unwrap();
}

#[test]
fn a_half_close_from_the_exit_passes_through() {
    let (port, events) = socks5_with(Duration::ZERO, close_first);
    let mut g = Guest::start(socks_exit(port));
    let h = g.tcp(SOMEWHERE, 80, 41003);
    let mut got = Vec::new();
    g.until("the exit's data and end", |g| {
        drain(g.sock(h), &mut got);
        g.sock(h).state() == State::CloseWait
    });
    g.event(&events);
    assert_eq!(got, b"done");
    g.sock(h).send_slice(b"still talking").unwrap();
    g.sock(h).close();
    g.until("the guest's close", |g| g.log().contains(r#""reset":false"#));
    assert_eq!(g.event(&events), "still talking");
}

/// Sends a little, then dies with a reset.
fn die(c: TcpStream, _: &mpsc::Sender<String>) {
    let mut c = c;
    c.write_all(b"partial").unwrap();
    std::thread::sleep(Duration::from_millis(100));
    socket2::SockRef::from(&c)
        .set_linger(Some(Duration::ZERO))
        .unwrap();
}

#[test]
fn an_exit_that_dies_mid_transfer_resets_the_guest() {
    let (port, _events) = socks5_with(Duration::ZERO, die);
    let mut g = Guest::start(socks_exit(port));
    let h = g.tcp(SOMEWHERE, 80, 41004);
    let mut got = Vec::new();
    g.until("the reset", |g| {
        drain(g.sock(h), &mut got);
        !g.sock(h).is_open()
    });
    // A FIN would have left the guest in CLOSE-WAIT; a reset closes it outright.
    assert_eq!(g.sock(h).state(), State::Closed);
}

/// More than every buffer between the exit and a guest that reads nothing can hold
/// (the stack's, the channels', the host's socket buffers on loopback).
const BOUND: usize = 8 * 1024 * 1024;
/// The exit writes on as soon as the host's buffers have room again: at most one
/// piece beyond what it held is read before it does.
const SIP: usize = 64 * 1024;
/// No progress for this long counts as held back.
const STALL: Duration = Duration::from_secs(1);

/// Writes until the connection ends, reporting how far it got after each piece.
fn flood(mut c: TcpStream, events: &mpsc::Sender<String>) {
    let chunk = vec![7u8; 16 * 1024];
    let mut sent = 0;
    while c.write_all(&chunk).is_ok() {
        sent += chunk.len();
        if events.send(sent.to_string()).is_err() {
            return;
        }
    }
}

/// The exit's last reported total once it has made no progress for `STALL`.
fn stalled_at(g: &mut Guest, events: &mpsc::Receiver<String>) -> usize {
    let (mut last, mut since) = (0, std::time::Instant::now());
    g.until_within(Duration::from_secs(30), "the exit to be held back", |g| {
        g.step();
        if let Some(n) = events.try_iter().last() {
            last = n.parse().unwrap();
            since = std::time::Instant::now();
        }
        since.elapsed() > STALL
    });
    last
}

#[test]
fn a_slow_guest_reader_holds_the_exit_back() {
    let (port, events) = socks5_with(Duration::ZERO, flood);
    let mut g = Guest::start(socks_exit(port));
    let h = g.tcp(SOMEWHERE, 80, 41005);
    g.until("the handshake", |g| g.sock(h).may_send());
    g.event(&events);
    // The guest reads nothing: the exit stops, well short of what it would send.
    let held = stalled_at(&mut g, &events);
    assert!(held < BOUND, "nothing held the exit back: {held} bytes went out");
    // Reading lets the exit go on: what was held drains first, then it writes again.
    let mut got = Vec::new();
    let mut more = held;
    g.until_within(Duration::from_secs(30), "the exit to go on", |g| {
        drain(g.sock(h), &mut got);
        if let Some(n) = events.try_iter().last() {
            more = n.parse().unwrap();
        }
        more > held
    });
    assert!(got.iter().all(|&b| b == 7));
    assert!(got.len() <= held + SIP, "it went on before what it held was read");
}

#[test]
fn past_the_connection_limit_new_connections_are_reset() {
    const LIMIT: usize = 512;
    const BATCH: usize = 64;
    const DNS_QUERY: [u8; 24] = [
        0x12, 0x34, 0x01, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 1, b'a', 4, b't', b'e', b's',
        b't', 0, 0x00, 0x01, 0x00, 0x01,
    ];
    // Route through an in-process WireGuard entry peer that goes dark once the
    // tunnel is up, so 512 pending guest connections stay held in `Flows::pending`
    // using a single UDP socket — immune to macOS `kern.ipc.somaxconn` (128) and
    // default `ulimit -n` (256) under parallel test load.
    let peer = TestPeer::start();
    let (private_key, peer_public_key) = TestPeer::keys();
    let keys = WgKeys {
        private_key,
        peer_public_key,
        preshared_key: None,
    };
    let wg = WgConfig::new(
        keys,
        CLIENT_ADDRESS,
        vec![PEER_DNS],
        1420,
        ("127.0.0.1".into(), peer.port),
        vec![(Ipv4Addr::UNSPECIFIED, 0)],
        None,
    )
    .unwrap();
    let (guest_end, host_end) = UnixStream::pair().unwrap();
    let log = tempfile::tempdir().unwrap();
    let cfg = Config {
        exit: Exit::Socks5(Proxy::new("proxy.invalid", 1080, None).unwrap()),
        entry: Entry::WireGuard(Box::new(wg)),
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
    let net = Network::new(host_end, &cfg).unwrap();
    std::thread::spawn(move || net.run());
    let mut g = Guest::from_nic(guest_end, log);

    // Wait for the startup probe to complete the WireGuard handshake, then go dark
    // so subsequent proxy lookups stay pending silently for `DNS_TIMEOUT` (8 s).
    g.until("the WireGuard entry handshake", |_| {
        peer.seen().iter().any(|s| s == "dns proxy.invalid")
    });
    peer.go_dark(true);

    // Warm guest ARP for the gateway so none of the 512 initial SYNs are dropped
    // on an empty neighbor cache.
    g.ask_udp(53000, (Ipv4Addr::new(10, 0, 2, 3), 53), &DNS_QUERY);

    let mut handles = Vec::with_capacity(LIMIT);
    for start in (0..LIMIT).step_by(BATCH) {
        let end = (start + BATCH).min(LIMIT);
        for i in start..end {
            handles.push(g.tcp_small(SOMEWHERE, 80, 42000 + u16::try_from(i).unwrap()));
        }
        g.step();
    }
    let last = g.tcp_small(SOMEWHERE, 80, 42000 + u16::try_from(LIMIT).unwrap());
    g.until("the one past the limit to be reset", |g| !g.sock(last).is_open());
    g.logged(&["too many connections"]);
    assert!(handles.iter().all(|&h| g.sock(h).state() == State::SynSent));
}
