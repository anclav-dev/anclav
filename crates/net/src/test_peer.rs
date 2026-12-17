//! A WireGuard server for tests (feature `test-peer`): a userspace peer on the host
//! loopback that answers through the tunnel itself — DNS (every name is
//! [`SERVER_IP`], but names under `lan.` are [`LAN_IP`]), HTTP on port 80 (`GET /bytes/<n>` sends n bytes; the address
//! service's page, as for any address), UDP echo on
//! port 7, pings — so tests need no root, no real VPN and no internet.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::missing_panics_doc,
    reason = "test support: failing loudly is the point"
)]

use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant as StdInstant};

use boringtun::noise::{Tunn, TunnResult};
use boringtun::x25519::{PublicKey, StaticSecret};
use smoltcp::iface::{SocketHandle, SocketSet};
use smoltcp::socket::{tcp, udp};
use smoltcp::time::Instant;

/// A fake model provider over HTTPS, for the journal's VM test.
#[path = "test_provider.rs"]
pub mod provider;

/// The location services and public resolvers, for the VM tests.
#[path = "test_world.rs"]
pub mod world;

#[path = "test_peer_tcp.rs"]
mod tcp_forward;

#[path = "test_peer_tls.rs"]
mod tls;

#[path = "test_peer_wire.rs"]
mod wire;

use tls::{HttpsConn, listen_tls, make_tls};
use wire::{Arrivals, Http, answer_udp, base64, http, listen, make_iface, take_arrivals};

/// The address every name resolves to, and where the servers listen.
pub const SERVER_IP: Ipv4Addr = Ipv4Addr::new(203, 0, 113, 80);
/// What the tunnel's resolver answers for names under `lan.`: a private address.
pub const LAN_IP: Ipv4Addr = Ipv4Addr::new(10, 99, 0, 9);
/// The tunnel's resolver: a private address, as many providers use.
pub const PEER_DNS: Ipv4Addr = Ipv4Addr::new(10, 99, 0, 1);
pub const CLIENT_ADDRESS: Ipv4Addr = Ipv4Addr::new(10, 99, 0, 2);
const ECHO_PORT: u16 = 7;
const HTTP_PORT: u16 = 80;
const DNS_PORT: u16 = 53;
const HTTP_SOCKETS: usize = 4;
const HTTPS_SOCKETS: usize = 6;
const BUFFER: usize = 65_536 + 64;
const MTU: usize = 1420;
/// The country the trace page gives every address.
pub const COUNTRY: &str = "NL";
const SERVER_KEY: [u8; 32] = [0x51; 32];
const CLIENT_KEY: [u8; 32] = [0x52; 32];

/// A running test peer; stops when dropped.
pub struct TestPeer {
    pub port: u16,
    ca_der: Vec<u8>,
    seen: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
    /// While set, the peer ignores everything, like an endpoint that went away.
    dark: Arc<AtomicBool>,
    /// Milliseconds every datagram waits before the peer reads it: a far endpoint.
    latency_ms: Arc<AtomicU64>,
}

impl std::fmt::Debug for TestPeer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TestPeer")
            .field("port", &self.port)
            .finish_non_exhaustive()
    }
}

impl TestPeer {
    pub fn start() -> Self {
        Self::start_inner(None)
    }

    /// Starts a test peer that also forwards in-tunnel TCP connections on
    /// `listen_port` to `127.0.0.1:<forward_to>` on the host loopback.
    pub fn start_forwarding(listen_port: u16, forward_to: u16) -> Self {
        Self::start_inner(Some((listen_port, forward_to)))
    }

    fn start_inner(forward: Option<(u16, u16)>) -> Self {
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        socket.set_nonblocking(true).unwrap();
        let port = socket.local_addr().unwrap().port();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let dark = Arc::new(AtomicBool::new(false));
        let latency_ms = Arc::new(AtomicU64::new(0));
        let (ca_der, server_tls) = make_tls();
        let (s, st, dk, lat) = (
            Arc::clone(&seen),
            Arc::clone(&stop),
            Arc::clone(&dark),
            Arc::clone(&latency_ms),
        );
        std::thread::spawn(move || serve(&socket, &s, &st, &dk, &lat, forward, &server_tls));
        Self {
            port,
            ca_der,
            seen,
            stop,
            dark,
            latency_ms,
        }
    }

    /// DER-encoded test CA certificate trusted for in-tunnel HTTPS echo checks.
    pub fn ca_der(&self) -> Vec<u8> {
        self.ca_der.clone()
    }

    /// Makes every datagram to the peer wait this long before it is read.
    pub fn delay(&self, latency: Duration) {
        let ms = u64::try_from(latency.as_millis()).unwrap_or(u64::MAX);
        self.latency_ms.store(ms, Ordering::Relaxed);
    }

    /// Stops answering (`true`) or answers again (`false`).
    pub fn go_dark(&self, dark: bool) {
        self.dark.store(dark, Ordering::Relaxed);
    }

    /// A wg-quick configuration for the client side of this peer.
    pub fn conf(&self) -> String {
        let server_public = PublicKey::from(&StaticSecret::from(SERVER_KEY));
        format!(
            "[Interface]\nPrivateKey = {}\nAddress = {CLIENT_ADDRESS}/32\nDNS = {PEER_DNS}\n\n\
             [Peer]\nPublicKey = {}\nEndpoint = 127.0.0.1:{}\nAllowedIPs = 0.0.0.0/0\n",
            base64(&CLIENT_KEY),
            base64(server_public.as_bytes()),
            self.port
        )
    }

    /// The client's keys and the peer's, for building a configuration directly.
    pub fn keys() -> ([u8; 32], [u8; 32]) {
        (
            CLIENT_KEY,
            *PublicKey::from(&StaticSecret::from(SERVER_KEY)).as_bytes(),
        )
    }

    /// What the peer has served: "dns <name>", "udp <bytes>", "http <path>".
    pub fn seen(&self) -> Vec<String> {
        self.seen.lock().unwrap().clone()
    }
}

impl Drop for TestPeer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn serve(
    socket: &UdpSocket,
    seen: &Mutex<Vec<String>>,
    stop: &AtomicBool,
    dark: &AtomicBool,
    latency_ms: &AtomicU64,
    forward: Option<(u16, u16)>,
    server_tls: &Arc<rustls::ServerConfig>,
) {
    let mut tunn = Tunn::new(
        StaticSecret::from(SERVER_KEY),
        PublicKey::from(&StaticSecret::from(CLIENT_KEY)),
        None,
        None,
        1,
        None,
    );
    let (mut dev, mut iface) = make_iface();
    let mut sockets = SocketSet::new(Vec::new());
    let udp_socket = |port| {
        let buf = || udp::PacketBuffer::new(vec![udp::PacketMetadata::EMPTY; 16], vec![0; 65_536]);
        let mut s = udp::Socket::new(buf(), buf());
        s.bind(port).unwrap();
        s
    };
    let dns = sockets.add(udp_socket(DNS_PORT));
    let echo = sockets.add(udp_socket(ECHO_PORT));
    let mut web = make_web(&mut sockets);
    let mut https = make_https(&mut sockets, server_tls);
    let mut forwarder = forward.map(|(l, t)| tcp_forward::TcpForwarder::new(l, t, &mut sockets));
    let (mut buf, mut rx) = (vec![0u8; BUFFER], vec![0u8; BUFFER]);
    let mut client: Option<SocketAddr> = None;
    let mut last_tick = StdInstant::now();
    let mut arriving = Arrivals::new();
    while !stop.load(Ordering::Relaxed) {
        let mut idle = !take_arrivals(socket, &mut rx, dark, latency_ms, &mut arriving);
        while arriving
            .front()
            .is_some_and(|(due, ..)| *due <= StdInstant::now())
        {
            let Some((_, datagram, from)) = arriving.pop_front() else {
                break;
            };
            client = Some(from);
            let mut r = tunn.decapsulate(Some(from.ip()), &datagram, &mut buf);
            loop {
                match r {
                    TunnResult::WriteToNetwork(d) => {
                        let _ = socket.send_to(d, from);
                        r = tunn.decapsulate(None, &[], &mut buf);
                    }
                    TunnResult::WriteToTunnelV4(p, _) => {
                        dev.rx.push_back(p.to_vec());
                        break;
                    }
                    _ => break,
                }
            }
        }
        iface.poll(Instant::now(), &mut dev, &mut sockets);
        answer_udp(&mut sockets, dns, echo, seen);
        poll_servers(&mut sockets, &mut web, &mut https, server_tls, seen);
        if let Some(fwd) = &mut forwarder
            && fwd.poll(&mut sockets, seen)
        {
            idle = false;
        }
        for _ in 0..1024 {
            if iface.poll_egress(Instant::now(), &mut dev, &mut sockets) == smoltcp::iface::PollResult::None {
                break;
            }
        }
        if let Some(to) = client {
            for p in dev.tx.drain(..) {
                idle = false;
                if let TunnResult::WriteToNetwork(d) = tunn.encapsulate(&p, &mut buf) {
                    let _ = socket.send_to(d, to);
                }
            }
        }
        if last_tick.elapsed() > Duration::from_millis(100) {
            last_tick = StdInstant::now();
            if let (TunnResult::WriteToNetwork(d), Some(to)) = (tunn.update_timers(&mut buf), client) {
                let _ = socket.send_to(d, to);
            }
        }
        if idle {
            std::thread::sleep(Duration::from_micros(200));
        }
    }
}

fn make_web(sockets: &mut SocketSet<'_>) -> Vec<(SocketHandle, Http)> {
    (0..HTTP_SOCKETS)
        .map(|_| {
            let mut s = tcp::Socket::new(
                tcp::SocketBuffer::new(vec![0; 256 * 1024]),
                tcp::SocketBuffer::new(vec![0; 256 * 1024]),
            );
            listen(&mut s);
            (sockets.add(s), Http::default())
        })
        .collect()
}

fn make_https(
    sockets: &mut SocketSet<'_>,
    server_tls: &Arc<rustls::ServerConfig>,
) -> Vec<(SocketHandle, HttpsConn)> {
    (0..HTTPS_SOCKETS)
        .map(|_| {
            let mut s = tcp::Socket::new(
                tcp::SocketBuffer::new(vec![0; 64 * 1024]),
                tcp::SocketBuffer::new(vec![0; 64 * 1024]),
            );
            listen_tls(&mut s);
            (sockets.add(s), HttpsConn::new(server_tls))
        })
        .collect()
}

fn poll_servers(
    sockets: &mut SocketSet<'_>,
    web: &mut [(SocketHandle, Http)],
    https: &mut [(SocketHandle, HttpsConn)],
    server_tls: &Arc<rustls::ServerConfig>,
    seen: &Mutex<Vec<String>>,
) {
    for (h, state) in web {
        let s = sockets.get_mut::<tcp::Socket>(*h);
        if s.state() == tcp::State::Closed {
            *state = Http::default();
            listen(s);
        } else if s.may_send() || s.can_recv() {
            http(s, state, seen);
        }
    }
    for (h, state) in https {
        let s = sockets.get_mut::<tcp::Socket>(*h);
        if s.state() == tcp::State::Closed {
            *state = HttpsConn::new(server_tls);
            listen_tls(s);
        } else if s.may_send() || s.can_recv() {
            state.poll(s, seen);
        }
    }
}
