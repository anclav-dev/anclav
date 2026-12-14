//! The first look at every frame from the guest, before the stack sees it: what is
//! not plain IPv4 from the guest to somewhere is dropped here, and the first SYN of a
//! TCP connection is held back until the exit has connected.

use std::net::Ipv4Addr;

use smoltcp::wire::{
    ArpPacket, ArpRepr, EthernetFrame, EthernetProtocol, IpProtocol, Ipv4Packet, TcpPacket, UdpPacket,
};

/// The resolver's port: UDP to it, at any address, reaches our resolver.
pub const DNS_PORT: u16 = 53;

/// One guest TCP connection. The guest's own address is fixed, so its port suffices.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Flow {
    pub guest_port: u16,
    pub dst: Ipv4Addr,
    pub dst_port: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Inbound {
    /// For the stack: ARP and pings for our addresses, DNS, TCP of known connections.
    Stack,
    Drop,
    /// A SYN opening a connection; the caller decides.
    Syn(Flow),
}

#[derive(Debug, Clone, Copy)]
pub struct Filter {
    pub guest_mac: [u8; 6],
    pub guest: Ipv4Addr,
    pub gateway: Ipv4Addr,
    pub dns: Ipv4Addr,
}

impl Filter {
    fn ours(&self, ip: Ipv4Addr) -> bool {
        ip == self.gateway || ip == self.dns
    }

    pub fn classify(&self, frame: &[u8]) -> Inbound {
        let Ok(eth) = EthernetFrame::new_checked(frame) else {
            return Inbound::Drop;
        };
        if eth.src_addr().0 != self.guest_mac {
            return Inbound::Drop;
        }
        match eth.ethertype() {
            // Only for our two addresses: answering every ARP query would show the
            // guest a network full of machines with one MAC.
            EthernetProtocol::Arp => {
                match ArpPacket::new_checked(eth.payload()).and_then(|p| ArpRepr::parse(&p)) {
                    Ok(ArpRepr::EthernetIpv4 {
                        target_protocol_addr, ..
                    }) if self.ours(target_protocol_addr) => Inbound::Stack,
                    _ => Inbound::Drop,
                }
            }
            EthernetProtocol::Ipv4 => self.ipv4(eth.payload()),
            // IPv6 and everything else.
            _ => Inbound::Drop,
        }
    }

    fn ipv4(&self, packet: &[u8]) -> Inbound {
        let Ok(ip) = Ipv4Packet::new_checked(packet) else {
            return Inbound::Drop;
        };
        if ip.src_addr() != self.guest || ip.more_frags() || ip.frag_offset() != 0 {
            return Inbound::Drop;
        }
        match ip.next_header() {
            IpProtocol::Tcp => match TcpPacket::new_checked(ip.payload()) {
                Ok(tcp) if tcp.syn() && !tcp.ack() => Inbound::Syn(Flow {
                    guest_port: tcp.src_port(),
                    dst: ip.dst_addr(),
                    dst_port: tcp.dst_port(),
                }),
                Ok(_) => Inbound::Stack,
                Err(_) => Inbound::Drop,
            },
            // DNS, also to public resolvers, is answered here. Other UDP (QUIC among it)
            // has no way out, so programs fall back to TCP.
            IpProtocol::Udp => match UdpPacket::new_checked(ip.payload()) {
                Ok(udp) if udp.dst_port() == DNS_PORT => Inbound::Stack,
                _ => Inbound::Drop,
            },
            // Pings to the gateway and resolver are answered; the rest gets nothing.
            IpProtocol::Icmp if self.ours(ip.dst_addr()) => Inbound::Stack,
            _ => Inbound::Drop,
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use smoltcp::phy::ChecksumCapabilities;
    use smoltcp::wire::{
        ArpOperation, EthernetAddress, EthernetRepr, IpAddress, Ipv4Repr, TcpControl, TcpRepr, TcpSeqNumber,
        UdpRepr,
    };

    pub const GUEST_MAC: [u8; 6] = [0x52, 0x54, 0, 1, 2, 3];
    pub const GATEWAY_MAC: [u8; 6] = [0x52, 0x55, 10, 0, 2, 2];

    pub fn filter() -> Filter {
        Filter {
            guest_mac: GUEST_MAC,
            guest: Ipv4Addr::new(10, 0, 2, 15),
            gateway: Ipv4Addr::new(10, 0, 2, 2),
            dns: Ipv4Addr::new(10, 0, 2, 3),
        }
    }

    fn ethernet(ethertype: EthernetProtocol, payload_len: usize, fill: impl FnOnce(&mut [u8])) -> Vec<u8> {
        let eth = EthernetRepr {
            src_addr: EthernetAddress(GUEST_MAC),
            dst_addr: EthernetAddress(GATEWAY_MAC),
            ethertype,
        };
        let mut buf = vec![0u8; eth.buffer_len() + payload_len];
        let mut frame = EthernetFrame::new_unchecked(&mut buf);
        eth.emit(&mut frame);
        fill(frame.payload_mut());
        buf
    }

    fn ipv4(dst: Ipv4Addr, proto: IpProtocol, payload: &[u8]) -> Vec<u8> {
        let ip = Ipv4Repr {
            src_addr: filter().guest,
            dst_addr: dst,
            next_header: proto,
            payload_len: payload.len(),
            hop_limit: 64,
        };
        ethernet(EthernetProtocol::Ipv4, ip.buffer_len() + payload.len(), |b| {
            let mut p = Ipv4Packet::new_unchecked(b);
            ip.emit(&mut p, &ChecksumCapabilities::default());
            p.payload_mut().copy_from_slice(payload);
        })
    }

    /// A TCP segment from the guest's port 40000 to `dst:port`.
    pub fn tcp(dst: Ipv4Addr, port: u16, control: TcpControl, ack: bool) -> Vec<u8> {
        let repr = TcpRepr {
            src_port: 40000,
            dst_port: port,
            control,
            seq_number: TcpSeqNumber(1000),
            ack_number: ack.then_some(TcpSeqNumber(1)),
            window_len: 64000,
            window_scale: None,
            max_seg_size: Some(1460),
            sack_permitted: false,
            sack_ranges: [None, None, None],
            timestamp: None,
            payload: &[],
        };
        let mut seg = vec![0u8; repr.buffer_len()];
        repr.emit(
            &mut TcpPacket::new_unchecked(&mut seg),
            &IpAddress::Ipv4(filter().guest),
            &IpAddress::Ipv4(dst),
            &ChecksumCapabilities::default(),
        );
        ipv4(dst, IpProtocol::Tcp, &seg)
    }

    fn udp(dst: Ipv4Addr, port: u16) -> Vec<u8> {
        let repr = UdpRepr {
            src_port: 5000,
            dst_port: port,
        };
        let mut dgram = vec![0u8; repr.header_len() + 4];
        repr.emit(
            &mut UdpPacket::new_unchecked(&mut dgram),
            &IpAddress::Ipv4(filter().guest),
            &IpAddress::Ipv4(dst),
            4,
            |p| p.copy_from_slice(b"ping"),
            &ChecksumCapabilities::default(),
        );
        ipv4(dst, IpProtocol::Udp, &dgram)
    }

    fn arp_for(target: Ipv4Addr) -> Vec<u8> {
        let repr = ArpRepr::EthernetIpv4 {
            operation: ArpOperation::Request,
            source_hardware_addr: EthernetAddress(GUEST_MAC),
            source_protocol_addr: filter().guest,
            target_hardware_addr: EthernetAddress([0; 6]),
            target_protocol_addr: target,
        };
        ethernet(EthernetProtocol::Arp, repr.buffer_len(), |b| {
            repr.emit(&mut ArpPacket::new_unchecked(b));
        })
    }

    fn ip(s: &str) -> Ipv4Addr {
        s.parse().unwrap()
    }

    #[test]
    fn a_syn_opens_a_flow_and_later_segments_go_to_the_stack() {
        let f = filter();
        assert_eq!(
            f.classify(&tcp(ip("1.1.1.1"), 443, TcpControl::Syn, false)),
            Inbound::Syn(Flow {
                guest_port: 40000,
                dst: ip("1.1.1.1"),
                dst_port: 443
            })
        );
        assert_eq!(
            f.classify(&tcp(ip("1.1.1.1"), 443, TcpControl::None, true)),
            Inbound::Stack
        );
    }

    #[test]
    fn dns_to_any_resolver_reaches_us_and_other_udp_is_dropped() {
        let f = filter();
        assert_eq!(f.classify(&udp(ip("10.0.2.3"), 53)), Inbound::Stack);
        assert_eq!(f.classify(&udp(ip("8.8.8.8"), 53)), Inbound::Stack);
        assert_eq!(f.classify(&udp(ip("8.8.8.8"), 443)), Inbound::Drop);
    }

    #[test]
    fn arp_is_answered_for_our_addresses_only() {
        let f = filter();
        assert_eq!(f.classify(&arp_for(ip("10.0.2.2"))), Inbound::Stack);
        assert_eq!(f.classify(&arp_for(ip("10.0.2.3"))), Inbound::Stack);
        assert_eq!(f.classify(&arp_for(ip("10.0.2.9"))), Inbound::Drop);
    }

    #[test]
    fn ipv6_spoofed_and_foreign_frames_are_dropped() {
        let f = filter();
        let mut v6 = tcp(ip("1.1.1.1"), 443, TcpControl::Syn, false);
        v6[12..14].copy_from_slice(&[0x86, 0xDD]);
        assert_eq!(f.classify(&v6), Inbound::Drop);
        let mut other_mac = tcp(ip("1.1.1.1"), 443, TcpControl::Syn, false);
        other_mac[6] ^= 0x02;
        assert_eq!(f.classify(&other_mac), Inbound::Drop);
        let mut spoofed = tcp(ip("1.1.1.1"), 443, TcpControl::Syn, false);
        // Source address of the IPv4 header (offset 14 + 12).
        spoofed[29] = 99;
        assert_eq!(f.classify(&spoofed), Inbound::Drop);
        assert_eq!(f.classify(&[0u8; 5]), Inbound::Drop);
    }

    #[test]
    fn pings_reach_the_stack_only_for_the_gateway() {
        let f = filter();
        let echo = [8u8, 0, 0xf7, 0xff, 0, 0, 0, 0];
        assert_eq!(
            f.classify(&ipv4(ip("10.0.2.2"), IpProtocol::Icmp, &echo)),
            Inbound::Stack
        );
        assert_eq!(
            f.classify(&ipv4(ip("1.1.1.1"), IpProtocol::Icmp, &echo)),
            Inbound::Drop
        );
    }

    /// Random bytes, and valid frames with random bytes changed: never a panic, and
    /// nothing but IPv4 from the guest ever passes.
    #[test]
    fn random_and_damaged_frames_are_classified_without_harm() {
        let f = filter();
        let mut x: u64 = 0x2545_F491_4F6C_DD1D;
        let mut next = || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x
        };
        let valid = tcp(ip("1.1.1.1"), 443, TcpControl::Syn, false);
        for round in 0..50_000 {
            let frame: Vec<u8> = if round % 2 == 0 {
                let len = usize::try_from(next() % 120).unwrap();
                (0..len).map(|_| next().to_le_bytes()[0]).collect()
            } else {
                let mut v = valid.clone();
                for _ in 0..=(next() % 4) {
                    let at = usize::try_from(next()).unwrap() % v.len();
                    v[at] = next().to_le_bytes()[0];
                }
                v
            };
            if f.classify(&frame) != Inbound::Drop {
                assert_eq!(&frame[6..12], &GUEST_MAC, "from the guest only");
                let ethertype = [frame[12], frame[13]];
                assert!(
                    ethertype == [0x08, 0x00] || ethertype == [0x08, 0x06],
                    "{ethertype:?}"
                );
            }
        }
    }
}
