//! The tunnel itself: boringtun's WireGuard state and the host's UDP socket to the
//! peer. The endpoint's name is looked up again every minute, and the socket is
//! opened again after a send fails, so a change of the host's network (Wi-Fi to
//! cable, a new address) only costs a handshake.

use std::hash::BuildHasher;
use std::io::ErrorKind;
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use boringtun::noise::errors::WireGuardError;
use boringtun::noise::{Tunn, TunnResult};
use boringtun::x25519::{PublicKey, StaticSecret};
use tokio::net::UdpSocket;

use super::WgConfig;
use crate::health::ExitReport;
use crate::why::{Hop, Why};

/// Room for any datagram plus WireGuard's header and tag.
const BUFFER: usize = 65_536 + 64;
/// How often the endpoint's name is looked up again.
const RESOLVE_EVERY: Duration = Duration::from_secs(60);
/// A session older than this is no longer used (WireGuard's `REJECT_AFTER_TIME`).
const SESSION_LIFETIME: Duration = Duration::from_secs(180);
/// Without a session for this long after trying, the tunnel counts as down and
/// the guest's new connections are refused at once instead of hanging.
const GRACE: Duration = Duration::from_secs(5);
/// After WireGuard gave up (90 s without an answer), a new handshake after this
/// long, doubling up to [`RETRY_MAX`]. Within those 90 s boringtun sends the
/// handshake again every 5 s itself; starting one of our own then would throw away
/// one that is still on its way.
const RETRY_FIRST: Duration = Duration::from_secs(3);
const RETRY_MAX: Duration = Duration::from_secs(30);
/// Without anything from the guest for this long, a dead tunnel is left alone until
/// the guest sends again.
const QUIET: Duration = Duration::from_secs(5 * 60);
/// WireGuard message type bytes (low byte of the little-endian `u32` type field) and minimum data size.
const WG_HANDSHAKE_INIT: u8 = 1;
const WG_HANDSHAKE_RESP: u8 = 2;
const WG_COOKIE_REPLY: u8 = 3;
const WG_DATA: u8 = 4;
const WG_DATA_MIN_LEN: usize = 32;

/// How the tunnel stands, as the person is told.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    Up,
    /// No session, and nothing waiting for one (a quiet tunnel without keepalive).
    Idle,
    Connecting,
    /// `text`: the log's English, with the system's words.
    Down {
        why: Why,
        text: String,
    },
}

impl State {
    pub fn report(&self) -> ExitReport {
        let (text, down) = match self {
            Self::Up => ("tunnel up".into(), None),
            Self::Idle => ("tunnel idle".into(), None),
            Self::Connecting => ("tunnel connecting".into(), None),
            Self::Down { why, text } => (format!("tunnel down: {text}"), Some(why.clone())),
        };
        let hop = down.as_ref().map(|_| Hop::Exit);
        ExitReport {
            text,
            down,
            hop,
            pin_mismatch: None,
        }
    }
}

/// Where packets for the peer go.
#[derive(Debug)]
struct Wire {
    socket: Option<Arc<UdpSocket>>,
    /// What the endpoint's name resolves to (or its address).
    endpoint: Arc<Mutex<Option<SocketAddr>>>,
    /// Where the peer last sent an authenticated packet from: WireGuard follows a
    /// peer that moved, and so do we.
    roamed: Option<(SocketAddr, Instant)>,
    /// Why packets cannot leave, with the log's English.
    broken: Option<(Why, String)>,
}

impl Wire {
    fn endpoint(&self) -> Option<SocketAddr> {
        if let Some((addr, at)) = self.roamed
            && at.elapsed() < SESSION_LIFETIME
        {
            return Some(addr);
        }
        *self.endpoint.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Opens the socket for the endpoint's family when there is none.
    fn socket_for(&mut self, to: SocketAddr) -> Option<Arc<UdpSocket>> {
        if self
            .socket
            .as_ref()
            .is_some_and(|s| s.local_addr().is_ok_and(|a| a.is_ipv4() == to.is_ipv4()))
        {
            return self.socket.clone();
        }
        let any: SocketAddr = if to.is_ipv4() {
            ([0, 0, 0, 0], 0).into()
        } else {
            ([0u16; 8], 0).into()
        };
        let socket = std::net::UdpSocket::bind(any)
            .and_then(|s| s.set_nonblocking(true).map(|()| s))
            .and_then(UdpSocket::from_std);
        match socket {
            Ok(s) => self.socket = Some(Arc::new(s)),
            Err(e) => self.broken = Some((Why::TunnelSocket, format!("{}: {e}", Why::TunnelSocket))),
        }
        self.socket.clone()
    }

    fn send(&mut self, data: &[u8]) {
        let Some(to) = self.endpoint() else {
            self.broken = Some((Why::EndpointUnresolved, Why::EndpointUnresolved.to_string()));
            return;
        };
        let Some(socket) = self.socket_for(to) else { return };
        // Straight to the socket: tokio's `try_send_to` refuses a fresh socket until
        // its reactor has seen it writable, which would lose the first handshake.
        match socket2::SockRef::from(socket.as_ref()).send_to(data, &to.into()) {
            Ok(_) => self.broken = None,
            Err(e) if e.kind() == ErrorKind::WouldBlock => {}
            // The host's network changed under the socket: a new one next time.
            Err(e) => {
                let why = Why::EndpointUnreachable;
                self.broken = Some((why.clone(), format!("{why}: {e}")));
                self.socket = None;
            }
        }
    }
}

pub struct Tunnel {
    tunn: Tunn,
    wire: Wire,
    endpoint_name: (String, u16),
    buf: Vec<u8>,
    rx: Vec<u8>,
    /// Since when packets wait for a session that has not come.
    waiting_since: Option<Instant>,
    /// When a handshake was last started by us, for retries while down.
    last_attempt: Option<Instant>,
    /// The wait before our next handshake once WireGuard gave up.
    backoff: Duration,
    /// WireGuard gave up on the last handshake (it says so on every timer tick).
    expired: bool,
    /// When the guest last sent something through the tunnel.
    last_traffic: Instant,
    /// Background DNS refresh task for hostname endpoints; aborted on drop.
    resolver: Option<tokio::task::AbortHandle>,
}

impl Drop for Tunnel {
    fn drop(&mut self) {
        if let Some(handle) = self.resolver.take() {
            handle.abort();
        }
    }
}

impl std::fmt::Debug for Tunnel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tunnel")
            .field("endpoint", &self.endpoint_name)
            .finish_non_exhaustive()
    }
}

impl Tunnel {
    pub fn new(cfg: &WgConfig) -> Self {
        // The index only has to differ between tunnels of one peer.
        let index = std::collections::hash_map::RandomState::new().hash_one(std::process::id());
        let tunn = Tunn::new(
            StaticSecret::from(cfg.keys.private_key),
            PublicKey::from(cfg.keys.peer_public_key),
            cfg.keys.preshared_key,
            cfg.keepalive_s,
            u32::try_from(index & 0x00FF_FFFF).unwrap_or(0),
            None,
        );
        let literal = cfg
            .endpoint
            .0
            .parse::<IpAddr>()
            .ok()
            .map(|ip| SocketAddr::new(ip, cfg.endpoint.1));
        Self {
            tunn,
            wire: Wire {
                socket: None,
                endpoint: Arc::new(Mutex::new(literal)),
                roamed: None,
                broken: None,
            },
            last_attempt: None,
            backoff: RETRY_FIRST,
            expired: false,
            last_traffic: Instant::now(),
            endpoint_name: cfg.endpoint.clone(),
            buf: vec![0; BUFFER],
            rx: vec![0; BUFFER],
            waiting_since: None,
            resolver: None,
        }
    }

    /// Opens the socket, starts looking up the endpoint's name and shakes hands at
    /// once, so the machine's status says whether the tunnel works before the guest
    /// sends anything. Needs the runtime.
    pub fn attach(&mut self) {
        let likely: SocketAddr = self.wire.endpoint().unwrap_or(([0, 0, 0, 0], 0).into());
        self.wire.socket_for(likely);
        let now = Instant::now();
        self.waiting_since = Some(now);
        self.last_attempt = Some(now);
        self.last_traffic = now;
        if let TunnResult::WriteToNetwork(d) = self.tunn.format_handshake_initiation(&mut self.buf, false) {
            self.wire.send(d);
        }
        if self.endpoint_name.0.parse::<IpAddr>().is_ok() {
            return;
        }
        if let Some(prev) = self.resolver.take() {
            prev.abort();
        }
        let slot = Arc::clone(&self.wire.endpoint);
        let (host, port) = self.endpoint_name.clone();
        let handle = tokio::spawn(async move {
            loop {
                if let Ok(addrs) = tokio::net::lookup_host((host.as_str(), port)).await {
                    let addrs: Vec<SocketAddr> = addrs.collect();
                    let pick = addrs.iter().find(|a| a.is_ipv4()).or(addrs.first()).copied();
                    if pick.is_some() {
                        *slot.lock().unwrap_or_else(PoisonError::into_inner) = pick;
                    }
                }
                tokio::time::sleep(RESOLVE_EVERY).await;
            }
        });
        self.resolver = Some(handle.abort_handle());
    }

    pub fn socket(&self) -> Option<Arc<UdpSocket>> {
        self.wire.socket.clone()
    }

    fn up(&self) -> bool {
        self.tunn
            .time_since_last_handshake()
            .is_some_and(|t| t < SESSION_LIFETIME)
    }

    pub fn state(&self, now: Instant) -> State {
        if self.up() {
            return State::Up;
        }
        let Some(since) = self.waiting_since else {
            return State::Idle;
        };
        if now.duration_since(since) <= GRACE {
            return State::Connecting;
        }
        let (why, text) = self.wire.broken.clone().unwrap_or_else(|| {
            let (host, port) = &self.endpoint_name;
            (Why::NoAnswer, format!("no answer from {host}:{port}"))
        });
        State::Down { why, text }
    }

    /// Sends one IP packet to the peer (queued by boringtun until a session exists).
    pub fn send(&mut self, packet: &[u8], now: Instant) {
        self.last_traffic = now;
        if !self.up() && self.waiting_since.is_none() {
            self.waiting_since = Some(now);
        }
        if let TunnResult::WriteToNetwork(d) = self.tunn.encapsulate(packet, &mut self.buf) {
            self.wire.send(d);
        }
    }

    /// Reads what the peer sent; each IPv4 packet for the guest goes to `deliver`.
    pub fn receive(&mut self, mut deliver: impl FnMut(&mut [u8])) {
        let Some(socket) = self.wire.socket.clone() else {
            return;
        };
        loop {
            let Ok((n, from)) = socket.try_recv_from(&mut self.rx) else {
                return;
            };
            // Empty datagrams make boringtun flush queued packets without authentication.
            if n == 0 {
                continue;
            }
            let in_type = self.rx[0];
            let mut result = self
                .tunn
                .decapsulate(Some(from.ip()), &self.rx[..n], &mut self.buf);
            // Rate-limited handshakes yield CookieReply (type 3) before auth:
            // reply directly to `from`, never flush queued packets or roam.
            if let TunnResult::WriteToNetwork(reply) = &result
                && reply.first() == Some(&WG_COOKIE_REPLY)
            {
                let _ = socket2::SockRef::from(socket.as_ref()).send_to(reply.as_ref(), &from.into());
                continue;
            }
            // Only peer-authenticated packets roam; incoming CookieReply (type 3)
            // is keyed only by the peer's public key and must never update `roamed`.
            let authentic = match &result {
                TunnResult::WriteToTunnelV4(..) | TunnResult::WriteToTunnelV6(..) => true,
                TunnResult::Done => in_type == WG_DATA && n >= WG_DATA_MIN_LEN,
                TunnResult::WriteToNetwork(_) => matches!(in_type, WG_HANDSHAKE_INIT | WG_HANDSHAKE_RESP),
                TunnResult::Err(_) => false,
            };
            if authentic {
                self.wire.roamed = Some((from, Instant::now()));
            }
            loop {
                match result {
                    // Handshake answers, then any packets that waited for the session.
                    TunnResult::WriteToNetwork(d) => {
                        self.wire.send(d);
                        result = self.tunn.decapsulate(None, &[], &mut self.buf);
                    }
                    TunnResult::WriteToTunnelV4(p, _) => {
                        deliver(p);
                        break;
                    }
                    TunnResult::WriteToTunnelV6(..) | TunnResult::Done | TunnResult::Err(_) => break,
                }
            }
            if self.up() {
                self.waiting_since = None;
            }
        }
    }

    /// Handshake retries, rekeying and keepalives, on WireGuard's own timers. After
    /// its 90 s of trying, boringtun gives up until something is sent, and a tunnel
    /// that is down refuses the guest's traffic before it gets there: so while the
    /// guest is still around, a new handshake follows, less often each time.
    pub fn tick(&mut self, now: Instant) {
        match self.tunn.update_timers(&mut self.buf) {
            TunnResult::WriteToNetwork(d) => self.wire.send(d),
            TunnResult::Err(WireGuardError::ConnectionExpired) => self.expired = true,
            _ => {}
        }
        if self.up() {
            self.expired = false;
            self.backoff = RETRY_FIRST;
        } else if self.waiting_since.is_some() && now.duration_since(self.last_traffic) < QUIET {
            self.retry(now);
        }
    }

    /// The guest tried to send while the tunnel is down: it is still around, so a
    /// handshake may follow.
    pub fn wants_out(&mut self, now: Instant) {
        self.last_traffic = now;
        self.retry(now);
    }

    /// Starts a handshake if WireGuard gave up and the back-off has passed; never
    /// while one is on its way.
    fn retry(&mut self, now: Instant) {
        let due = self
            .last_attempt
            .is_none_or(|at| now.duration_since(at) >= self.backoff);
        if !self.expired || !due {
            return;
        }
        if let TunnResult::WriteToNetwork(d) = self.tunn.format_handshake_initiation(&mut self.buf, false) {
            self.last_attempt = Some(now);
            self.backoff = (self.backoff * 2).min(RETRY_MAX);
            self.expired = false;
            self.wire.send(d);
        }
    }
}

#[cfg(test)]
#[path = "tunnel_tests.rs"]
mod tests;
