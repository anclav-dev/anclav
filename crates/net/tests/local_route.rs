//! A local route (ADR 0016) end to end without a VM: its name resolves to the
//! gateway, a connection to the gateway at its port reaches a server on the host's
//! loopback, without an exit, and nothing else of the host does.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test helpers fail the test on purpose"
)]

mod support;

use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener};

use anclav_net::{Exit, LocalRoute, LocalRoutes};

use support::{GATEWAY, Guest};

/// A server on the host's loopback that answers each connection's first bytes
/// with "seen " and those bytes.
fn host_server() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for mut c in listener.incoming().flatten() {
            let mut buf = [0u8; 64];
            let n = c.read(&mut buf).unwrap_or(0);
            let _ = c.write_all(&[b"seen ", &buf[..n]].concat());
        }
    });
    port
}

fn query(name: &str) -> Vec<u8> {
    let mut q = vec![0x12, 0x34, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0];
    for label in name.split('.') {
        q.push(u8::try_from(label.len()).unwrap());
        q.extend_from_slice(label.as_bytes());
    }
    q.extend_from_slice(&[0, 0, 1, 0, 1]);
    q
}

#[test]
fn a_routes_name_and_port_reach_the_hosts_server_and_nothing_else_does() {
    let port = host_server();
    let routes = LocalRoutes::new(vec![LocalRoute {
        name: "stub.models.internal".into(),
        port,
        to: format!("127.0.0.1:{port}").parse().unwrap(),
    }]);
    let mut g = Guest::start_with(Exit::None, Vec::new(), routes.clone());

    let (answer, _) = g.ask_udp(
        5353,
        (Ipv4Addr::new(10, 0, 2, 3), 53),
        &query("stub.models.internal"),
    );
    assert!(answer.ends_with(&GATEWAY.octets()), "{answer:?}");

    let h = g.tcp(GATEWAY, port, 40001);
    g.until("the handshake", |g| g.sock(h).may_send());
    g.sock(h).send_slice(b"hello").unwrap();
    let mut got = Vec::new();
    g.until("the answer", |g| {
        support::drain(g.sock(h), &mut got);
        got == b"seen hello"
    });
    g.sock(h).close();
    let log = g.logged(&["\"close\""]);
    assert!(
        log.contains(&format!(r#""dest":"stub.models.internal:{port}""#)),
        "{log}"
    );
    assert!(
        log.contains(&format!(r#""exit":"local 127.0.0.1:{port}""#)),
        "{log}"
    );

    // Another port of the gateway, and the route once it is taken away: refused.
    let other = g.tcp(GATEWAY, port.wrapping_add(1), 40002);
    g.until("the reset", |g| !g.sock(other).is_open());
    routes.set(Vec::new());
    let gone = g.tcp(GATEWAY, port, 40003);
    g.until("the reset", |g| !g.sock(gone).is_open());
}
