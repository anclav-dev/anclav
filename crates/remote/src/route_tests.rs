#![allow(clippy::unwrap_used, reason = "unit tests fail by panicking")]

use super::*;

const PRIVATE: &str = "yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBmk=";
const PUBLIC: &str = "xTIBA5rboUvnH4htodjb6e697QjLERt1NAB4mZqp8Dg=";

fn sample_wg() -> Exit {
    let conf = format!(
        "[Interface]\nPrivateKey = {PRIVATE}\nAddress = 10.66.0.2/32\nDNS = 10.66.0.1\n\
         [Peer]\nPublicKey = {PUBLIC}\nEndpoint = 127.0.0.1:51820\nAllowedIPs = 0.0.0.0/0\n"
    );
    Exit::WireGuard(Box::new(WireGuard::from_conf(&conf).unwrap()))
}

#[test]
fn dialer_classifies_route_vs_server_hops_for_proxy_and_wireguard() {
    let wg = RouteDialer::from_route(&sample_wg()).unwrap();
    let tunnel_detail = ExitError::EntryDown {
        why: Why::EntryTunnelDown,
        detail: Some("no answer".into()),
    };
    assert_eq!(
        wg.classify_error(&tunnel_detail),
        (ServerHop::Route, "the WireGuard tunnel: no answer".into())
    );
    let tunnel_timeout = ExitError::EntryDown {
        why: Why::EntryTimedOut,
        detail: None,
    };
    assert_eq!(
        wg.classify_error(&tunnel_timeout),
        (ServerHop::Route, "the WireGuard tunnel: timed out".into())
    );
    let tunnel_down = ExitError::EntryDown {
        why: Why::EntryTunnelDown,
        detail: None,
    };
    assert_eq!(
        wg.classify_error(&tunnel_down),
        (ServerHop::Route, "the WireGuard tunnel is down".into())
    );

    let target_unreachable = ExitError::Down {
        why: Why::ProxyUnreachable,
        detail: Some("refused".into()),
    };
    assert_eq!(
        wg.classify_error(&target_unreachable),
        (ServerHop::Server, "via WireGuard: cannot reach the server".into())
    );
    let target_timeout = ExitError::Down {
        why: Why::ProxyTimedOut,
        detail: None,
    };
    assert_eq!(
        wg.classify_error(&target_timeout),
        (
            ServerHop::Server,
            "via WireGuard: timed out reaching the server".into()
        )
    );
    for err in [
        &tunnel_detail,
        &tunnel_timeout,
        &tunnel_down,
        &target_unreachable,
        &target_timeout,
    ] {
        let (_, msg) = wg.classify_error(err);
        assert!(
            !msg.to_ascii_lowercase().contains("proxy") && !msg.to_ascii_lowercase().contains("entry"),
            "WireGuard server error must not leak proxy/entry wording: {msg}"
        );
    }

    let proxy_exit: Exit = "socks5://127.0.0.1:1080".parse().unwrap();
    let proxy = RouteDialer::from_route(&proxy_exit).unwrap();
    let (hop, msg) = proxy.classify_error(&target_unreachable);
    assert_eq!(hop, ServerHop::Route);
    assert!(msg.starts_with("the proxy: "), "{msg}");

    let refused = ExitError::Answered(anclav_net::ProxyAnswer::Socks5(5));
    let (hop, msg) = proxy.classify_error(&refused);
    assert_eq!(hop, ServerHop::Server);
    assert!(msg.starts_with("the proxy: "), "{msg}");
}

#[tokio::test]
async fn wireguard_dialer_rejects_ipv6_literals_cleanly() {
    let dialer = RouteDialer::from_route(&sample_wg()).unwrap();
    for host in ["fe80::1", "::1", "[2001:db8::1]"] {
        let target = Target {
            host: Host::Name(host.into()),
            port: 22,
        };
        let err = dialer.connect(&target).await.unwrap_err();
        assert_eq!(err.why(), Why::NoAddress, "{host}: {err}");
        let (hop, msg) = dialer.classify_error(&err);
        assert_eq!(hop, ServerHop::Server);
        assert!(msg.starts_with("via WireGuard: "), "{msg}");
    }
}
