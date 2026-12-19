use super::*;

const PRIVATE: &str = "yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBmk=";
const PUBLIC: &str = "xTIBA5rboUvnH4htodjb6e697QjLERt1NAB4mZqp8Dg=";

fn wg() -> WireGuard {
    let conf = format!(
        "[Interface]\nPrivateKey = {PRIVATE}\nAddress = 10.66.0.2/32\n[Peer]\nPublicKey = {PUBLIC}\n\
         Endpoint = vpn.example.com:51820\nAllowedIPs = 0.0.0.0/0\n"
    );
    WireGuard::from_conf(&conf).unwrap()
}

#[test]
fn entry_splits_round_trips_and_never_serializes_secrets() {
    let proxy = EntryConfig::Socks5(
        Proxy::new(
            "entry.example",
            1080,
            Some(Credentials {
                user: "u".into(),
                password: "top-secret-password".into(),
            }),
        )
        .unwrap(),
    );
    let tor = EntryConfig::Tor { port: 9050 };
    let wg_entry = EntryConfig::WireGuard(Box::new(wg()));
    let ssh = EntryConfig::SshServer(ServerId::try_from("0123456789abcdef").unwrap());
    for cfg in [EntryConfig::Off, proxy, tor, wg_entry, ssh] {
        let (route, secrets) = cfg.split();
        let json = serde_json::to_string(&route).unwrap();
        assert!(!json.contains("top-secret-password"), "{json}");
        assert!(!json.contains(PRIVATE), "{json}");
        let back: EntryRoute = serde_json::from_str(&json).unwrap();
        assert_eq!(back.join(secrets).unwrap(), cfg);
    }
}

#[test]
fn incompatible_entry_and_exit_combinations_are_rejected() {
    let wg_exit = PublicExit::WireGuard(Box::new(match crate::Exit::WireGuard(Box::new(wg())).public() {
        PublicExit::WireGuard(w) => *w,
        _ => unreachable!(),
    }));
    let http_exit = PublicExit::Http(PublicProxy {
        host: "exit.example".into(),
        port: 8080,
        user: None,
        names: ProxyNames::Proxy,
    });
    let tor = EntryRoute::Tor { port: 9050 };
    let wg_entry = EntryConfig::WireGuard(Box::new(wg())).split().0;
    let ssh_entry = EntryRoute::SshServer {
        server_id: ServerId::try_from("0123456789abcdef").unwrap(),
    };

    // Compatible combos
    assert_eq!(validate_entry_for_exit(&EntryRoute::Off, &wg_exit), Ok(()));
    assert_eq!(validate_entry_for_exit(&tor, &http_exit), Ok(()));
    assert_eq!(validate_entry_for_exit(&wg_entry, &http_exit), Ok(()));
    assert_eq!(validate_entry_for_exit(&ssh_entry, &http_exit), Ok(()));

    // Incompatible combos (strictly rejected, never bypassed)
    assert_eq!(
        validate_entry_for_exit(&tor, &wg_exit),
        Err(EntryError::IncompatibleWithWireGuardExit)
    );
    assert_eq!(
        validate_entry_for_exit(&ssh_entry, &wg_exit),
        Err(EntryError::IncompatibleWithWireGuardExit)
    );
    assert_eq!(
        validate_entry_for_exit(&wg_entry, &wg_exit),
        Err(EntryError::WireGuardOverWireGuardUnsupported)
    );
    assert_eq!(
        validate_entry_for_exit(&EntryRoute::Tor { port: 0 }, &http_exit),
        Err(EntryError::TorPort)
    );
    let host_proxy = |port| PublicProxy {
        host: "exit.example".into(),
        port,
        user: None,
        names: ProxyNames::Host,
    };
    let (host_dns_http, host_dns_socks) = (
        PublicExit::Http(host_proxy(8080)),
        PublicExit::Socks5(host_proxy(1080)),
    );
    assert_eq!(validate_entry_for_exit(&EntryRoute::Off, &host_dns_http), Ok(()));
    for route in [&tor, &wg_entry, &ssh_entry] {
        assert_eq!(
            validate_entry_for_exit(route, &host_dns_http),
            Err(EntryError::IncompatibleWithHostDns)
        );
        assert_eq!(
            validate_entry_for_exit(route, &host_dns_socks),
            Err(EntryError::IncompatibleWithHostDns)
        );
    }
}

#[test]
fn entry_override_defaults_to_inherit_and_round_trips() {
    let ov = EntryOverride::default();
    assert!(ov.is_inherit());
    let custom = EntryOverride::Custom(EntryRoute::Tor { port: 9150 });
    let json = serde_json::to_string(&custom).unwrap();
    assert_eq!(serde_json::from_str::<EntryOverride>(&json).unwrap(), custom);
    assert_eq!(
        serde_json::from_str::<EntryOverride>(r#"{"mode":"off"}"#).unwrap(),
        EntryOverride::Off
    );
}
