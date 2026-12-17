//! The guest's packets on their way through the tunnel and back: what may go, the
//! rewrite, the flow log, and the Ethernet frames the guest receives.

use std::sync::Arc;
use std::time::Instant;

use smoltcp::wire::{EthernetFrame, EthernetProtocol};
use tokio::net::UdpSocket;

use super::WgConfig;
use super::flows::Flows;
use super::locate::TunnelLookup;
use super::nat::{self, Headers, ICMP, ICMP_ECHO_REPLY, ICMP_ECHO_REQUEST, Nat, TCP, UDP};
use super::tunnel::{State, Tunnel};
use crate::block::Blocklist;
use crate::dns;
use crate::frame::{Filter, Inbound};
use crate::health::ExitReport;
use crate::local::LocalRoutes;
use crate::locate::{Echo, NotFound, Verified};
use crate::log::{ConnLog, Entry};
use crate::policy;
use crate::why::Why;

const ETHERNET_HEADER: usize = 14;
const TCP_SYN: u8 = 0x02;
const TCP_ACK: u8 = 0x10;
const DNS_PORT: u16 = 53;

/// What becomes of one frame from the guest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// For the local stack: ARP, pings to the gateway, and refusals (it answers a
    /// refused TCP connection with a reset and refused UDP with "unreachable").
    Stack,
    Drop,
    Sent,
}

#[derive(Debug)]
pub struct PacketPath {
    cfg: WgConfig,
    filter: Filter,
    gateway_mac: [u8; 6],
    nat: Nat,
    tunnel: Tunnel,
    flows: Flows,
    label: String,
    state: State,
    blocked: Arc<Blocklist>,
    local: LocalRoutes,
    /// Where the exit is, while that is being asked.
    lookup: Option<TunnelLookup>,
    /// Lookups made so far: each gets another port.
    lookups: u64,
}

impl PacketPath {
    pub fn new(
        cfg: &WgConfig,
        filter: Filter,
        gateway_mac: [u8; 6],
        (blocked, local): (Arc<Blocklist>, LocalRoutes),
    ) -> Self {
        Self {
            nat: Nat::new(filter.guest, cfg.address, cfg.dns[0], cfg.mtu),
            tunnel: Tunnel::new(cfg),
            flows: Flows::new(Instant::now()),
            label: cfg.label(),
            state: State::Connecting,
            cfg: cfg.clone(),
            filter,
            gateway_mac,
            blocked,
            local,
            lookup: None,
            lookups: 0,
        }
    }

    /// Whether a query to the guest's resolver asks for a blocked name, a local
    /// route's, or is malformed/unparseable: then the local resolver refuses or
    /// answers it (and rejects malformed DNS locally with FORMERR/NOTIMP/drop),
    /// and nothing uninspected goes through the tunnel.
    /// TCP/53 queries are never forwarded through the tunnel because they would
    /// bypass per-packet blocklist and `.onion` inspection.
    fn answered_here(&self, h: &Headers, packet: &[u8]) -> bool {
        const UDP_HEADER: usize = 8;
        h.proto == UDP
            && packet
                .get(h.header_len + UDP_HEADER..h.total_len)
                .and_then(dns::queried_name)
                .is_none_or(|name| {
                    self.blocked.check(&name).is_some()
                        || self.local.answers(&name)
                        || policy::is_onion_name(&name)
                })
    }

    pub fn attach(&mut self) {
        self.tunnel.attach();
    }

    pub fn socket(&self) -> Option<Arc<UdpSocket>> {
        self.tunnel.socket()
    }

    /// The tunnel's state for the machine's status.
    pub fn status(&self) -> ExitReport {
        self.state.report()
    }

    /// Why the guest may not send `h` through the tunnel, if it may not. The
    /// configuration's resolvers are allowed for UDP DNS (port 53) only: a
    /// provider's other services on that address (a SOCKS proxy, a router's web page)
    /// and TCP/53 stay blocked.
    fn refusal(&self, h: &Headers) -> Option<Why> {
        let dns = h.proto == UDP && h.ports.is_some_and(|(_, d)| d == DNS_PORT);
        if dns && self.cfg.dns.contains(&h.dst) {
            return None;
        }
        if let Some(why) = policy::check_v4(h.dst) {
            return Some(Why::Policy(why));
        }
        (!self.cfg.allows(h.dst)).then_some(Why::OutsideTunnel)
    }

    /// One frame from the guest.
    pub fn outbound(&mut self, frame: &[u8], log: &ConnLog, now: Instant, pin_block: Option<Why>) -> Verdict {
        let Ok(eth) = EthernetFrame::new_checked(frame) else {
            return Verdict::Drop;
        };
        if eth.ethertype() != EthernetProtocol::Ipv4 || eth.src_addr().0 != self.filter.guest_mac {
            // ARP for our two addresses, and nothing else.
            return match self.filter.classify(frame) {
                Inbound::Stack => Verdict::Stack,
                _ => Verdict::Drop,
            };
        }
        let Some(h) = nat::headers(eth.payload()) else {
            return Verdict::Drop;
        };
        if h.src != self.filter.guest {
            return Verdict::Drop;
        }
        // Pings and their replies pass; ICMP errors the guest would send quote its own
        // address, and nothing else of ICMP is needed: dropped.
        if h.proto == ICMP && !matches!(h.icmp_type, Some(ICMP_ECHO_REQUEST | ICMP_ECHO_REPLY)) {
            return Verdict::Drop;
        }
        let to_resolver = Nat::is_dns(&h);
        // A query that arrives in pieces: only its first piece could be rewritten, so
        // it is dropped (resolvers retry over TCP or smaller).
        if h.fragment && (to_resolver || h.dst == self.filter.dns) {
            return Verdict::Drop;
        }
        let local = h.dst == self.filter.gateway || (h.dst == self.filter.dns && !to_resolver);
        if local || (to_resolver && self.answered_here(&h, eth.payload())) {
            return Verdict::Stack;
        }
        // Block TCP/53 on WireGuard exits so `.onion` and anti-telemetry blocklists
        // cannot be bypassed via `dig +tcp` (smoltcp answers with RST).
        if to_resolver && h.proto == TCP {
            return Verdict::Stack;
        }
        let opens = h.proto != TCP || h.tcp_flags & (TCP_SYN | TCP_ACK) == TCP_SYN;
        let refused = if to_resolver { None } else { self.refusal(&h) };
        if let Some(why) = refused {
            if opens && h.proto != ICMP {
                log.record(&Entry::Refuse {
                    proto: if h.proto == TCP { "tcp" } else { "udp" },
                    dest: &format!("{}:{}", h.dst, h.ports.map_or(0, |p| p.1)),
                    why: &why,
                });
            }
            // A ping to a refused address gets no answer, as on a real network.
            return if h.proto == ICMP {
                Verdict::Drop
            } else {
                Verdict::Stack
            };
        }
        if let Some(why) = pin_block {
            if opens && h.proto != ICMP {
                log.record(&Entry::Refuse {
                    proto: if h.proto == TCP { "tcp" } else { "udp" },
                    dest: &format!("{}:{}", h.dst, h.ports.map_or(0, |p| p.1)),
                    why: &why,
                });
            }
            return if h.proto == ICMP {
                Verdict::Drop
            } else {
                Verdict::Stack
            };
        }
        if let State::Down { why, text } = &self.state
            && opens
        {
            log.record(&Entry::Fail {
                dest: &format!("{}:{}", h.dst, h.ports.map_or(0, |p| p.1)),
                exit: &self.label,
                why,
                reason: text,
                hop: Some(crate::why::Hop::Exit),
            });
            // The guest still wants out: try the tunnel again (rate-limited).
            self.tunnel.wants_out(now);
            return if h.proto == ICMP {
                Verdict::Drop
            } else {
                Verdict::Stack
            };
        }
        if to_resolver {
            self.flows.dns_query();
        } else {
            self.flows.outbound(&h, now, log, &self.label);
        }
        let mut packet = eth.payload()[..h.total_len].to_vec();
        if self.nat.outbound(&mut packet, now).is_none() {
            return Verdict::Drop;
        }
        self.tunnel.send(&packet, now);
        Verdict::Sent
    }

    /// Starts asking `echo` (and independent cross-check providers over HTTPS)
    /// where the exit is, through the tunnel, unless a lookup is already running.
    pub fn locate(&mut self, echo: Echo, seed: u64, tls: Arc<rustls::ClientConfig>) {
        if self.lookup.is_none() {
            self.lookups += 1;
            let seed = seed.wrapping_add(self.lookups);
            self.lookup = Some(TunnelLookup::new(
                self.cfg.address,
                self.cfg.dns[0],
                self.cfg.mtu,
                echo,
                tls,
                seed,
            ));
        }
    }

    /// Cancels any in-flight tunnel lookup so a subsequent [`Self::locate`]
    /// starts a fresh multi-provider probe.
    pub fn cancel_locate(&mut self) {
        self.lookup = None;
    }

    /// What the lookup found, once it is done.
    pub fn located(&mut self, now: Instant) -> Option<Result<Verified, NotFound>> {
        let up = self.tunnel.state(now) == State::Up;
        let tunnel = &mut self.tunnel;
        let found = self.lookup.as_mut()?.poll(now, up, |p| tunnel.send(p, now))?;
        self.lookup = None;
        // A tunnel that is down says why better than the time running out.
        Some(match (found, &self.state) {
            (Err(e), State::Down { why, .. }) if e.why == Why::TimedOut => Err(why.clone().into()),
            (found, _) => found,
        })
    }

    /// Packets from the tunnel, as frames for the guest, onto `to_guest`; the
    /// lookup's own go to it. While `paused` (fail-closed pin gate), non-lookup
    /// inbound packets are dropped so nothing reaches the guest.
    pub fn inbound(&mut self, to_guest: &mut Vec<Vec<u8>>, now: Instant, paused: bool) {
        let (nat, flows, cfg, lookup) = (&mut self.nat, &mut self.flows, &self.cfg, &mut self.lookup);
        let (guest_mac, gateway_mac) = (self.filter.guest_mac, self.gateway_mac);
        self.tunnel.receive(|p| {
            // WireGuard's own rule: a peer may only send from its allowed addresses
            // (checked before an answer takes the address of the resolver asked).
            let Some(h) = nat::headers(p).filter(|h| cfg.allows(h.src)) else {
                return;
            };
            if let Some(l) = lookup.as_mut()
                && l.takes(&h)
            {
                l.receive(&p[..h.total_len]);
                return;
            }
            if paused {
                return;
            }
            let Some(h) = nat.inbound(p, now) else { return };
            flows.inbound(&h, now);
            let mut frame = Vec::with_capacity(ETHERNET_HEADER + h.total_len);
            frame.extend_from_slice(&guest_mac);
            frame.extend_from_slice(&gateway_mac);
            frame.extend_from_slice(&[0x08, 0x00]);
            frame.extend_from_slice(&p[..h.total_len]);
            to_guest.push(frame);
        });
    }

    /// WireGuard's timers, the flow log, and the tunnel's state when it changed.
    pub fn tick(&mut self, log: &ConnLog, now: Instant) -> bool {
        self.tunnel.tick(now);
        self.nat.tick(now);
        self.flows.sweep(now, log);
        let state = self.tunnel.state(now);
        if state == self.state {
            return false;
        }
        log.record(&Entry::Exit {
            exit: &self.label,
            state: &state.report().text,
        });
        self.state = state;
        true
    }
}

#[cfg(test)]
#[path = "path_tests.rs"]
mod tests;
