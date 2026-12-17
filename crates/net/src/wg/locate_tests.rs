//! Unit tests for WireGuard in-tunnel HTTPS multi-provider exit location:
//! strict TLS 1.3/1.2 (never port 80), untrusted/plaintext rejection,
//! 2-provider cross-check, and single-provider HTTP 429 fallback.

use std::collections::HashMap;
use std::io::{Cursor, ErrorKind, Read, Write};
use std::net::{IpAddr, Ipv4Addr};
use std::sync::Arc;
use std::time::{Duration, Instant as StdInstant, SystemTime};

use rustls::{RootCertStore, ServerConfig, ServerConnection};
use smoltcp::iface::{Config as IfaceConfig, Interface, SocketHandle, SocketSet};
use smoltcp::socket::{tcp, udp};
use smoltcp::time::Instant;
use smoltcp::wire::{HardwareAddress, IpAddress, IpCidr, IpListenEndpoint};

use super::*;
use crate::intercept::{Authority, Leaves};
use crate::locate::{ECHO_COUNTRY_IS, ECHO_IPINFO, TLS_PORT, config as tls_config, provider};
use crate::wg::nat::{self, TCP};

const CLIENT_IP: Ipv4Addr = Ipv4Addr::new(10, 66, 0, 2);
const DNS_IP: Ipv4Addr = Ipv4Addr::new(10, 66, 0, 1);
const PEER_IP: Ipv4Addr = Ipv4Addr::new(203, 0, 113, 80);

enum Mode {
    Tls {
        server: Arc<ServerConfig>,
        responses: HashMap<&'static str, &'static str>,
    },
    PlaintextOn443(&'static str),
}

struct MockConn {
    tls: Option<ServerConnection>,
    req: Vec<u8>,
    out: Vec<u8>,
    out_at: usize,
    replied: bool,
}

impl MockConn {
    fn new(mode: &Mode) -> Self {
        let tls = match mode {
            Mode::Tls { server, .. } => Some(ServerConnection::new(Arc::clone(server)).unwrap()),
            Mode::PlaintextOn443(_) => None,
        };
        Self {
            tls,
            req: Vec::new(),
            out: Vec::new(),
            out_at: 0,
            replied: false,
        }
    }

    fn poll(&mut self, sock: &mut tcp::Socket<'_>, mode: &Mode) {
        match mode {
            Mode::PlaintextOn443(page) => {
                if !self.replied && sock.can_recv() {
                    let _ = sock.recv(|b| (b.len(), ()));
                    let _ = sock.send_slice(page.as_bytes());
                    sock.close();
                    self.replied = true;
                }
            }
            Mode::Tls { responses, .. } => {
                let Some(conn) = self.tls.as_mut() else { return };
                while sock.can_recv() && conn.wants_read() {
                    let mut got = 0;
                    let _ = sock.recv(|b| {
                        let mut cur = Cursor::new(b);
                        let n = conn.read_tls(&mut cur).unwrap_or(0);
                        got = n;
                        (n, ())
                    });
                    if got == 0 {
                        break;
                    }
                }
                if conn.process_new_packets().is_err() {
                    sock.abort();
                    return;
                }
                if !self.replied {
                    let mut buf = [0u8; 1024];
                    loop {
                        match conn.reader().read(&mut buf) {
                            Ok(0) => break,
                            Ok(n) => self.req.extend_from_slice(&buf[..n]),
                            Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                            Err(_) => break,
                        }
                    }
                    if self.req.windows(4).any(|w| w == b"\r\n\r\n") {
                        let sni = conn.server_name().unwrap_or("");
                        let page = responses
                            .get(sni)
                            .copied()
                            .unwrap_or("HTTP/1.0 500 Internal Server Error\r\n\r\n");
                        let _ = conn.writer().write_all(page.as_bytes());
                        conn.send_close_notify();
                        self.replied = true;
                    }
                }
                loop {
                    if self.out_at < self.out.len() {
                        if !sock.can_send() {
                            break;
                        }
                        match sock.send_slice(&self.out[self.out_at..]) {
                            Ok(n) if n > 0 => self.out_at += n,
                            _ => break,
                        }
                    } else {
                        self.out.clear();
                        self.out_at = 0;
                        if !conn.wants_write() || !sock.can_send() {
                            break;
                        }
                        if conn.write_tls(&mut self.out).unwrap_or(0) == 0 {
                            break;
                        }
                    }
                }
                if self.replied && !conn.wants_write() && self.out_at >= self.out.len() {
                    sock.close();
                }
            }
        }
    }
}

fn make_tls_pair() -> (Arc<ClientConfig>, Arc<ServerConfig>) {
    let names = ["cloudflare.com", "api.country.is", "ipinfo.io"]
        .into_iter()
        .map(str::to_owned)
        .collect::<Vec<_>>();
    let auth = Arc::new(Authority::new(&names, SystemTime::now()).unwrap());
    let mut roots = RootCertStore::empty();
    roots.add(auth.certificate()).unwrap();
    let client = tls_config(roots).unwrap();
    let server = ServerConfig::builder_with_provider(provider())
        .with_protocol_versions(&[&rustls::version::TLS13])
        .unwrap()
        .with_no_client_auth()
        .with_cert_resolver(Arc::new(Leaves(auth)));
    (client, Arc::new(server))
}

fn answer_dns(q: &[u8]) -> Option<Vec<u8>> {
    let mut i = 12;
    while *q.get(i)? != 0 {
        i += 1 + usize::from(q[i]);
    }
    let mut r = q[..i + 5].to_vec();
    r[2] |= 0x80;
    r[3] = 0x80;
    r[7] = 1;
    r[8..12].fill(0);
    r.extend_from_slice(&[0xC0, 0x0C, 0, 1, 0, 1, 0, 0, 0, 60, 0, 4]);
    r.extend_from_slice(&PEER_IP.octets());
    Some(r)
}

fn run_lookup(lookup: &mut TunnelLookup, mode: &Mode) -> (Result<Verified, NotFound>, Vec<u16>) {
    run_lookup_down_for(lookup, mode, Duration::ZERO)
}

/// Runs `lookup` against the mock providers; for the first `down` the tunnel is
/// not up and its packets wait (as boringtun queues them for a session).
fn run_lookup_down_for(
    lookup: &mut TunnelLookup,
    mode: &Mode,
    down: Duration,
) -> (Result<Verified, NotFound>, Vec<u16>) {
    let mut dev = IpQueues::new(1420);
    let mut iface = Interface::new(IfaceConfig::new(HardwareAddress::Ip), &mut dev, Instant::now());
    iface.update_ip_addrs(|a| {
        let _ = a.push(IpCidr::new(IpAddress::Ipv4(PEER_IP), 32));
    });
    iface.set_any_ip(true);
    let _ = iface.routes_mut().add_default_ipv4_route(PEER_IP);

    let mut sockets = SocketSet::new(Vec::new());
    let buf = || udp::PacketBuffer::new(vec![udp::PacketMetadata::EMPTY; 8], vec![0; 4096]);
    let mut dns_sock = udp::Socket::new(buf(), buf());
    dns_sock.bind(53).unwrap();
    let dns_h = sockets.add(dns_sock);

    let mut servers: Vec<(SocketHandle, MockConn)> = (0..6)
        .map(|_| {
            let mut s = tcp::Socket::new(
                tcp::SocketBuffer::new(vec![0; 64 * 1024]),
                tcp::SocketBuffer::new(vec![0; 64 * 1024]),
            );
            s.listen(IpListenEndpoint {
                addr: None,
                port: TLS_PORT,
            })
            .unwrap();
            (sockets.add(s), MockConn::new(mode))
        })
        .collect();

    let mut tcp_dst_ports = Vec::new();
    let mut settled = None;
    let base = StdInstant::now();
    let mut waiting = Vec::new();
    let down_steps = u64::try_from(down.as_millis() / 10).unwrap();
    for step in 0..400 + down_steps {
        let now = base + Duration::from_millis(step * 10);
        let up = step >= down_steps;
        if let Some(outcome) = lookup.poll(now, up, |p| waiting.push(p.to_vec())) {
            settled = Some(outcome);
            break;
        }
        if !up {
            continue;
        }
        for pkt in std::mem::take(&mut waiting) {
            if let Some(h) = nat::headers(&pkt)
                && h.proto == TCP
                && let Some((_, dst_port)) = h.ports
            {
                tcp_dst_ports.push(dst_port);
            }
            dev.rx.push_back(pkt);
        }
        iface.poll(Instant::now(), &mut dev, &mut sockets);
        {
            let s = sockets.get_mut::<udp::Socket>(dns_h);
            while let Ok((q, meta)) = s.recv() {
                if let Some(ans) = answer_dns(q) {
                    let _ = s.send_slice(&ans, meta);
                }
            }
        }
        for (h, conn) in &mut servers {
            let s = sockets.get_mut::<tcp::Socket>(*h);
            if s.state() == tcp::State::Closed {
                *conn = MockConn::new(mode);
                s.listen(IpListenEndpoint {
                    addr: None,
                    port: TLS_PORT,
                })
                .unwrap();
            } else if s.may_send() || s.can_recv() {
                conn.poll(s, mode);
            }
        }
        for _ in 0..32 {
            if iface.poll_egress(Instant::now(), &mut dev, &mut sockets) == PollResult::None {
                break;
            }
        }
        for pkt in dev.tx.drain(..) {
            if let Some(h) = nat::headers(&pkt)
                && lookup.takes(&h)
            {
                lookup.receive(&pkt);
            }
        }
    }
    (
        settled.expect("TunnelLookup did not settle within 400 steps"),
        tcp_dst_ports,
    )
}

#[test]
fn its_ports_are_above_the_guests_own() {
    for seed in [0, 1, 4535, 4536, u64::MAX] {
        assert!(PORTS.contains(&pick_port(seed)), "{seed}");
    }
    assert_ne!(pick_port(1), pick_port(2));
}

#[test]
fn tunnel_lookup_uses_https_cross_checks_two_providers_and_never_uses_port_80() {
    let (client, server) = make_tls_pair();
    let responses = HashMap::from([
        (
            "cloudflare.com",
            "HTTP/1.0 200 OK\r\n\r\nh=cloudflare.com\nip=203.0.113.7\nloc=NL\n",
        ),
        (
            "api.country.is",
            "HTTP/1.0 200 OK\r\n\r\n{\"ip\":\"203.0.113.7\",\"country\":\"NL\"}",
        ),
    ]);
    let mut lookup = TunnelLookup::new(CLIENT_IP, DNS_IP, 1420, ECHO, client, 7);
    let (outcome, tcp_ports) = run_lookup(&mut lookup, &Mode::Tls { server, responses });
    let verified = outcome.unwrap();
    assert!(verified.cross_checked);
    assert_eq!(verified.observations.len(), 2);
    assert_eq!(verified.located.ip, IpAddr::from([203, 0, 113, 7]));
    assert_eq!(verified.located.country.as_deref(), Some("NL"));
    assert!(!tcp_ports.is_empty());
    assert!(
        tcp_ports.iter().all(|&p| p == TLS_PORT),
        "all TCP packets must target 443, got: {tcp_ports:?}"
    );
}

#[test]
fn tunnel_lookup_rejects_untrusted_tls_and_plaintext_without_port_80_fallback() {
    let (_trusted, server) = make_tls_pair();
    let untrusted = tls_config(RootCertStore::empty()).unwrap();
    let responses = HashMap::from([
        (
            "cloudflare.com",
            "HTTP/1.0 200 OK\r\n\r\nh=cloudflare.com\nip=203.0.113.7\nloc=NL\n",
        ),
        (
            "api.country.is",
            "HTTP/1.0 200 OK\r\n\r\n{\"ip\":\"203.0.113.7\",\"country\":\"NL\"}",
        ),
        (
            "ipinfo.io",
            "HTTP/1.0 200 OK\r\n\r\n{\"ip\":\"203.0.113.7\",\"country\":\"NL\"}",
        ),
    ]);
    let mut lookup = TunnelLookup::new(CLIENT_IP, DNS_IP, 1420, ECHO, Arc::clone(&untrusted), 11);
    let (outcome, tcp_ports) = run_lookup(&mut lookup, &Mode::Tls { server, responses });
    assert_eq!(outcome.unwrap_err().why, Why::EchoUntrusted);
    assert!(tcp_ports.iter().all(|&p| p == TLS_PORT));

    // A MITM returning plaintext HTTP on port 443 is refused as EchoUntrusted.
    let (client, _) = make_tls_pair();
    let mut plain_lookup = TunnelLookup::with_providers(CLIENT_IP, DNS_IP, 1420, vec![ECHO], client, 19);
    let (plain_out, plain_ports) = run_lookup(
        &mut plain_lookup,
        &Mode::PlaintextOn443("HTTP/1.0 200 OK\r\n\r\nip=203.0.113.7\nloc=NL\n"),
    );
    assert_eq!(plain_out.unwrap_err().why, Why::EchoUntrusted);
    assert!(plain_ports.iter().all(|&p| p == TLS_PORT));
}

#[test]
fn tunnel_lookup_falls_back_cleanly_on_single_provider_429() {
    let (client, server) = make_tls_pair();
    let responses = HashMap::from([
        (
            "cloudflare.com",
            "HTTP/1.0 200 OK\r\n\r\nh=cloudflare.com\nip=198.51.100.42\nloc=DE\n",
        ),
        ("api.country.is", "HTTP/1.1 429 Too Many Requests\r\n\r\n{}"),
        (
            "ipinfo.io",
            "HTTP/1.0 200 OK\r\n\r\n{\"ip\":\"198.51.100.42\",\"country\":\"DE\"}",
        ),
    ]);
    let mut lookup = TunnelLookup::with_providers(
        CLIENT_IP,
        DNS_IP,
        1420,
        vec![ECHO, ECHO_COUNTRY_IS, ECHO_IPINFO],
        client,
        29,
    );
    let (outcome, tcp_ports) = run_lookup(&mut lookup, &Mode::Tls { server, responses });
    let verified = outcome.unwrap();
    assert!(verified.cross_checked);
    assert_eq!(verified.observations.len(), 2);
    assert_eq!(verified.located.ip, IpAddr::from([198, 51, 100, 42]));
    assert_eq!(verified.located.country.as_deref(), Some("DE"));
    assert!(tcp_ports.iter().all(|&p| p == TLS_PORT));
}

#[test]
fn a_tunnel_slow_to_come_up_spends_none_of_the_providers_time() {
    let (client, server) = make_tls_pair();
    let responses = HashMap::from([
        (
            "ipinfo.io",
            "HTTP/1.0 200 OK\r\n\r\n{\"ip\":\"203.0.113.7\",\"country\":\"NL\"}",
        ),
        (
            "api.country.is",
            "HTTP/1.0 200 OK\r\n\r\n{\"ip\":\"203.0.113.7\",\"country\":\"NL\"}",
        ),
    ]);
    let mut lookup = TunnelLookup::new(CLIENT_IP, DNS_IP, 1420, ECHO, client, 23);
    // Longer than the DNS and provider timeouts: a first handshake WireGuard retried.
    let down = Duration::from_secs(6);
    let (outcome, _) = run_lookup_down_for(&mut lookup, &Mode::Tls { server, responses }, down);
    let verified = outcome.unwrap();
    assert!(
        verified.cross_checked,
        "both first providers answer once it is up"
    );
    assert_eq!(verified.observations.len(), 2);
}
