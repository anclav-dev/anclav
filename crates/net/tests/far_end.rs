//! ADR 0035 end to end: a guest's name never reaches a far end of ours (a proxy on
//! this computer, a WireGuard entry's resolver) as something unchecked.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test helpers fail the test on purpose"
)]

mod support;

use std::net::Ipv4Addr;
use std::os::unix::net::UnixStream;

use anclav_net::test_peer::{CLIENT_ADDRESS, PEER_DNS, TestPeer};
use anclav_net::{Config, Entry, Exit, Network, Proxy, WgConfig, WgKeys};

use support::{GATEWAY, GUEST, GUEST_MAC, Guest, echo_socks5};

const RESOLVER: (Ipv4Addr, u16) = (Ipv4Addr::new(10, 0, 2, 3), 53);

/// The fake address the network's resolver gives `name`.
fn fake_address(g: &mut Guest, name: &str, port: u16) -> Ipv4Addr {
    let mut query = vec![0x12, 0x34, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0];
    for label in name.split('.') {
        query.push(u8::try_from(label.len()).unwrap());
        query.extend_from_slice(label.as_bytes());
    }
    query.extend_from_slice(&[0, 0, 1, 0, 1]);
    let (reply, _) = g.ask_udp(port, RESOLVER, &query);
    let n = reply.len();
    Ipv4Addr::new(reply[n - 4], reply[n - 3], reply[n - 2], reply[n - 1])
}

#[test]
fn a_proxy_on_this_computer_is_never_handed_a_guest_name() {
    let (port, requests) = echo_socks5();
    let exit = Exit::Socks5(Proxy::new("127.0.0.1", port, None).unwrap());
    let mut g = Guest::start(exit);
    let ip = fake_address(&mut g, "127.0.0.1.nip.io", 5300);
    let h = g.tcp(ip, 6379, 43000);
    g.until("the reset", |g| !g.sock(h).is_open());
    // The proxy was only asked for the public resolvers (whose answers this echo
    // server cannot give), never for the name.
    // (The echo server also reports how each connection ended.)
    let asked: Vec<String> = requests.try_iter().filter(|r| r.contains(':')).collect();
    assert_eq!(asked, ["1.1.1.1:443", "8.8.8.8:443"]);
    g.logged(&["127.0.0.1.nip.io:6379"]);
}

#[test]
fn the_system_network_behind_a_wireguard_entry_never_reaches_a_private_answer() {
    let peer = TestPeer::start();
    let (private_key, peer_public_key) = TestPeer::keys();
    let keys = WgKeys {
        private_key,
        peer_public_key,
        preshared_key: None,
    };
    let wg = WgConfig::new(
        keys,
        CLIENT_ADDRESS,
        vec![PEER_DNS],
        1420,
        ("127.0.0.1".into(), peer.port),
        vec![(Ipv4Addr::UNSPECIFIED, 0)],
        None,
    )
    .unwrap();
    let (guest_end, host_end) = UnixStream::pair().unwrap();
    let log = tempfile::tempdir().unwrap();
    let cfg = Config {
        exit: Exit::System,
        entry: Entry::WireGuard(Box::new(wg)),
        guest_mac: GUEST_MAC,
        guest: GUEST,
        prefix_len: 24,
        gateway: GATEWAY,
        dns: RESOLVER.0,
        log: log.path().join("net.log"),
        log_keep_days: 7,
        log_rotate_bytes: anclav_net::ROTATE_AT,
        blocked: vec![],
        local: anclav_net::LocalRoutes::default(),
        echo: None,
        exit_pin: anclav_net::ExitPin::Off,
        pin_check_interval: None,
        journal: None,
    };
    let net = Network::new(host_end, &cfg).unwrap();
    std::thread::spawn(move || net.run());
    let mut g = Guest::from_nic(guest_end, log);

    // A public answer goes through: the peer serves HTTP on its address.
    let public = fake_address(&mut g, "www.example", 5301);
    let h = g.tcp(public, 80, 43001);
    g.until("the handshake", |g| g.sock(h).may_send());

    // The tunnel's resolver answers a private address for this one: refused.
    let lan = fake_address(&mut g, "lan.example", 5302);
    let h = g.tcp(lan, 80, 43002);
    g.until("the reset", |g| !g.sock(h).is_open());
    g.logged(&["lan.example:80", "private network address"]);
    assert!(peer.seen().iter().any(|s| s == "dns lan.example"));
}
