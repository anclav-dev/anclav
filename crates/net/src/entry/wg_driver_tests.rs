use boringtun::noise::{Tunn, TunnResult};
use boringtun::x25519::{PublicKey, StaticSecret};
use smoltcp::phy::ChecksumCapabilities;
use smoltcp::socket::udp;
use smoltcp::wire::{IpProtocol, Ipv4Packet, Ipv4Repr, UdpPacket, UdpRepr};

use super::*;
use crate::wg::WgKeys;

fn wire_bytes(res: TunnResult<'_>) -> Option<&[u8]> {
    match res {
        TunnResult::WriteToNetwork(bytes) => Some(bytes),
        _ => None,
    }
}

fn ipv4_udp(src: Ipv4Addr, dst: Ipv4Addr, dst_port: u16, payload: &[u8]) -> Vec<u8> {
    let udp = UdpRepr {
        src_port: 53,
        dst_port,
    };
    let mut dgram = vec![0u8; udp.header_len() + payload.len()];
    udp.emit(
        &mut UdpPacket::new_unchecked(&mut dgram),
        &IpAddress::Ipv4(src),
        &IpAddress::Ipv4(dst),
        payload.len(),
        |b| b.copy_from_slice(payload),
        &ChecksumCapabilities::default(),
    );
    let ip = Ipv4Repr {
        src_addr: src,
        dst_addr: dst,
        next_header: IpProtocol::Udp,
        payload_len: dgram.len(),
        hop_limit: 64,
    };
    let mut pkt = vec![0u8; ip.buffer_len() + dgram.len()];
    let mut ip_pkt = Ipv4Packet::new_unchecked(&mut pkt);
    ip.emit(&mut ip_pkt, &ChecksumCapabilities::default());
    ip_pkt.payload_mut().copy_from_slice(&dgram);
    pkt
}

#[tokio::test]
async fn inbound_packets_outside_allowed_ips_are_dropped() {
    let client_priv = [31u8; 32];
    let peer_priv = [42u8; 32];
    let client_pub = PublicKey::from(&StaticSecret::from(client_priv));
    let peer_pub = PublicKey::from(&StaticSecret::from(peer_priv));

    let peer_sock = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    peer_sock.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
    let peer_port = peer_sock.local_addr().unwrap().port();

    let client_ip = Ipv4Addr::new(10, 66, 0, 2);
    let allowed_src = Ipv4Addr::new(10, 66, 0, 1);
    let disallowed_src = Ipv4Addr::new(198, 51, 100, 9);
    let cfg = WgConfig::new(
        WgKeys {
            private_key: client_priv,
            peer_public_key: *peer_pub.as_bytes(),
            preshared_key: None,
        },
        client_ip,
        vec![allowed_src],
        1420,
        ("127.0.0.1".into(), peer_port),
        vec![(Ipv4Addr::new(10, 66, 0, 0), 16)],
        None,
    )
    .unwrap();

    let mut driver = Driver::new(cfg);
    let mut udp_sock = udp::Socket::new(
        udp::PacketBuffer::new(vec![udp::PacketMetadata::EMPTY; 4], vec![0u8; 1024]),
        udp::PacketBuffer::new(vec![udp::PacketMetadata::EMPTY; 4], vec![0u8; 1024]),
    );
    udp_sock.bind((IpAddress::Ipv4(client_ip), 12_345)).unwrap();
    let handle = driver.sockets.add(udp_sock);

    driver.tunnel.attach();
    let client_sock = driver.tunnel.socket().unwrap();
    let client_addr = std::net::SocketAddr::from(([127, 0, 0, 1], client_sock.local_addr().unwrap().port()));

    let mut peer = Tunn::new(StaticSecret::from(peer_priv), client_pub, None, None, 3, None);
    let mut rx = vec![0u8; 2048];
    let mut out = vec![0u8; 2048];
    let (n, from) = peer_sock.recv_from(&mut rx).unwrap();
    let resp = wire_bytes(peer.decapsulate(Some(from.ip()), &rx[..n], &mut out)).unwrap();
    peer_sock.send_to(resp, client_addr).unwrap();
    tokio::time::timeout(Duration::from_secs(2), client_sock.readable())
        .await
        .unwrap()
        .unwrap();
    driver.step();
    let (n, _) = peer_sock.recv_from(&mut rx).unwrap();
    assert!(matches!(
        peer.decapsulate(Some(client_addr.ip()), &rx[..n], &mut out),
        TunnResult::Done
    ));

    // 1. Packet from a source IP outside AllowedIPs is dropped before smoltcp.
    let blocked = ipv4_udp(disallowed_src, client_ip, 12_345, b"blocked");
    let enc = wire_bytes(peer.encapsulate(&blocked, &mut out)).unwrap();
    peer_sock.send_to(enc, client_addr).unwrap();
    tokio::time::timeout(Duration::from_secs(2), client_sock.readable())
        .await
        .unwrap()
        .unwrap();
    driver.step();
    assert!(!driver.sockets.get::<udp::Socket>(handle).can_recv());

    // 2. Packet from a source IP inside AllowedIPs passes to smoltcp.
    let ok = ipv4_udp(allowed_src, client_ip, 12_345, b"allowed");
    let enc = wire_bytes(peer.encapsulate(&ok, &mut out)).unwrap();
    peer_sock.send_to(enc, client_addr).unwrap();
    tokio::time::timeout(Duration::from_secs(2), client_sock.readable())
        .await
        .unwrap()
        .unwrap();
    driver.step();
    let mut recv_buf = [0u8; 64];
    let (len, meta) = driver
        .sockets
        .get_mut::<udp::Socket>(handle)
        .recv_slice(&mut recv_buf)
        .unwrap();
    assert_eq!(&recv_buf[..len], b"allowed");
    assert_eq!(meta.endpoint.addr, IpAddress::Ipv4(allowed_src));
}
