use super::*;

fn args(exit: &str) -> ExitArgs {
    ExitArgs {
        exit: Some(exit.into()),
        ..ExitArgs::default()
    }
}

#[test]
fn a_password_in_the_url_is_refused_without_repeating_it() {
    let err = args("socks5://alice:s3cret@127.0.0.1:1080")
        .exit(&PublicExit::None)
        .unwrap_err()
        .to_string();
    assert!(err.contains("leave the password out"), "{err}");
    assert!(!err.contains("s3cret"));
    assert_eq!(
        args("system").exit(&PublicExit::None).unwrap(),
        Some(Exit::System)
    );
    assert_eq!(
        args("direct").exit(&PublicExit::None).unwrap(),
        Some(Exit::System)
    );
    assert_eq!(args("none").exit(&PublicExit::None).unwrap(), Some(Exit::None));
    assert_eq!(
        args("tor").exit(&PublicExit::None).unwrap(),
        Some(Exit::Tor(TorConfig::default()))
    );
}

#[test]
fn tor_bridge_flag_configures_tor_exit_and_rejects_other_exits() {
    let bridge = "obfs4 192.0.2.1:443 0123456789ABCDEF0123456789ABCDEF01234567 cert=abcd iat-mode=0";
    let a = ExitArgs {
        tor_bridge: vec![bridge.into()],
        ..ExitArgs::default()
    };
    assert_eq!(
        a.exit(&PublicExit::None).unwrap(),
        Some(Exit::Tor(TorConfig::new(vec![bridge.into()]).unwrap()))
    );
    let conflict = ExitArgs {
        exit: Some("system".into()),
        tor_bridge: vec![bridge.into()],
        ..ExitArgs::default()
    };
    assert!(conflict.exit(&PublicExit::None).is_err());
}

#[test]
fn wg_flag_loads_wireguard_conf_without_leaking_keys() {
    let dir = tempfile::tempdir().unwrap();
    let conf = dir.path().join("wg0.conf");
    let priv_key = "yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBmk=";
    let pub_key = "xTIBA5rboUvnH4htodjb6e697QjLERt1NAB4mZqp8Dg=";
    std::fs::write(
        &conf,
        format!(
            "[Interface]\nPrivateKey = {priv_key}\nAddress = 10.66.0.2/32\n\
             [Peer]\nPublicKey = {pub_key}\nEndpoint = vpn.example.com:51820\nAllowedIPs = 0.0.0.0/0\n"
        ),
    )
    .unwrap();
    let parsed = ExitArgs {
        wg: Some(conf),
        ..ExitArgs::default()
    }
    .exit(&PublicExit::None)
    .unwrap();
    let Some(Exit::WireGuard(wg)) = parsed else {
        unreachable!("a WireGuard exit");
    };
    assert_eq!(wg.endpoint.host, "vpn.example.com");
    assert!(!Exit::WireGuard(wg).public().to_string().contains(priv_key));
}

#[test]
fn the_password_comes_from_a_file_and_names_from_a_flag() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("pw");
    std::fs::write(&file, "s3cret\nignored\n").unwrap();
    let a = ExitArgs {
        exit: Some("socks5://alice@127.0.0.1:1080".into()),
        password_file: Some(file),
        names: Some(ProxyNames::Host),
        ..ExitArgs::default()
    };
    let Some(Exit::Socks5(p)) = a.exit(&PublicExit::None).unwrap() else {
        unreachable!("a SOCKS5 exit");
    };
    assert_eq!(p.auth().unwrap().password, "s3cret");
    assert_eq!(p.names(), ProxyNames::Host);
}

#[test]
fn names_go_through_the_proxy_unless_the_host_is_asked_for() {
    let Some(Exit::Socks5(p)) = args("socks5://127.0.0.1:1080").exit(&PublicExit::None).unwrap() else {
        unreachable!("a SOCKS5 exit");
    };
    assert_eq!(p.names(), ProxyNames::Proxy);
    let Some(Exit::Http(p)) = line("1.2.3.4:3128").exit(&http_exit()).unwrap() else {
        unreachable!("an HTTP exit");
    };
    assert_eq!(p.names(), ProxyNames::Proxy, "a line names no resolver");
    assert!(HOST_NAMES_WARNING.contains("DNS") && HOST_NAMES_WARNING.contains("internet provider"));
}

fn http_exit() -> PublicExit {
    "http://h.example:3128".parse::<Exit>().unwrap().public()
}

fn line(text: &str) -> ExitArgs {
    ExitArgs {
        proxy: Some(text.into()),
        ..ExitArgs::default()
    }
}

#[test]
fn a_proxy_line_sets_the_type_and_keeps_the_current_one_without_a_scheme() {
    let Some(Exit::Socks5(p)) = line("socks5h://1.2.3.4:1080").exit(&PublicExit::None).unwrap() else {
        unreachable!("a SOCKS5 exit");
    };
    assert_eq!((p.host(), p.port()), ("1.2.3.4", 1080));
    let kept = line("1.2.3.4:3128").exit(&http_exit()).unwrap();
    assert!(matches!(kept, Some(Exit::Http(_))), "the profile's type is kept");
    let err = line("1.2.3.4:3128")
        .exit(&PublicExit::None)
        .unwrap_err()
        .to_string();
    assert!(err.contains("names no type"), "{err}");
}

#[test]
fn a_line_with_a_password_is_refused_on_the_command_line() {
    for with_password in ["socks5://u:s3cret@1.2.3.4:1080", "1.2.3.4:3128:u:s3cret"] {
        let err = line(with_password).exit(&http_exit()).unwrap_err().to_string();
        assert!(err.contains("--proxy -") && !err.contains("s3cret"), "{err}");
    }
}

#[test]
fn a_bad_line_is_refused_without_repeating_it() {
    for bad in [
        "https://u:s3cret@1.2.3.4:443",
        "u:s3cret@1.2.3.4",
        "u:s3cret%zz@1.2.3.4:1",
    ] {
        let err = line(bad).exit(&PublicExit::None).unwrap_err().to_string();
        assert!(!err.contains("s3cret"), "{bad}: {err}");
    }
}

#[test]
fn a_profile_turned_to_tor_is_warned_once() {
    let tor = Exit::Tor(TorConfig::default());
    let warning = tor_warning(&tor, &PublicExit::None).unwrap();
    assert!(warning.contains("not recommended for AI agents"), "{warning}");
    assert!(tor_warning(&tor, &tor.public()).is_none(), "already on Tor");
    assert!(tor_warning(&Exit::None, &PublicExit::None).is_none());
}
