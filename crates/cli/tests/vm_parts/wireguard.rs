//! A machine whose exit is a WireGuard tunnel (part of the `vm` test binary):
//! its DNS, its traffic and its location lookups go through the tunnel.

use super::{Anclav, facts, one_vm};

/// Runs inside the guest through the WireGuard test peer; `name=result` lines.
const THROUGH_THE_TUNNEL: &str = r#"
echo "dns=$(getent hosts anything.example.test | awk '{print $1}')"
echo "bytes=$(curl -sS -m 30 -o /dev/null -w '%{size_download}' http://anything.example.test/bytes/1000000)"
curl -sS -m 1 -o /dev/null http://192.168.1.1/ 2>/dev/null; echo "lan=$?"
echo "mtu=$(cat /sys/class/net/eth0/mtu)"
ping -c1 -W3 203.0.113.80 >/dev/null 2>&1; echo "ping=$?"
python3 - <<'PY'
import socket
s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
s.settimeout(5)
s.sendto(b"q" * 1200, ("203.0.113.80", 7))
print("udp=%d" % len(s.recvfrom(2048)[0]))
PY
"#;

#[test]
#[ignore = "boots a VM; run with cargo xtask vm-test"]
fn a_machine_goes_out_through_wireguard() {
    use anclav_net::test_peer::TestPeer;
    use base64::Engine as _;
    let _one = one_vm();
    let peer = TestPeer::start();
    let conf = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(conf.path(), peer.conf()).unwrap();
    let arg = format!("wireguard:{}", conf.path().display());
    let e = Anclav::new("WG Test", "wg-test", &["--exit", &arg]);
    // The peer answers the location lookups inside the tunnel with a CA of its own.
    let ca = base64::engine::general_purpose::STANDARD.encode(peer.ca_der());
    let lines: Vec<&str> = ca
        .as_bytes()
        .chunks(64)
        .map(|l| std::str::from_utf8(l).unwrap())
        .collect();
    let trusted = e.data().join("test-locate-ca.pem");
    let pem = format!(
        "{}-----BEGIN CERTIFICATE-----\n{}\n-----END CERTIFICATE-----\n",
        std::fs::read_to_string(&trusted).unwrap(),
        lines.join("\n")
    );
    std::fs::write(&trusted, pem).unwrap();
    let private_key = peer
        .conf()
        .lines()
        .find_map(|l| l.strip_prefix("PrivateKey = "))
        .unwrap()
        .to_owned();
    let shown = e.ok(&["show", "wg-test"]);
    assert!(
        shown.contains("wireguard 127.0.0.1:") && !shown.contains(&private_key),
        "{shown}"
    );
    e.ok(&["start", "wg-test"]);

    let f = facts(&e.ok(&["ssh", "wg-test", THROUGH_THE_TUNNEL]));
    assert_eq!(f["dns"], "203.0.113.80", "DNS through the tunnel: {f:?}");
    assert_eq!(f["bytes"], "1000000", "{f:?}");
    assert_eq!(f["lan"], "7", "{f:?}");
    assert_eq!(f["mtu"], "1420", "{f:?}");
    assert_eq!(f["ping"], "0", "{f:?}");
    assert_eq!(f["udp"], "1200", "{f:?}");
    let seen = peer.seen();
    assert!(seen.contains(&"dns anything.example.test".to_owned()), "{seen:?}");
    assert!(seen.contains(&"http /bytes/1000000".to_owned()), "{seen:?}");
    // Asked over HTTPS inside the tunnel, each service once, from the host's side.
    assert!(seen.iter().any(|s| s.starts_with("https ")), "{seen:?}");
    for service in ["cloudflare.com", "api.country.is", "ipinfo.io"] {
        let asked = seen
            .iter()
            .filter(|s| s.starts_with(&format!("https {service} ")))
            .count();
        assert!(asked <= 1, "{service} once: {seen:?}");
    }
    assert!(e.ok(&["list"]).contains("tunnel up"));
    let log = e.net_log();
    assert!(
        log.contains(r#""proto":"udp""#) && !log.contains(&private_key),
        "{log}"
    );

    e.ok(&["stop", "wg-test"]);
    e.ok(&["rm", "wg-test"]);
}
