//! Rewrites checked the way a receiver checks them.

use super::*;
use smoltcp::phy::ChecksumCapabilities;
use smoltcp::wire::{
    IpAddress, IpProtocol, Ipv4Packet, Ipv4Repr, TcpControl, TcpPacket, TcpRepr, TcpSeqNumber, UdpPacket,
    UdpRepr,
};

const GUEST: Ipv4Addr = Ipv4Addr::new(10, 0, 2, 15);
const TUNNEL: Ipv4Addr = Ipv4Addr::new(10, 66, 0, 2);
const GUEST_DNS: Ipv4Addr = Ipv4Addr::new(10, 0, 2, 3);
const TUNNEL_DNS: Ipv4Addr = Ipv4Addr::new(10, 66, 0, 1);
const REMOTE: Ipv4Addr = Ipv4Addr::new(93, 184, 215, 14);

fn nat() -> Nat {
    Nat::new(GUEST, TUNNEL, TUNNEL_DNS, 1420)
}

fn ip(src: Ipv4Addr, dst: Ipv4Addr, proto: IpProtocol, payload: &[u8]) -> Vec<u8> {
    let repr = Ipv4Repr {
        src_addr: src,
        dst_addr: dst,
        next_header: proto,
        payload_len: payload.len(),
        hop_limit: 64,
    };
    let mut b = vec![0u8; repr.buffer_len() + payload.len()];
    let mut p = Ipv4Packet::new_unchecked(&mut b);
    repr.emit(&mut p, &ChecksumCapabilities::default());
    p.payload_mut().copy_from_slice(payload);
    b
}

fn udp(src: (Ipv4Addr, u16), dst: (Ipv4Addr, u16), data: &[u8]) -> Vec<u8> {
    let repr = UdpRepr {
        src_port: src.1,
        dst_port: dst.1,
    };
    let mut seg = vec![0u8; repr.header_len() + data.len()];
    repr.emit(
        &mut UdpPacket::new_unchecked(&mut seg),
        &IpAddress::Ipv4(src.0),
        &IpAddress::Ipv4(dst.0),
        data.len(),
        |p| p.copy_from_slice(data),
        &ChecksumCapabilities::default(),
    );
    ip(src.0, dst.0, IpProtocol::Udp, &seg)
}

fn syn(src: (Ipv4Addr, u16), dst: (Ipv4Addr, u16), mss: u16) -> Vec<u8> {
    let repr = TcpRepr {
        src_port: src.1,
        dst_port: dst.1,
        control: TcpControl::Syn,
        seq_number: TcpSeqNumber(7),
        ack_number: None,
        window_len: 64000,
        window_scale: Some(7),
        max_seg_size: Some(mss),
        sack_permitted: true,
        sack_ranges: [None, None, None],
        timestamp: None,
        payload: &[],
    };
    let mut seg = vec![0u8; repr.buffer_len()];
    repr.emit(
        &mut TcpPacket::new_unchecked(&mut seg),
        &IpAddress::Ipv4(src.0),
        &IpAddress::Ipv4(dst.0),
        &ChecksumCapabilities::default(),
    );
    ip(src.0, dst.0, IpProtocol::Tcp, &seg)
}

/// Every checksum in the packet verifies, as a receiver would check it.
fn valid(p: &[u8]) -> bool {
    let ip = Ipv4Packet::new_checked(p).unwrap();
    let caps = ChecksumCapabilities::default();
    let Ok(repr) = Ipv4Repr::parse(&ip, &caps) else {
        return false;
    };
    let (src, dst) = (IpAddress::Ipv4(repr.src_addr), IpAddress::Ipv4(repr.dst_addr));
    match repr.next_header {
        IpProtocol::Tcp => {
            TcpRepr::parse(&TcpPacket::new_checked(ip.payload()).unwrap(), &src, &dst, &caps).is_ok()
        }
        IpProtocol::Udp => {
            UdpRepr::parse(&UdpPacket::new_checked(ip.payload()).unwrap(), &src, &dst, &caps).is_ok()
        }
        _ => true,
    }
}

#[test]
fn the_guest_leaves_with_the_tunnel_address_and_replies_come_back() {
    let mut n = nat();
    let now = Instant::now();
    let mut out = udp((GUEST, 5000), (REMOTE, 443), b"quic");
    crate::fixtures_out::save("nat-out-udp.ip", &out);
    let h = n.outbound(&mut out, now).unwrap();
    assert_eq!((h.src, h.dst), (TUNNEL, REMOTE));
    assert!(valid(&out));
    let mut back = udp((REMOTE, 443), (TUNNEL, 5000), b"hello");
    crate::fixtures_out::save("nat-in-udp.ip", &back);
    let h = n.inbound(&mut back, now).unwrap();
    assert_eq!((h.src, h.dst), (REMOTE, GUEST));
    assert!(valid(&back));
    let mut stray = udp((REMOTE, 443), (Ipv4Addr::new(10, 66, 0, 9), 5000), b"x");
    assert!(n.inbound(&mut stray, now).is_none(), "not our tunnel address");
}

#[test]
fn dns_to_the_guest_resolver_goes_to_the_tunnel_resolver_and_answers_come_from_it() {
    let mut n = nat();
    let now = Instant::now();
    let mut q = udp((GUEST, 40000), (GUEST_DNS, 53), b"query");
    let h = n.outbound(&mut q, now).unwrap();
    assert_eq!((h.src, h.dst), (TUNNEL, TUNNEL_DNS));
    assert!(valid(&q));
    let mut a = udp((TUNNEL_DNS, 53), (TUNNEL, 40000), b"answer");
    let h = n.inbound(&mut a, now).unwrap();
    assert_eq!((h.src, h.dst), (GUEST_DNS, GUEST));
    assert!(valid(&a));
    // The guest asked the tunnel's resolver itself on another port: kept as is.
    let mut ask = udp((GUEST, 40001), (TUNNEL_DNS, 53), b"query");
    n.outbound(&mut ask, now).unwrap();
    let mut direct = udp((TUNNEL_DNS, 53), (TUNNEL, 40001), b"answer");
    assert_eq!(n.inbound(&mut direct, now).unwrap().src, TUNNEL_DNS);
}

#[test]
fn dns_to_any_resolver_goes_to_the_tunnels_and_is_answered_as_from_the_one_asked() {
    let mut table = nat();
    let now = Instant::now();
    let google = Ipv4Addr::new(8, 8, 8, 8);
    let mut query = udp((GUEST, 40002), (google, 53), b"query");
    assert_eq!(table.outbound(&mut query, now).unwrap().dst, TUNNEL_DNS);
    let mut answer = udp((TUNNEL_DNS, 53), (TUNNEL, 40002), b"answer");
    let back_h = table.inbound(&mut answer, now).unwrap();
    assert_eq!((back_h.src, back_h.dst), (google, GUEST));
    assert!(valid(&answer));
    // Over TCP too: every segment of the exchange.
    let mut open = syn((GUEST, 40003), (google, 53), 1460);
    assert_eq!(table.outbound(&mut open, now).unwrap().dst, TUNNEL_DNS);
    let mut back = syn((TUNNEL_DNS, 53), (TUNNEL, 40003), 1460);
    assert_eq!(table.inbound(&mut back, now).unwrap().src, google);
}

#[test]
fn a_late_answer_to_a_forgotten_exchange_is_dropped() {
    let mut n = nat();
    let t0 = Instant::now();
    let mut q = udp((GUEST, 40000), (GUEST_DNS, 53), b"query");
    n.outbound(&mut q, t0).unwrap();
    n.tick(t0 + DNS_MEMORY * 2);
    // Passed on, it would come from the tunnel's resolver, which the guest never asked.
    let mut late = udp((TUNNEL_DNS, 53), (TUNNEL, 40000), b"answer");
    assert!(n.inbound(&mut late, t0 + DNS_MEMORY * 2).is_none());
    let mut stray = udp((TUNNEL_DNS, 53), (TUNNEL, 40009), b"answer");
    assert!(n.inbound(&mut stray, t0).is_none(), "never asked at all");
}

#[test]
fn syns_are_clamped_to_the_tunnel() {
    let mut n = nat();
    let mut s = syn((GUEST, 40000), (REMOTE, 443), 1460);
    n.outbound(&mut s, Instant::now()).unwrap();
    assert!(valid(&s));
    let ip = Ipv4Packet::new_checked(&s[..]).unwrap();
    let tcp = TcpPacket::new_checked(ip.payload()).unwrap();
    let repr = TcpRepr::parse(
        &tcp,
        &IpAddress::Ipv4(TUNNEL),
        &IpAddress::Ipv4(REMOTE),
        &ChecksumCapabilities::default(),
    )
    .unwrap();
    assert_eq!(repr.max_seg_size, Some(1380));
    assert_eq!(repr.window_scale, Some(7), "other options untouched");
}

#[test]
fn garbage_is_not_rewritten() {
    let mut n = nat();
    for bad in [vec![], vec![0x45; 10], vec![0x60; 40]] {
        let mut b = bad.clone();
        assert!(n.outbound(&mut b, Instant::now()).is_none());
        assert_eq!(b, bad);
    }
}

/// Splits an IPv4 packet into two fragments after `at` bytes of payload (a multiple
/// of 8).
fn fragments(p: &[u8], at: usize) -> (Vec<u8>, Vec<u8>) {
    let hl = usize::from(p[0] & 0x0F) * 4;
    let payload = &p[hl..];
    let mut first = p[..hl].to_vec();
    first.extend_from_slice(&payload[..at]);
    let mut second = p[..hl].to_vec();
    second.extend_from_slice(&payload[at..]);
    for (f, flags) in [
        (&mut first, 0x2000u16),
        (&mut second, u16::try_from(at / 8).unwrap()),
    ] {
        let len = u16::try_from(f.len()).unwrap();
        f[2..4].copy_from_slice(&len.to_be_bytes());
        f[6..8].copy_from_slice(&flags.to_be_bytes());
        fill_ip_checksum(f, hl);
    }
    (first, second)
}

#[test]
fn both_fragments_of_a_packet_are_rewritten_and_add_up() {
    let mut n = nat();
    let now = Instant::now();
    let whole = udp((GUEST, 5000), (REMOTE, 443), &[7u8; 64]);
    let (mut a, mut b) = fragments(&whole, 24);
    assert_eq!(n.outbound(&mut a, now).unwrap().src, TUNNEL);
    assert_eq!(n.outbound(&mut b, now).unwrap().src, TUNNEL);
    // Reassembled, the UDP checksum is right for the new addresses.
    let mut joined = a.clone();
    joined.extend_from_slice(&b[20..]);
    let len = u16::try_from(joined.len()).unwrap();
    joined[2..4].copy_from_slice(&len.to_be_bytes());
    joined[6..8].copy_from_slice(&[0, 0]);
    fill_ip_checksum(&mut joined, 20);
    assert!(valid(&joined));
}

#[test]
fn a_udp_packet_without_checksum_keeps_none() {
    let mut n = nat();
    let mut p = udp((GUEST, 5000), (REMOTE, 53), b"q");
    p[26..28].copy_from_slice(&[0, 0]);
    n.outbound(&mut p, Instant::now()).unwrap();
    assert_eq!(&p[26..28], &[0, 0]);
}

#[test]
fn ip_options_move_the_headers_and_are_kept() {
    let mut n = nat();
    let plain = udp((GUEST, 5000), (REMOTE, 443), b"data");
    // Four bytes of options (NOPs) after the fixed header.
    let mut p = plain[..20].to_vec();
    p.extend_from_slice(&[1, 1, 1, 0]);
    p.extend_from_slice(&plain[20..]);
    p[0] = 0x46;
    let len = u16::try_from(p.len()).unwrap();
    p[2..4].copy_from_slice(&len.to_be_bytes());
    fill_ip_checksum(&mut p, 24);
    let h = n.outbound(&mut p, Instant::now()).unwrap();
    assert_eq!((h.header_len, h.ports), (24, Some((5000, 443))));
    assert_eq!(&p[20..24], &[1, 1, 1, 0]);
    assert!(valid(&p));
}

#[test]
fn a_first_fragment_too_short_for_tcp_is_dropped() {
    let mut n = nat();
    let mut p = ip(GUEST, REMOTE, IpProtocol::Tcp, &[0u8; 12]);
    assert!(n.outbound(&mut p, Instant::now()).is_none());
}

fn ones_sum(d: &[u8]) -> u16 {
    let mut s: u32 = d
        .chunks(2)
        .map(|c| u32::from(u16::from_be_bytes([c[0], *c.get(1).unwrap_or(&0)])))
        .sum();
    while s > 0xFFFF {
        s = (s & 0xFFFF) + (s >> 16);
    }
    u16::try_from(s).unwrap()
}

/// An ICMP error from a router, quoting the start of a packet the guest sent.
fn icmp_error(quoted: &[u8]) -> Vec<u8> {
    let mut icmp = vec![3, 3, 0, 0, 0, 0, 0, 0];
    icmp.extend_from_slice(&quoted[..28]);
    let c = !ones_sum(&icmp);
    icmp[2..4].copy_from_slice(&c.to_be_bytes());
    ip(Ipv4Addr::new(203, 0, 113, 1), TUNNEL, IpProtocol::Icmp, &icmp)
}

#[test]
fn an_icmp_error_quotes_the_guests_address_not_the_tunnels() {
    let mut n = nat();
    let now = Instant::now();
    let mut sent = udp((GUEST, 40000), (GUEST_DNS, 53), b"query");
    crate::fixtures_out::save("nat-out-dns.ip", &sent);
    n.outbound(&mut sent, now).unwrap();
    let mut err = icmp_error(&sent);
    crate::fixtures_out::save("nat-in-icmp.ip", &err);
    let h = n.inbound(&mut err, now).unwrap();
    assert_eq!(h.dst, GUEST);
    let inner = &err[28..48];
    assert_eq!(&inner[12..16], &GUEST.octets(), "quoted source");
    assert_eq!(
        &inner[16..20],
        &GUEST_DNS.octets(),
        "quoted destination as the guest sent it"
    );
    assert_eq!(ones_sum(inner), 0xFFFF, "quoted header checksum");
    assert_eq!(ones_sum(&err[20..]), 0xFFFF, "ICMP checksum");
    assert!(valid(&err));
    assert!(
        !err.windows(4).any(|w| w == TUNNEL.octets()),
        "no tunnel address left"
    );
}

#[test]
fn a_fragmented_icmp_error_is_dropped() {
    let mut n = nat();
    let now = Instant::now();
    let mut sent = udp((GUEST, 40000), (REMOTE, 443), b"datagram");
    n.outbound(&mut sent, now).unwrap();
    let mut err = icmp_error(&sent);
    // More fragments follow: the quoted packet could not be rewritten whole.
    err[6] |= 0x20;
    let c = {
        err[10..12].copy_from_slice(&[0, 0]);
        !ones_sum(&err[..20])
    };
    err[10..12].copy_from_slice(&c.to_be_bytes());
    assert!(n.inbound(&mut err, now).is_none());
}

#[test]
fn the_dns_table_stays_bounded_and_forgets_old_exchanges() {
    let mut n = nat();
    let t0 = Instant::now();
    for port in 0..u16::try_from(DNS_EXCHANGES + 500).unwrap() {
        let mut q = udp((GUEST, 1024 + port), (GUEST_DNS, 53), b"q");
        n.outbound(&mut q, t0).unwrap();
    }
    assert_eq!(n.dns_exchanges(), DNS_EXCHANGES);
    n.tick(t0 + DNS_MEMORY * 2);
    assert_eq!(n.dns_exchanges(), 0);
}
