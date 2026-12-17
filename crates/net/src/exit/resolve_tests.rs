use super::*;

fn addrs(list: &[&str]) -> Vec<SocketAddr> {
    list.iter().map(|a| a.parse().unwrap()).collect()
}

fn lan() -> Vec<Network> {
    vec![
        Network {
            addr: "203.0.113.7".parse().unwrap(),
            mask: "255.255.255.0".parse().unwrap(),
        },
        Network {
            addr: "127.0.0.1".parse().unwrap(),
            mask: "255.0.0.0".parse().unwrap(),
        },
    ]
}

fn host_on(networks: Vec<Network>) -> Screen {
    Screen::ours_on(networks, false)
}

#[test]
fn a_name_that_points_at_the_host_or_its_lan_is_refused() {
    let err = allowed(addrs(&["127.0.0.1:80", "[::1]:80"]), &host_on(vec![])).unwrap_err();
    assert_eq!(err.to_string(), "loopback address");
    assert!(allowed(addrs(&["192.168.1.10:22"]), &host_on(vec![])).is_err());
    // A LAN with public addresses: the host's own network all the same.
    let err = allowed(addrs(&["203.0.113.50:443"]), &host_on(lan())).unwrap_err();
    assert_eq!(err.to_string(), Refusal::HostNetwork.as_str());
}

#[test]
fn only_public_ipv4_is_kept() {
    let ok = allowed(
        addrs(&["[2606:4700::1]:443", "10.0.0.1:443", "1.1.1.1:443"]),
        &host_on(lan()),
    )
    .unwrap();
    assert_eq!(ok, ["1.1.1.1:443".parse::<SocketAddrV4>().unwrap()]);
    // A global IPv6 address may well be a machine at home: never used.
    let err = allowed(addrs(&["[2a02:810d::5]:443"]), &host_on(vec![])).unwrap_err();
    assert!(err.to_string().contains("no IPv4"), "{err}");
}

#[test]
fn local_proxies_are_recognised() {
    assert!(is_local("127.0.0.1".parse().unwrap(), &[]));
    assert!(is_local("::1".parse().unwrap(), &[]));
    assert!(is_local("203.0.113.9".parse().unwrap(), &lan()));
    assert!(!is_local("1.1.1.1".parse().unwrap(), &lan()));
}

fn name(n: &str) -> Target {
    Target {
        host: Host::Name(n.into()),
        port: 443,
    }
}

/// A resolver that answers every name with `addr` and never touches the network.
fn answering(
    addr: &'static str,
) -> impl FnOnce(String, u16) -> std::future::Ready<std::io::Result<Vec<SocketAddr>>> {
    move |_, port| std::future::ready(Ok(vec![SocketAddr::new(addr.parse().unwrap(), port)]))
}

/// The far end's resolver, answering `addrs` (IPv6 ones only when asked for).
fn through(
    addrs: &'static [&'static str],
) -> impl FnOnce(String, bool) -> std::future::Ready<Result<Answers, ExitError>> {
    move |_, v6| {
        let mut found = Answers {
            with_v6: v6,
            ..Answers::default()
        };
        for a in addrs {
            match a.parse().unwrap() {
                std::net::IpAddr::V4(ip) => found.v4.push(ip),
                std::net::IpAddr::V6(ip) if v6 => found.v6.push(ip),
                std::net::IpAddr::V6(_) => {}
            }
        }
        std::future::ready(Ok(found))
    }
}

/// A far end's resolver that must not be asked: asking it fails the route.
fn never(_: String, _: bool) -> std::future::Ready<Result<Answers, ExitError>> {
    std::future::ready(Err(ExitError::Proxy(
        "the far end was asked to look a name up".into(),
    )))
}

#[tokio::test]
async fn a_far_end_elsewhere_gets_the_name_as_it_is() {
    let t = route(
        &name("example.com"),
        Names::Proxy,
        &Screen::elsewhere(),
        answering("127.0.0.1"),
        never,
    )
    .await
    .unwrap();
    assert_eq!(t, name("example.com"));
    // The app's own destinations through a far end of ours: names as they are too.
    let app = Screen::ours_on(lan(), false);
    let t = route(
        &name("example.com"),
        Names::Proxy,
        &app,
        answering("0.0.0.0"),
        never,
    )
    .await;
    assert_eq!(t.unwrap(), name("example.com"));
}

#[tokio::test]
async fn a_guest_name_for_a_far_end_of_ours_is_looked_up_through_it_and_checked() {
    let ours = Screen::ours_on(lan(), true);
    for (answer, why) in [
        (&["127.0.0.1"][..], Refusal::Loopback),
        (&["93.184.215.14", "10.0.0.5"][..], Refusal::PrivateNetwork),
        (&["169.254.169.254"][..], Refusal::LinkLocal),
        (&["203.0.113.9"][..], Refusal::HostNetwork),
    ] {
        let got = route(
            &name("x.example"),
            Names::Proxy,
            &ours,
            answering("1.1.1.1"),
            through(answer),
        )
        .await;
        assert!(
            matches!(got, Err(ExitError::Refused(Why::Policy(w))) if w == why),
            "{answer:?}: {got:?}"
        );
    }
    // Every answer passes: the SSH server (or what is behind an entry hop) gets
    // the checked address, never the name it would resolve again itself.
    let public = route(
        &name("example.com"),
        Names::Proxy,
        &ours,
        answering("127.0.0.1"),
        through(&["93.184.215.14", "93.184.215.15"]),
    )
    .await
    .unwrap();
    assert_eq!(public.host, Host::Ip("93.184.215.14".parse().unwrap()));
    // A proxy client on this computer keeps the name (its domain rules apply).
    let kept = route(
        &name("example.com"),
        Names::Proxy,
        &ours.clone().keeping_names(),
        answering("127.0.0.1"),
        through(&["93.184.215.14", "2606:2800:21f:cb07:6820:80da:af6b:8b2c"]),
    )
    .await
    .unwrap();
    assert_eq!(kept, name("example.com"));
}

#[tokio::test]
async fn a_name_kept_for_a_local_proxy_is_refused_for_any_bad_ipv6_answer() {
    let proxy = Screen::ours_on(lan(), true).keeping_names();
    for answer in [
        &["93.184.215.14", "::1"][..],
        &["93.184.215.14", "::ffff:127.0.0.1"][..],
        &["93.184.215.14", "::127.0.0.1"][..],
        &["93.184.215.14", "fd00:ec2::254"][..],
        &["93.184.215.14", "64:ff9b::a9fe:a9fe"][..],
        &["93.184.215.14", "64:ff9b:1::a00:5"][..],
        &["93.184.215.14", "2002:c0a8:0101::1"][..],
        &["93.184.215.14", "2001:0:4136:e378:8000:63bf:80ff:fffe"][..],
        &["93.184.215.14", "::ffff:203.0.113.9"][..],
    ] {
        let got = route(
            &name("home.attacker.example"),
            Names::Proxy,
            &proxy,
            answering("1.1.1.1"),
            through(answer),
        )
        .await;
        assert!(matches!(got, Err(ExitError::Refused(_))), "{answer:?}: {got:?}");
    }
}

#[tokio::test]
async fn names_resolved_on_the_host_are_checked_there() {
    let ours = host_on(lan());
    let to_loopback = route(
        &name("localtest.me"),
        Names::Host,
        &ours,
        answering("127.0.0.1"),
        never,
    )
    .await;
    assert!(matches!(to_loopback, Err(ExitError::Refused(_))));
    let to_lan = route(
        &name("nas.example"),
        Names::Host,
        &ours,
        answering("203.0.113.9"),
        never,
    )
    .await;
    assert!(matches!(to_lan, Err(ExitError::Refused(_))));
    let public = route(
        &name("example.com"),
        Names::Host,
        &ours,
        answering("1.1.1.1"),
        never,
    )
    .await
    .unwrap();
    assert_eq!(public.host, Host::Ip("1.1.1.1".parse().unwrap()));
}

#[tokio::test]
async fn an_address_on_the_hosts_network_is_refused_through_a_far_end_of_ours_only() {
    let t = Target {
        host: Host::Ip("203.0.113.9".parse().unwrap()),
        port: 80,
    };
    let ours = host_on(lan());
    assert!(
        route(&t, Names::Proxy, &ours, answering("0.0.0.0"), never)
            .await
            .is_err()
    );
    let elsewhere = Screen::elsewhere();
    assert!(
        route(&t, Names::Proxy, &elsewhere, answering("0.0.0.0"), never)
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn a_refused_literal_fails_before_any_lookup() {
    let t = Target {
        host: Host::Ip("127.0.0.1".parse().unwrap()),
        port: 9,
    };
    assert!(matches!(
        addresses(&t, &host_on(vec![])).await,
        Err(ExitError::Refused(_))
    ));
}
