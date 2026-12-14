use std::net::Ipv4Addr;

use smoltcp::wire::TcpControl;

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
