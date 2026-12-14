//! Address rewriting between the guest's network and the tunnel, on raw IPv4
//! packets. One guest, one tunnel address: a 1:1 rewrite, no port mapping. Neither
//! the guest's 10.0.2.15 leaves nor the tunnel's address reaches the guest — also
//! not inside the packet an ICMP error quotes.

mod packet;
#[cfg(test)]
mod tests;

use std::collections::{HashMap, VecDeque};
use std::net::Ipv4Addr;
use std::time::{Duration, Instant};

use packet::ICMP_ERRORS;
pub use packet::{Headers, ICMP, ICMP_ECHO_REPLY, ICMP_ECHO_REQUEST, TCP, UDP, headers};
use packet::{clamp_mss, fill_ip_checksum, quoted, rewrite_quoted, set_addr};

const DNS_PORT: u16 = 53;
/// IPv4 and TCP headers without options: MSS = MTU − 40.
const TCP_IP_HEADERS: u16 = 40;
/// A rewritten DNS exchange is remembered this long after its last packet.
const DNS_MEMORY: Duration = Duration::from_secs(60);
/// DNS exchanges remembered at once; the oldest go first.
const DNS_EXCHANGES: usize = 4096;

/// Guest ports whose DNS went to the tunnel's resolver, with the resolver the guest
/// asked (its answers come back as from there), oldest first.
#[derive(Debug, Default)]
struct DnsTable {
    last: HashMap<(u8, u16), (Instant, Ipv4Addr)>,
    /// Insertion order with the time it was inserted; stale pairs are skipped.
    order: VecDeque<((u8, u16), Instant)>,
}

impl DnsTable {
    fn note(&mut self, key: (u8, u16), asked: Ipv4Addr, now: Instant) {
        self.last.insert(key, (now, asked));
        self.order.push_back((key, now));
        while self.last.len() > DNS_EXCHANGES {
            self.pop_oldest();
        }
        // Repeated queries from one port leave stale pairs behind; keep them bounded.
        if self.order.len() > 4 * DNS_EXCHANGES {
            let last = &self.last;
            self.order
                .retain(|(k, at)| last.get(k).is_some_and(|(t, _)| t == at));
        }
    }

    fn pop_oldest(&mut self) {
        while let Some((key, at)) = self.order.pop_front() {
            if self.last.get(&key).is_some_and(|(t, _)| *t == at) {
                self.last.remove(&key);
                return;
            }
        }
    }

    /// The resolver this guest port asked, while the exchange is remembered.
    fn asked(&self, key: (u8, u16), now: Instant) -> Option<Ipv4Addr> {
        self.last
            .get(&key)
            .filter(|(at, _)| now.duration_since(*at) < DNS_MEMORY)
            .map(|(_, asked)| *asked)
    }

    /// Forgets exchanges older than the memory, from the front only.
    fn expire(&mut self, now: Instant) {
        while let Some((_, at)) = self.order.front() {
            if now.duration_since(*at) < DNS_MEMORY {
                return;
            }
            self.pop_oldest();
        }
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.last.len()
    }
}

/// The rewrite state of one tunnel.
#[derive(Debug)]
pub struct Nat {
    pub guest: Ipv4Addr,
    pub tunnel: Ipv4Addr,
    /// The tunnel's resolver, which answers every DNS query of the guest.
    pub tunnel_dns: Ipv4Addr,
    pub mss: u16,
    /// Guest ports whose DNS (to any resolver) was sent to the tunnel's resolver.
    dns: DnsTable,
}

impl Nat {
    pub fn new(guest: Ipv4Addr, tunnel: Ipv4Addr, tunnel_dns: Ipv4Addr, mtu: u16) -> Self {
        Self {
            guest,
            tunnel,
            tunnel_dns,
            mss: mtu.saturating_sub(TCP_IP_HEADERS),
            dns: DnsTable::default(),
        }
    }

    /// Whether this packet is a DNS query, to whatever resolver: every one goes to
    /// the tunnel's resolver, so a guest that asks 8.8.8.8 is answered through the
    /// same path (and the same block list) as one that asks 10.0.2.3.
    pub fn is_dns(h: &Headers) -> bool {
        matches!(h.proto, TCP | UDP) && h.ports.is_some_and(|(_, d)| d == DNS_PORT)
    }

    /// Forgets old DNS exchanges; called on the stack's timer, not per packet.
    pub fn tick(&mut self, now: Instant) {
        self.dns.expire(now);
    }

    #[cfg(test)]
    pub fn dns_exchanges(&self) -> usize {
        self.dns.len()
    }

    /// Guest → tunnel. `None` for a packet that cannot be read.
    pub fn outbound(&mut self, p: &mut [u8], now: Instant) -> Option<Headers> {
        let h = headers(p)?;
        if Self::is_dns(&h)
            && let Some((sport, _)) = h.ports
        {
            self.dns.note((h.proto, sport), h.dst, now);
            set_addr(p, &h, 16, self.tunnel_dns);
        }
        set_addr(p, &h, 12, self.tunnel);
        clamp_mss(p, &h, self.mss);
        fill_ip_checksum(p, h.header_len);
        headers(p)
    }

    /// Tunnel → guest. `None` when it is not for the guest.
    pub fn inbound(&mut self, p: &mut [u8], now: Instant) -> Option<Headers> {
        let h = headers(p)?;
        if h.dst != self.tunnel {
            return None;
        }
        // A fragmented error cannot have its quoted packet rewritten whole.
        if h.fragment && h.icmp_type.is_some_and(|t| ICMP_ERRORS.contains(&t)) {
            return None;
        }
        if let Some(q) = quoted(p, &h) {
            // An error about a packet the guest sent: it quotes our addresses.
            if q.src != self.tunnel {
                return None;
            }
            // About a query: it names the resolver the guest asked, or is dropped
            // (it would show the tunnel's resolver).
            let asked = match q.ports {
                Some((s, DNS_PORT)) if q.dst == self.tunnel_dns => Some(self.dns.asked((q.proto, s), now)?),
                _ => None,
            };
            rewrite_quoted(p, &h, Some(self.guest), asked);
        }
        if h.src == self.tunnel_dns
            && let Some((DNS_PORT, dport)) = h.ports
        {
            // An answer to a port that asked nothing (or long ago) is dropped: passed
            // on, it would show the tunnel's resolver.
            let asked = self.dns.asked((h.proto, dport), now)?;
            self.dns.note((h.proto, dport), asked, now);
            set_addr(p, &h, 12, asked);
        }
        set_addr(p, &h, 16, self.guest);
        clamp_mss(p, &h, self.mss);
        fill_ip_checksum(p, h.header_len);
        headers(p)
    }
}
