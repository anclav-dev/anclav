//! Names on the profile's block list (its presets' telemetry hosts) through the
//! stream exits: they do not exist for the guest, the refusal is logged with its
//! reason, and the tools' API hosts still work. The WireGuard path is in
//! `wireguard.rs`.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test helpers fail the test on purpose"
)]

mod support;

use std::net::Ipv4Addr;

use anclav_net::{Blocked, Exit, Proxy, Why};

use support::{Guest, echo_socks5, socks_exit};

const RESOLVER: (Ipv4Addr, u16) = (Ipv4Addr::new(10, 0, 2, 3), 53);
const NAME_ERROR: u8 = 3;

fn blocked() -> Vec<Blocked> {
    vec![Blocked {
        name: "statsig.anthropic.com".into(),
        why: Why::BlockedByPreset("claude-code".into()),
    }]
}

fn a_query(id: u16, name: &str) -> Vec<u8> {
    let mut q = id.to_be_bytes().to_vec();
    q.extend_from_slice(&[1, 0, 0, 1, 0, 0, 0, 0, 0, 0]);
    for label in name.split('.') {
        q.push(u8::try_from(label.len()).unwrap());
        q.extend_from_slice(label.as_bytes());
    }
    q.extend_from_slice(&[0, 0, 1, 0, 1]);
    q
}

fn rcode(reply: &[u8]) -> u8 {
    reply[3] & 0x0F
}

fn address(reply: &[u8]) -> Ipv4Addr {
    let o = &reply[reply.len() - 4..];
    Ipv4Addr::new(o[0], o[1], o[2], o[3])
}

#[test]
fn a_blocked_name_does_not_exist_through_any_stream_exit() {
    let (socks, _) = echo_socks5();
    let exits = [
        ("system", Exit::System),
        ("socks5", socks_exit(socks)),
        ("http", Exit::Http(Proxy::new("127.0.0.1", 9, None).unwrap())),
    ];
    for (i, (label, exit)) in exits.into_iter().enumerate() {
        let mut g = Guest::start_blocking(exit, blocked());
        let port = 5300 + u16::try_from(i).unwrap() * 2;
        let (reply, _) = g.ask_udp(port, RESOLVER, &a_query(1, "statsig.anthropic.com"));
        assert_eq!(rcode(&reply), NAME_ERROR, "{label}");
        let (reply, _) = g.ask_udp(port + 1, RESOLVER, &a_query(2, "api.anthropic.com"));
        assert_eq!(rcode(&reply), 0, "{label}: the API host resolves");
        let log = g.logged(&["blocked by preset"]);
        assert!(
            log.lines()
                .any(|l| l.contains(r#""dest":"statsig.anthropic.com""#)
                    && l.contains(r#""reason":"blocked by preset claude-code""#)
                    && l.contains(r#""proto":"dns""#)),
            "{label}: {log}"
        );
        assert!(!log.contains("api.anthropic.com"), "{label}: {log}");
    }
}

#[test]
fn the_api_host_still_goes_through_the_proxy_by_name() {
    let (port, requests) = echo_socks5();
    let mut g = Guest::start_blocking(socks_exit(port), blocked());
    let (reply, _) = g.ask_udp(5310, RESOLVER, &a_query(1, "api.anthropic.com"));
    let h = g.tcp(address(&reply), 443, 41000);
    g.until("the handshake", |g| g.sock(h).may_send());
    assert_eq!(requests.recv().unwrap(), "api.anthropic.com:443");
    // A name under a blocked one is blocked too, and never reaches the proxy.
    let (reply, _) = g.ask_udp(5311, RESOLVER, &a_query(2, "eu.statsig.anthropic.com"));
    assert_eq!(rcode(&reply), NAME_ERROR);
    assert!(requests.try_recv().is_err());
}

/// Reaching a blocked service by address, with its name only in the request: the
/// connection is reset before a byte of it leaves; another name passes.
#[test]
fn a_blocked_name_in_the_first_bytes_ends_the_connection() {
    let (port, events) = echo_socks5();
    let mut g = Guest::start_blocking(socks_exit(port), blocked());
    let somewhere = Ipv4Addr::new(93, 184, 215, 14);
    let ask = |g: &mut Guest, local: u16, host: &str| {
        let h = g.tcp(somewhere, 80, local);
        g.until("the handshake", |g| g.sock(h).may_send());
        let request = format!("GET / HTTP/1.1\r\nHost: {host}\r\n\r\n");
        g.sock(h).send_slice(request.as_bytes()).unwrap();
        (h, request)
    };
    let (h, _) = ask(&mut g, 41100, "Statsig.Anthropic.com");
    g.until("the reset", |g| !g.sock(h).is_open());
    assert_eq!(events.recv().unwrap(), "93.184.215.14:80");
    assert_eq!(
        g.event(&events),
        "reset",
        "the exit's side is reset, nothing echoed"
    );
    let log = g.logged(&[r#""dest":"statsig.anthropic.com:80""#]);
    assert!(log.contains("blocked by preset claude-code"), "{log}");

    let (h, request) = ask(&mut g, 41101, "example.com");
    let mut got = Vec::new();
    g.until("the echo", |g| {
        support::drain(g.sock(h), &mut got);
        got.len() == request.len()
    });
    assert_eq!(got, request.as_bytes());
}
