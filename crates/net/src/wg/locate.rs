//! The exit's address asked through a WireGuard tunnel (`crate::locate`):
//! an HTTPS client of the host's own (smoltcp on IP packets + `rustls` TLS
//! 1.3/1.2 with Mozilla roots) at the tunnel's address, cross-checking across
//! independent providers over the tunnel. The rewrite between the guest and
//! the tunnel keeps ports, so this client takes ports above the guest's
//! ephemeral range (Linux's 32768–60999) and never falls back to plaintext 80.

#[path = "locate_probe.rs"]
mod probe;

use std::collections::VecDeque;
use std::net::Ipv4Addr;
use std::ops::RangeInclusive;
use std::sync::Arc;
use std::time::{Duration, Instant as StdInstant};

use rustls::ClientConfig;
use smoltcp::iface::{Config, Interface, PollResult, SocketSet};
use smoltcp::phy::{self, DeviceCapabilities, Medium};
use smoltcp::time::Instant;
use smoltcp::wire::{HardwareAddress, IpAddress, IpCidr};

use self::probe::{ProbeIds, TlsProbe};
use super::nat::Headers;
use crate::Why;
use crate::locate::{
    ECHO, Echo, LOCATE_TIMEOUT, Located, NotFound, PROVIDERS, TRANSIENT_RETRY_BACKOFF, Verified,
    build_verified, pair_settled,
};

/// The client's own ports: none of them is one the guest picks by itself.
const PORTS: RangeInclusive<u16> = 61_000..=65_535;
/// Segments sent per poll at most.
const EGRESS_PASSES: usize = 32;

/// IP packets into and out of a smoltcp interface.
#[derive(Debug)]
pub(crate) struct IpQueues {
    pub rx: VecDeque<Vec<u8>>,
    pub tx: Vec<Vec<u8>>,
    mtu: usize,
}

impl IpQueues {
    pub fn new(mtu: usize) -> Self {
        Self {
            rx: VecDeque::new(),
            tx: Vec::new(),
            mtu,
        }
    }
}

pub(crate) struct Rx(Vec<u8>);
pub(crate) struct Tx<'a>(&'a mut Vec<Vec<u8>>);

impl phy::RxToken for Rx {
    fn consume<R, F: FnOnce(&[u8]) -> R>(self, f: F) -> R {
        f(&self.0)
    }
}

impl phy::TxToken for Tx<'_> {
    fn consume<R, F: FnOnce(&mut [u8]) -> R>(self, len: usize, f: F) -> R {
        let mut b = vec![0u8; len];
        let r = f(&mut b);
        self.0.push(b);
        r
    }
}

impl phy::Device for IpQueues {
    type RxToken<'a> = Rx;
    type TxToken<'a> = Tx<'a>;
    fn receive(&mut self, _: Instant) -> Option<(Rx, Tx<'_>)> {
        let p = self.rx.pop_front()?;
        Some((Rx(p), Tx(&mut self.tx)))
    }
    fn transmit(&mut self, _: Instant) -> Option<Tx<'_>> {
        Some(Tx(&mut self.tx))
    }
    fn capabilities(&self) -> DeviceCapabilities {
        let mut c = DeviceCapabilities::default();
        c.medium = Medium::Ip;
        c.max_transmission_unit = self.mtu;
        c
    }
}

/// Multi-provider HTTPS exit lookup running inside a WireGuard tunnel.
pub struct TunnelLookup {
    iface: Interface,
    dev: IpQueues,
    sockets: SocketSet<'static>,
    dns: Ipv4Addr,
    tls: Arc<ClientConfig>,
    providers: Vec<Echo>,
    next_provider: usize,
    active: Vec<TlsProbe>,
    observations: Vec<Located>,
    first_err: Option<NotFound>,
    retry_queue: Vec<Echo>,
    retry_at: Option<StdInstant>,
    port_cursor: u64,
    next_tx_id: u16,
    until: StdInstant,
    /// Time the tunnel was not up while this lookup ran. The probes' own clock
    /// is the real one minus it: their DNS and provider timeouts measure the
    /// providers, never a handshake WireGuard retries only every 5 s (packets
    /// wait in boringtun meanwhile). [`Self::until`] stays on the real clock.
    held: Duration,
    last_poll: StdInstant,
}

impl std::fmt::Debug for TunnelLookup {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TunnelLookup")
            .field("active", &self.active.len())
            .field("observations", &self.observations.len())
            .finish_non_exhaustive()
    }
}

/// A port of [`PORTS`], different from one probe to the next.
fn pick_port(seed: u64) -> u16 {
    let span = u64::from(PORTS.end() - PORTS.start()) + 1;
    PORTS.start() + u16::try_from(seed % span).unwrap_or(0)
}

impl TunnelLookup {
    /// Opens an HTTPS multi-provider lookup from `address` through the tunnel,
    /// resolving provider names via `dns` (the tunnel's resolver) and verifying
    /// TLS certificates against `tls` (Mozilla roots in production).
    pub fn new(
        address: Ipv4Addr,
        dns: Ipv4Addr,
        mtu: u16,
        echo: Echo,
        tls: Arc<ClientConfig>,
        seed: u64,
    ) -> Self {
        let providers = if echo == ECHO {
            PROVIDERS.to_vec()
        } else {
            vec![echo]
        };
        Self::with_providers(address, dns, mtu, providers, tls, seed)
    }

    pub(crate) fn with_providers(
        address: Ipv4Addr,
        dns: Ipv4Addr,
        mtu: u16,
        providers: Vec<Echo>,
        tls: Arc<ClientConfig>,
        seed: u64,
    ) -> Self {
        let mut dev = IpQueues::new(usize::from(mtu));
        let mut config = Config::new(HardwareAddress::Ip);
        config.random_seed = seed;
        let mut iface = Interface::new(config, &mut dev, Instant::now());
        iface.update_ip_addrs(|a| {
            let _ = a.push(IpCidr::new(IpAddress::Ipv4(address), 32));
        });
        // Everything leaves through the tunnel: the route only has to exist.
        let _ = iface.routes_mut().add_default_ipv4_route(address);
        let now = StdInstant::now();
        let tx_seed = u16::try_from(seed & 0xFFFF).unwrap_or(1).max(1);
        let mut lookup = Self {
            iface,
            dev,
            sockets: SocketSet::new(Vec::new()),
            dns,
            tls,
            providers,
            next_provider: 0,
            active: Vec::new(),
            observations: Vec::new(),
            first_err: None,
            retry_queue: Vec::new(),
            retry_at: None,
            port_cursor: seed,
            next_tx_id: tx_seed,
            until: now + LOCATE_TIMEOUT,
            held: Duration::ZERO,
            last_poll: now,
        };
        let initial = lookup.providers.len().min(2);
        for _ in 0..initial {
            if let Some(echo) = lookup.providers.get(lookup.next_provider).copied() {
                lookup.next_provider += 1;
                lookup.launch(echo, false, now);
            }
        }
        lookup
    }

    fn alloc_ids(&mut self) -> ProbeIds {
        let dns_port = pick_port(self.port_cursor);
        self.port_cursor = self.port_cursor.wrapping_add(1);
        let tcp_port = pick_port(self.port_cursor);
        self.port_cursor = self.port_cursor.wrapping_add(1);
        let tx_id = self.next_tx_id;
        self.next_tx_id = self.next_tx_id.wrapping_add(1).max(1);
        ProbeIds {
            dns_port,
            tcp_port,
            tx_id,
        }
    }

    fn launch(&mut self, echo: Echo, retried: bool, now: StdInstant) {
        let ids = self.alloc_ids();
        match TlsProbe::start(
            &mut self.iface,
            &mut self.sockets,
            echo,
            self.dns,
            Arc::clone(&self.tls),
            ids,
            retried,
            now,
        ) {
            Ok(probe) => self.active.push(probe),
            Err(nf) => self.record_error(nf),
        }
    }

    fn record_error(&mut self, nf: NotFound) {
        if self.first_err.is_none() || nf.why == Why::EchoUntrusted {
            self.first_err = Some(nf);
        }
    }

    /// Whether a packet from the tunnel belongs to any active DNS or HTTPS probe.
    pub fn takes(&self, h: &Headers) -> bool {
        self.active.iter().any(|p| p.takes(h))
    }

    pub fn receive(&mut self, packet: &[u8]) {
        self.dev.rx.push_back(packet.to_vec());
    }

    /// Moves the lookup on; its packets for the tunnel go to `send`. While
    /// `tunnel_up` is false the probes' clock stands still.
    /// Returns `Some(Ok(Verified))` with `cross_checked: true` once at least
    /// two independent HTTPS providers agree, or `Some(Err(NotFound))` on failure.
    pub fn poll(
        &mut self,
        now: StdInstant,
        tunnel_up: bool,
        mut send: impl FnMut(&[u8]),
    ) -> Option<Result<Verified, NotFound>> {
        if !tunnel_up {
            self.held += now.saturating_duration_since(self.last_poll);
        }
        self.last_poll = now;
        let probe_now = now.checked_sub(self.held).unwrap_or(now);
        self.iface.poll(Instant::now(), &mut self.dev, &mut self.sockets);

        let active = std::mem::take(&mut self.active);
        let mut remaining = Vec::with_capacity(active.len());
        for mut probe in active {
            match probe.poll(&mut self.iface, &mut self.sockets, probe_now) {
                Some(Ok(loc)) => self.observations.push(loc),
                Some(Err(nf)) => {
                    if !probe.retried && nf.is_transient_http() {
                        self.retry_queue.push(probe.echo);
                    }
                    self.record_error(nf);
                }
                None => remaining.push(probe),
            }
        }
        self.active = remaining;

        if pair_settled(&self.observations) {
            self.abort_all();
            self.flush(&mut send);
            return Some(Ok(build_verified(std::mem::take(&mut self.observations))));
        }

        if self.active.is_empty() {
            if self.next_provider < self.providers.len() && self.observations.len() < 3 {
                let echo = self.providers[self.next_provider];
                self.next_provider += 1;
                self.launch(echo, false, probe_now);
            } else if !self.retry_queue.is_empty()
                && (self.observations.len() < 2 || self.observations.iter().all(|o| o.country.is_none()))
            {
                let due = *self.retry_at.get_or_insert(probe_now + TRANSIENT_RETRY_BACKOFF);
                if probe_now >= due {
                    self.retry_at = None;
                    let retries = std::mem::take(&mut self.retry_queue);
                    for echo in retries {
                        self.launch(echo, true, probe_now);
                    }
                }
            } else {
                self.flush(&mut send);
                return Some(self.finish(Why::Unreachable));
            }
        }

        if now >= self.until {
            self.abort_all();
            self.flush(&mut send);
            return Some(self.finish(Why::TimedOut));
        }

        self.flush(&mut send);
        None
    }

    fn abort_all(&mut self) {
        for mut probe in self.active.drain(..) {
            probe.abort(&mut self.sockets);
        }
    }

    fn flush(&mut self, send: &mut impl FnMut(&[u8])) {
        for _ in 0..EGRESS_PASSES {
            if self
                .iface
                .poll_egress(Instant::now(), &mut self.dev, &mut self.sockets)
                == PollResult::None
            {
                break;
            }
        }
        for p in self.dev.tx.drain(..) {
            send(&p);
        }
    }

    fn finish(&mut self, fallback: Why) -> Result<Verified, NotFound> {
        if self.observations.is_empty() {
            Err(self.first_err.take().unwrap_or_else(|| fallback.into()))
        } else {
            Ok(build_verified(std::mem::take(&mut self.observations)))
        }
    }
}

#[cfg(test)]
#[path = "locate_tests.rs"]
mod tests;
