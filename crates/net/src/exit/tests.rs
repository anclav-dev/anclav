use super::*;

#[test]
fn labels_and_debug_never_show_the_password() {
    let auth = Auth {
        user: "u".into(),
        password: "s3cret".into(),
    };
    let p = Proxy::new("proxy.example", 1080, Some(auth)).unwrap();
    let exit = Exit::Socks5(p);
    assert_eq!(exit.label(), "socks5 proxy.example:1080");
    assert!(!format!("{exit:?}").contains("s3cret"));
}

#[test]
fn targets_print_as_host_and_port() {
    let t = Target {
        host: Host::Name("example.com".into()),
        port: 443,
    };
    assert_eq!(t.to_string(), "example.com:443");
    let t = Target {
        host: Host::Ip(Ipv4Addr::new(1, 1, 1, 1)),
        port: 80,
    };
    assert_eq!(t.to_string(), "1.1.1.1:80");
    // RFC 9110 §9.3.6: IPv6 literals in CONNECT authority must be bracketed once.
    let v6 = Target {
        host: Host::Name("::1".into()),
        port: 1080,
    };
    assert_eq!(v6.to_string(), "[::1]:1080");
    let v6_full = Target {
        host: Host::Name("2001:db8::1".into()),
        port: 443,
    };
    assert_eq!(v6_full.to_string(), "[2001:db8::1]:443");
    let v6_bracketed = Target {
        host: Host::Name("[::1]".into()),
        port: 1080,
    };
    assert_eq!(v6_bracketed.to_string(), "[::1]:1080");
}

#[test]
fn proxies_are_checked_once_where_they_are_made() {
    assert!(Proxy::new("", 1080, None).is_err());
    assert!(Proxy::new("a b", 1080, None).is_err());
    assert!(Proxy::new("h", 0, None).is_err());
    let long = Auth {
        user: "u".repeat(256),
        password: "p".into(),
    };
    assert!(Proxy::new("h", 1, Some(long)).is_err());
}

#[tokio::test]
async fn a_proxy_that_cannot_be_reached_is_the_exit_down() {
    let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = closed.local_addr().unwrap().port();
    drop(closed);
    let exit = Exit::Http(Proxy::new("127.0.0.1", port, None).unwrap());
    let t = Target {
        host: Host::Name("example.com".into()),
        port: 443,
    };
    let err = exit.connect(&t).await.err().unwrap();
    assert!(err.exit_down(), "{err}");
    assert_eq!(err.why(), Why::ProxyUnreachable);
    assert!(!ExitError::Refused(Why::NoExit).exit_down());
    let probed = exit.probe().await.unwrap().unwrap_err();
    assert_eq!(probed.why(), Why::ProxyUnreachable);
    assert!(Exit::System.probe().await.is_none());
}

#[tokio::test]
async fn no_exit_refuses_everything() {
    let t = Target {
        host: Host::Name("example.com".into()),
        port: 443,
    };
    assert!(matches!(Exit::None.connect(&t).await, Err(ExitError::Refused(_))));
}

#[tokio::test]
async fn a_guests_system_exit_through_a_local_entry_proxy_refuses_host_and_private_ip_targets() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let proxy = Proxy::new("127.0.0.1", port, None).unwrap();
    let entry = EntryRuntime::new(&crate::entry::Entry::socks5(proxy));

    // Loopback and private IP targets are refused before any proxy handshake.
    for ip in [Ipv4Addr::LOCALHOST, Ipv4Addr::new(192, 168, 1, 10)] {
        let target = Target {
            host: Host::Ip(ip),
            port: 80,
        };
        let guard = Guard::guest(false);
        let err = Exit::System
            .connect_guarded(&entry, &guard, &target)
            .await
            .unwrap_err();
        assert!(
            matches!(err, ExitError::Refused(Why::Policy(_))),
            "expected policy refusal for {ip}, got {err:?}"
        );
    }

    // A local entry proxy named "localhost" is recognised too, before any connection.
    let accept = tokio::spawn(async move {
        let _ = listener.accept().await;
    });
    let localhost_entry = EntryRuntime::new(&crate::entry::Entry::http(
        Proxy::new("localhost", port, None).unwrap(),
    ));
    let target = Target {
        host: Host::Ip(Ipv4Addr::new(10, 0, 0, 5)),
        port: 80,
    };
    let err = Exit::System
        .connect_guarded(&localhost_entry, &Guard::guest(false), &target)
        .await
        .unwrap_err();
    assert!(
        matches!(err, ExitError::Refused(Why::Policy(_))),
        "expected policy refusal via localhost entry proxy, got {err:?}"
    );
    tokio::task::yield_now().await;
    assert!(!accept.is_finished(), "the entry proxy was never contacted");
    accept.abort();
}
