use std::net::Ipv4Addr;

use boringtun::noise::rate_limiter::RateLimiter;
use smoltcp::phy::ChecksumCapabilities;
use smoltcp::wire::{IpAddress, IpProtocol, Ipv4Packet, Ipv4Repr, UdpPacket, UdpRepr};

use super::*;
use crate::wg::WgKeys;

/// Counts the handshake initiations (WireGuard message type 1) a silent endpoint
/// receives while the tunnel ticks for `how_long`, the guest trying meanwhile.
fn initiations_within(how_long: Duration) -> usize {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let silent = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    silent.set_nonblocking(true).unwrap();
    let port = silent.local_addr().unwrap().port();
    let keys = WgKeys {
        private_key: [1; 32],
        peer_public_key: *PublicKey::from(&StaticSecret::from([2; 32])).as_bytes(),
        preshared_key: None,
    };
    let cfg = WgConfig::new(
        keys,
        [10, 66, 0, 2].into(),
        vec![[10, 66, 0, 1].into()],
        1420,
        ("127.0.0.1".into(), port),
        vec![([0, 0, 0, 0].into(), 0)],
        None,
    )
    .unwrap();
    let _inside = rt.enter();
    let mut tunnel = Tunnel::new(&cfg);
    tunnel.attach();
    let t = Instant::now();
    while t.elapsed() < how_long {
        tunnel.tick(Instant::now());
        tunnel.wants_out(Instant::now());
        std::thread::sleep(Duration::from_millis(50));
    }
    let mut buf = [0u8; 2048];
    let mut count = 0;
    while let Ok(n) = silent.recv(&mut buf) {
        count += usize::from(n > 0 && buf[0] == 1);
    }
    count
}

#[test]
fn a_handshake_on_its_way_is_never_replaced_by_one_of_ours() {
    // WireGuard's own resend comes after 5 s; ours only after it gave up (90 s).
    assert_eq!(initiations_within(Duration::from_millis(4500)), 1);
}

fn wire_bytes(res: TunnResult<'_>) -> Option<&[u8]> {
    match res {
        TunnResult::WriteToNetwork(bytes) => Some(bytes),
        _ => None,
    }
}

struct TestPair {
    tunnel: Tunnel,
    client_addr: SocketAddr,
    client_pub: PublicKey,
    peer: Tunn,
    peer_pub: PublicKey,
    peer_sock: std::net::UdpSocket,
    peer_addr: SocketAddr,
    last_init: Vec<u8>,
}

async fn establish_pair() -> TestPair {
    let client_priv = [11u8; 32];
    let peer_priv = [22u8; 32];
    let client_pub = PublicKey::from(&StaticSecret::from(client_priv));
    let peer_pub = PublicKey::from(&StaticSecret::from(peer_priv));

    let peer_sock = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    peer_sock.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
    let peer_addr = peer_sock.local_addr().unwrap();

    let cfg = WgConfig::new(
        WgKeys {
            private_key: client_priv,
            peer_public_key: *peer_pub.as_bytes(),
            preshared_key: None,
        },
        Ipv4Addr::new(10, 66, 0, 2),
        vec![Ipv4Addr::new(10, 66, 0, 1)],
        1420,
        ("127.0.0.1".into(), peer_addr.port()),
        vec![(Ipv4Addr::UNSPECIFIED, 0)],
        None,
    )
    .unwrap();
    let mut tunnel = Tunnel::new(&cfg);
    tunnel.attach();
    let client_sock = tunnel.socket().unwrap();
    let client_addr = SocketAddr::from(([127, 0, 0, 1], client_sock.local_addr().unwrap().port()));

    let mut peer = Tunn::new(StaticSecret::from(peer_priv), client_pub, None, None, 7, None);
    let mut rx = vec![0u8; 2048];
    let (n, from) = peer_sock.recv_from(&mut rx).unwrap();
    assert_eq!(from, client_addr);
    let last_init = rx[..n].to_vec();

    let mut out = vec![0u8; 2048];
    let resp = wire_bytes(peer.decapsulate(Some(from.ip()), &last_init, &mut out)).unwrap();
    peer_sock.send_to(resp, client_addr).unwrap();
    tokio::time::timeout(Duration::from_secs(2), client_sock.readable())
        .await
        .unwrap()
        .unwrap();
    tunnel.receive(|_| {});
    assert!(tunnel.up());
    assert_eq!(tunnel.wire.roamed.map(|(a, _)| a), Some(peer_addr));

    // Complete responder side by feeding the client's keepalive.
    let (n, _) = peer_sock.recv_from(&mut rx).unwrap();
    assert!(matches!(
        peer.decapsulate(Some(client_addr.ip()), &rx[..n], &mut out),
        TunnResult::Done
    ));

    TestPair {
        tunnel,
        client_addr,
        client_pub,
        peer,
        peer_pub,
        peer_sock,
        peer_addr,
        last_init,
    }
}

fn ipv4_udp(src: Ipv4Addr, dst: Ipv4Addr, payload: &[u8]) -> Vec<u8> {
    let udp = UdpRepr {
        src_port: 53,
        dst_port: 40_000,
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

async fn send_and_receive(
    sender: &std::net::UdpSocket,
    target: SocketAddr,
    data: &[u8],
    tunnel: &mut Tunnel,
    mut deliver: impl FnMut(&mut [u8]),
) {
    let client_sock = tunnel.socket().unwrap();
    sender.send_to(data, target).unwrap();
    tokio::time::timeout(Duration::from_secs(2), client_sock.readable())
        .await
        .unwrap()
        .unwrap();
    tunnel.receive(&mut deliver);
}

#[tokio::test]
async fn unauthenticated_datagrams_and_cookie_replies_never_hijack_roamed() {
    let mut p = Box::pin(establish_pair()).await;
    let attacker = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    attacker.set_nonblocking(true).unwrap();

    // 1. 0-byte datagram must be dropped before `decapsulate` and never roam.
    send_and_receive(&attacker, p.client_addr, &[], &mut p.tunnel, |_| {}).await;
    assert_eq!(p.tunnel.wire.roamed.map(|(a, _)| a), Some(p.peer_addr));

    // 2. Garbage and malformed short packets must never roam.
    let garbage: &[&[u8]] = &[&[1], &[4, 0, 0, 0], &[4; 31], &[4; 64], &[9; 148], &[3; 64]];
    for pkt in garbage {
        send_and_receive(&attacker, p.client_addr, pkt, &mut p.tunnel, |_| {}).await;
        assert_eq!(p.tunnel.wire.roamed.map(|(a, _)| a), Some(p.peer_addr));
    }

    // 3. Handshake flood exceeding boringtun's rate limit triggers an outgoing
    // CookieReply (type 3): it must be sent to `attacker` (not `peer_addr`) and
    // must never hijack `wire.roamed`.
    let mut attacker_tunn = Tunn::new(StaticSecret::from([99u8; 32]), p.client_pub, None, None, 9, None);
    let mut out = vec![0u8; 2048];
    for _ in 0..12 {
        let init = wire_bytes(attacker_tunn.format_handshake_initiation(&mut out, true)).unwrap();
        send_and_receive(&attacker, p.client_addr, init, &mut p.tunnel, |_| {}).await;
    }
    let mut got_cookie_reply = false;
    let mut buf = [0u8; 2048];
    while let Ok(n) = attacker.recv(&mut buf) {
        if n == 64 && buf[0] == WG_COOKIE_REPLY {
            got_cookie_reply = true;
        }
    }
    assert!(
        got_cookie_reply,
        "expected rate-limited CookieReply sent back to attacker"
    );
    p.peer_sock.set_nonblocking(true).unwrap();
    assert!(
        p.peer_sock.recv(&mut buf).is_err(),
        "peer must not receive CookieReply meant for attacker"
    );
    assert_eq!(p.tunnel.wire.roamed.map(|(a, _)| a), Some(p.peer_addr));

    // 4. An incoming CookieReply (type 3) keyed only by the peer's public key
    // succeeds inside `decapsulate` with `Done` but must never hijack `roamed`.
    let limiter = RateLimiter::new(&p.peer_pub, 0);
    let mut cookie_buf = [0u8; 64];
    let cookie_err = limiter
        .verify_packet(Some(p.client_addr.ip()), &p.last_init, &mut cookie_buf)
        .unwrap_err();
    let cookie_reply = wire_bytes(cookie_err).unwrap();
    send_and_receive(&attacker, p.client_addr, cookie_reply, &mut p.tunnel, |_| {}).await;
    assert_eq!(p.tunnel.wire.roamed.map(|(a, _)| a), Some(p.peer_addr));
}

#[tokio::test]
async fn authenticated_data_and_keepalive_roam_endpoint() {
    let mut p = Box::pin(establish_pair()).await;
    let mut out = vec![0u8; 2048];

    // Authenticated data packet from a new peer address roams `wire.roamed`.
    let moved1 = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    let moved1_addr = moved1.local_addr().unwrap();
    let plain = ipv4_udp(Ipv4Addr::new(10, 66, 0, 1), Ipv4Addr::new(10, 66, 0, 2), b"hi");
    let enc = wire_bytes(p.peer.encapsulate(&plain, &mut out)).unwrap();
    let mut delivered = Vec::new();
    send_and_receive(&moved1, p.client_addr, enc, &mut p.tunnel, |pkt| {
        delivered.push(pkt.to_vec());
    })
    .await;
    assert_eq!(delivered.len(), 1);
    assert_eq!(p.tunnel.wire.roamed.map(|(a, _)| a), Some(moved1_addr));

    // Authenticated keepalive (`Done` from a type-4 packet >= 32 B) also roams.
    let moved2 = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    let moved2_addr = moved2.local_addr().unwrap();
    let ka = wire_bytes(p.peer.encapsulate(&[], &mut out)).unwrap();
    send_and_receive(&moved2, p.client_addr, ka, &mut p.tunnel, |_| {}).await;
    assert_eq!(p.tunnel.wire.roamed.map(|(a, _)| a), Some(moved2_addr));
}
