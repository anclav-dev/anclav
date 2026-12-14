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
