use std::net::Ipv4Addr;

use smoltcp::phy::ChecksumCapabilities;
use smoltcp::wire::{
    EthernetAddress, EthernetFrame, EthernetProtocol, IpAddress, IpProtocol, Ipv4Packet, Ipv4Repr,
    TcpControl, UdpPacket, UdpRepr,
};

use super::*;
use crate::frame::tests::tcp;

fn path() -> PacketPath {
    let filter = Filter {
        guest_mac: [0x52, 0x54, 0, 1, 2, 3],
        guest: Ipv4Addr::new(10, 0, 2, 15),
        gateway: Ipv4Addr::new(10, 0, 2, 2),
        dns: Ipv4Addr::new(10, 0, 2, 3),
    };
    PacketPath::new(
        &super::super::tests::config(1),
        filter,
        [0x52, 0x55, 10, 0, 2, 2],
        (Arc::default(), LocalRoutes::default()),
    )
}

fn to(proto: u8, dst: Ipv4Addr, port: u16) -> Headers {
    Headers {
        proto,
        src: Ipv4Addr::new(10, 0, 2, 15),
        dst,
        ports: Some((40000, port)),
        tcp_flags: 0x02,
        icmp_type: None,
        fragment: false,
        header_len: 20,
        total_len: 40,
    }
}

#[test]
fn the_tunnels_resolver_is_reachable_for_udp_dns_only() {
    let p = path();
    let resolver = Ipv4Addr::new(10, 66, 0, 1);
    assert_eq!(p.refusal(&to(UDP, resolver, 53)), None);
    assert!(
        p.refusal(&to(TCP, resolver, 53)).is_some(),
        "TCP/53 to tunnel resolver must be blocked"
    );
    // The same private address on another port: a SOCKS proxy, a web page.
    assert!(p.refusal(&to(TCP, resolver, 1080)).is_some());
    assert!(p.refusal(&to(TCP, resolver, 80)).is_some());
    assert!(p.refusal(&to(UDP, Ipv4Addr::new(192, 168, 1, 1), 53)).is_some());
    assert_eq!(p.refusal(&to(TCP, Ipv4Addr::new(1, 1, 1, 1), 443)), None);
}

#[test]
fn onion_dns_queries_are_intercepted_locally_and_never_enter_wireguard() {
    let p = path();
    let make_dns_pkt = |name: &str| {
        let mut pkt = vec![0u8; 20 + 8];
        pkt.extend_from_slice(&[0x12, 0x34, 0x01, 0x00, 0, 1, 0, 0, 0, 0, 0, 0]);
        for label in name.split('.') {
            pkt.push(u8::try_from(label.len()).unwrap());
            pkt.extend_from_slice(label.as_bytes());
        }
        pkt.extend_from_slice(&[0, 0, 1, 0, 1]);
        let mut h = to(UDP, Ipv4Addr::new(10, 0, 2, 3), 53);
        h.total_len = pkt.len();
        (h, pkt)
    };
    let (h_onion, pkt_onion) = make_dns_pkt("duckduckgogg42xjoc72x3sjasowoarfbgcmvfimaftt6twagswzczad.onion");
    assert!(p.answered_here(&h_onion, &pkt_onion));
    let (h_sub, pkt_sub) = make_dns_pkt("foo.onion");
    assert!(p.answered_here(&h_sub, &pkt_sub));
    let (h_clear, pkt_clear) = make_dns_pkt("example.com");
    assert!(!p.answered_here(&h_clear, &pkt_clear));
}

#[tokio::test]
async fn tcp_dns_queries_are_blocked_and_never_enter_wireguard_tunnel() {
    let dir = tempfile::tempdir().unwrap();
    let log = ConnLog::open_keeping(&dir.path().join("conn.log"), 7).unwrap();
    let mut p = path();
    let now = Instant::now();
    for dst in [
        Ipv4Addr::new(10, 0, 2, 3),
        Ipv4Addr::new(10, 66, 0, 1),
        Ipv4Addr::new(1, 1, 1, 1),
        Ipv4Addr::new(8, 8, 8, 8),
    ] {
        let syn = tcp(dst, 53, TcpControl::Syn, false);
        assert_ne!(
            p.outbound(&syn, &log, now, None),
            Verdict::Sent,
            "TCP/53 to {dst} must never enter WireGuard tunnel"
        );
    }
    // Non-DNS TCP to a public address still enters the tunnel normally.
    let https = tcp(Ipv4Addr::new(1, 1, 1, 1), 443, TcpControl::Syn, false);
    assert_eq!(p.outbound(&https, &log, now, None), Verdict::Sent);
}

fn udp_frame(dst: Ipv4Addr, port: u16, payload: &[u8]) -> Vec<u8> {
    let guest = Ipv4Addr::new(10, 0, 2, 15);
    let udp_repr = UdpRepr {
        src_port: 50_000,
        dst_port: port,
    };
    let mut dgram = vec![0u8; udp_repr.header_len() + payload.len()];
    udp_repr.emit(
        &mut UdpPacket::new_unchecked(&mut dgram),
        &IpAddress::Ipv4(guest),
        &IpAddress::Ipv4(dst),
        payload.len(),
        |b| b.copy_from_slice(payload),
        &ChecksumCapabilities::default(),
    );
    let ip_repr = Ipv4Repr {
        src_addr: guest,
        dst_addr: dst,
        next_header: IpProtocol::Udp,
        payload_len: dgram.len(),
        hop_limit: 64,
    };
    let mut frame = vec![0u8; 14 + ip_repr.buffer_len() + dgram.len()];
    let mut eth = EthernetFrame::new_unchecked(&mut frame);
    eth.set_dst_addr(EthernetAddress([0x52, 0x55, 10, 0, 2, 2]));
    eth.set_src_addr(EthernetAddress([0x52, 0x54, 0, 1, 2, 3]));
    eth.set_ethertype(EthernetProtocol::Ipv4);
    let mut ip = Ipv4Packet::new_unchecked(eth.payload_mut());
    ip_repr.emit(&mut ip, &ChecksumCapabilities::default());
    ip.payload_mut().copy_from_slice(&dgram);
    frame
}

#[tokio::test]
async fn malformed_udp_dns_never_bypasses_inspection_into_wireguard_tunnel() {
    let dir = tempfile::tempdir().unwrap();
    let log = ConnLog::open_keeping(&dir.path().join("conn.log"), 7).unwrap();
    let mut p = path();
    let now = Instant::now();

    // 1. Short non-DNS payload on UDP/53.
    let short = b"raw-udp53";
    // 2. Multi-question DNS header (QDCOUNT = 2) that `queried_name` refuses.
    let multi_q = [
        0x12, 0x34, 0x01, 0x00, 0, 2, 0, 0, 0, 0, 0, 0, 7, b'e', b'x', b'a', b'm', b'p', b'l', b'e', 3, b'c',
        b'o', b'm', 0, 0, 1, 0, 1,
    ];
    // 3. Compressed label pointer in question.
    let compressed = [
        0x12, 0x34, 0x01, 0x00, 0, 1, 0, 0, 0, 0, 0, 0, 0xC0, 0x0C, 0, 1, 0, 1,
    ];

    for dst in [Ipv4Addr::new(10, 0, 2, 3), Ipv4Addr::new(8, 8, 8, 8)] {
        for payload in [short.as_slice(), multi_q.as_slice(), compressed.as_slice()] {
            let frame = udp_frame(dst, 53, payload);
            assert_eq!(
                p.outbound(&frame, &log, now, None),
                Verdict::Stack,
                "unparseable UDP/53 to {dst} must stay on local stack, never tunnel"
            );
        }
    }

    // Valid single-question query for a non-blocked public domain still uses the tunnel.
    let valid_q = [
        0x12, 0x34, 0x01, 0x00, 0, 1, 0, 0, 0, 0, 0, 0, 7, b'e', b'x', b'a', b'm', b'p', b'l', b'e', 3, b'c',
        b'o', b'm', 0, 0, 1, 0, 1,
    ];
    let ok_frame = udp_frame(Ipv4Addr::new(10, 0, 2, 3), 53, &valid_q);
    assert_eq!(p.outbound(&ok_frame, &log, now, None), Verdict::Sent);
}
