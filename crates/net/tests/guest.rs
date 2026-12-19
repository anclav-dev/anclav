//! The network end to end without a VM (see `support`): connections, refusals, the
//! resolver.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test helpers fail the test on purpose"
)]

mod support;

use std::net::Ipv4Addr;
use std::os::unix::net::UnixStream;

use anclav_net::{Config, Exit};
use smoltcp::socket::udp;
use smoltcp::wire::IpAddress;

use support::{GATEWAY, GUEST, GUEST_MAC, Guest, echo_socks5, socks_exit};

#[test]
fn a_guest_connection_goes_through_the_exit_and_is_logged() {
    let (port, requests) = echo_socks5();
    let mut g = Guest::start(socks_exit(port));
    let h = g.tcp(Ipv4Addr::new(93, 184, 215, 14), 80, 40001);
    g.until("the handshake", |g| g.sock(h).may_send());
    assert_eq!(requests.recv().unwrap(), "93.184.215.14:80");
    g.sock(h).send_slice(b"hello").unwrap();
    let mut got = Vec::new();
    g.until("the echo", |g| {
        let s = g.sock(h);
        if s.can_recv() {
            s.recv(|b| {
                got.extend_from_slice(b);
                (b.len(), ())
            })
            .unwrap();
        }
        got == b"hello"
    });
    g.sock(h).close();
    g.until("the close", |g| g.log().contains("\"close\""));
    let log = g.log();
    assert!(log.contains(r#""dest":"93.184.215.14:80""#), "{log}");
    assert!(
        log.contains(r#""sent":5"#) && log.contains(r#""received":5"#),
        "{log}"
    );
    assert!(
        log.contains(&format!(r#""exit":"socks5 127.0.0.1:{port}""#)),
        "{log}"
    );
}

#[test]
fn the_lan_and_the_host_get_a_reset_and_a_log_line() {
    let (port, requests) = echo_socks5();
    let mut g = Guest::start(socks_exit(port));
    for (i, dst) in [
        Ipv4Addr::new(192, 168, 1, 1),
        GATEWAY,
        Ipv4Addr::new(169, 254, 169, 254),
    ]
    .into_iter()
    .enumerate()
    {
        let h = g.tcp(dst, port, 40010 + u16::try_from(i).unwrap());
        g.until("the reset", |g| !g.sock(h).is_open());
    }
    g.logged(&["private network address", "link-local"]);
    assert!(requests.try_recv().is_err(), "nothing reached the exit");
}

#[test]
fn names_resolve_to_fake_addresses_that_reach_a_remote_proxy_as_names() {
    let (port, requests) = echo_socks5();
    let mut g = Guest::start(socks_exit(port));
    let mut u = udp::Socket::new(
        udp::PacketBuffer::new(vec![udp::PacketMetadata::EMPTY; 4], vec![0; 4096]),
        udp::PacketBuffer::new(vec![udp::PacketMetadata::EMPTY; 4], vec![0; 4096]),
    );
    u.bind(5353).unwrap();
    let uh = g.sockets.add(u);
    let mut query = vec![0xab, 0xcd, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0];
    query.extend_from_slice(b"\x07example\x03com\x00\x00\x01\x00\x01");
    let public_resolver = (IpAddress::Ipv4(Ipv4Addr::new(8, 8, 8, 8)), 53);
    g.sockets
        .get_mut::<udp::Socket>(uh)
        .send_slice(&query, public_resolver)
        .unwrap();
    let mut answer = None;
    g.until("the DNS answer", |g| {
        if let Ok((data, meta)) = g.sockets.get_mut::<udp::Socket>(uh).recv() {
            answer = Some((data.to_vec(), meta.endpoint));
        }
        answer.is_some()
    });
    let (reply, from) = answer.unwrap();
    assert_eq!(from.addr, public_resolver.0, "answered as the resolver asked");
    let ip = Ipv4Addr::new(
        reply[reply.len() - 4],
        reply[reply.len() - 3],
        reply[reply.len() - 2],
        reply[reply.len() - 1],
    );
    assert_eq!(ip.octets()[..2], [198, 18]);
    let h = g.tcp(ip, 443, 40020);
    g.until("the handshake", |g| g.sock(h).may_send());
    // A remote proxy resolves names (the default).
    assert_eq!(requests.recv().unwrap(), "example.com:443");
}

#[test]
fn a_log_that_cannot_be_written_stops_the_setup() {
    let (_guest_end, host_end) = UnixStream::pair().unwrap();
    let cfg = Config {
        exit: Exit::System,
        entry: anclav_net::Entry::Direct,
        guest_mac: GUEST_MAC,
        guest: GUEST,
        prefix_len: 24,
        gateway: GATEWAY,
        dns: Ipv4Addr::new(10, 0, 2, 3),
        log: "/nonexistent-dir/net.log".into(),
        log_keep_days: 7,
        log_rotate_bytes: anclav_net::ROTATE_AT,
        blocked: Vec::new(),
        local: anclav_net::LocalRoutes::default(),
        echo: None,
        exit_pin: anclav_net::ExitPin::Off,
        pin_check_interval: None,
        journal: None,
    };
    assert!(anclav_net::Network::new(host_end, &cfg).is_err());
}
