//! ADR 0035 at the exits, the far ends' kinds: a proxy client on this computer
//! keeps names only when every answer (IPv6 too) checks out, the SSH far ends get
//! addresses, and an exit proxy behind an entry hop is judged by its own address.

use std::net::{Ipv4Addr, Ipv6Addr};

use super::far_tests::{Answer, name, refused, tcp_proxy, unix_proxy};
use super::*;
use crate::guard::Guard;
use crate::policy::Refusal;

#[tokio::test]
async fn a_proxy_on_this_computer_never_gets_a_name_whose_ipv6_answer_points_home() {
    let public = Ipv4Addr::new(93, 184, 215, 14);
    for v6 in [
        Ipv6Addr::LOCALHOST,
        "::ffff:127.0.0.1".parse().unwrap(),
        "fd00:ec2::254".parse().unwrap(),
    ] {
        let (port, seen, guard) = tcp_proxy(Answer(public, Some(v6))).await;
        let exit = Exit::Socks5(Proxy::new("127.0.0.1", port, None).unwrap());
        let got = exit
            .connect_guarded(
                &EntryRuntime::Direct,
                &guard,
                &name("home.attacker.example", 6379),
            )
            .await;
        assert!(refused(&got).is_some(), "{v6}: {got:?}");
        assert!(
            seen.lock().unwrap().iter().all(|s| !s.starts_with("name ")),
            "{v6}: {seen:?}"
        );
    }
}

#[tokio::test]
async fn the_ssh_far_ends_get_the_checked_address_never_the_name() {
    let dir = tempfile::tempdir().unwrap();
    let public = Ipv4Addr::new(93, 184, 215, 14);
    let exit_dir = dir.path().join("exit");
    std::fs::create_dir(&exit_dir).unwrap();
    let (path, seen, guard) = unix_proxy(public, &exit_dir);
    Exit::Ssh(SshSocks::new(path, Names::Proxy))
        .connect_guarded(&EntryRuntime::Direct, &guard, &name("example.com", 443))
        .await
        .unwrap();
    assert_eq!(
        *seen.lock().unwrap(),
        ["v4 203.0.113.53:443", "v4 93.184.215.14:443"]
    );
    let (path, seen, guard) = unix_proxy(public, dir.path());
    Exit::System
        .connect_guarded(
            &EntryRuntime::UnixSocks5(path, Vec::new()),
            &guard,
            &name("example.com", 443),
        )
        .await
        .unwrap();
    assert_eq!(
        *seen.lock().unwrap(),
        ["v4 203.0.113.53:443", "v4 93.184.215.14:443"]
    );
}

#[tokio::test]
async fn a_public_exit_proxy_behind_a_local_entry_is_elsewhere() {
    let (port, seen, guard) = tcp_proxy(Ipv4Addr::LOCALHOST).await;
    let entry = EntryRuntime::new(&crate::Entry::socks5(
        Proxy::new("127.0.0.1", port, None).unwrap(),
    ));
    let exit = Exit::Socks5(Proxy::new("198.51.100.7", 1080, None).unwrap());
    exit.connect_guarded(&entry, &guard, &name("example.com", 443))
        .await
        .unwrap();
    // No lookup through anyone: the exit proxy resolves on its own network.
    assert_eq!(
        *seen.lock().unwrap(),
        ["v4 198.51.100.7:1080", "name example.com:443"]
    );
}

#[tokio::test]
async fn an_ssh_entry_servers_own_address_is_refused_from_the_start() {
    let dir = tempfile::tempdir().unwrap();
    let (path, seen, _) = unix_proxy(Ipv4Addr::LOCALHOST, dir.path());
    let server: std::net::IpAddr = "198.51.100.41".parse().unwrap();
    let entry = crate::Entry::UnixSocks5 {
        socket: path,
        server: vec![server],
    };
    let guard = Guard::for_machine(&Exit::System, &entry, true);
    guard.observe("203.0.113.200".parse().unwrap());
    let own = Target {
        host: Host::Ip(Ipv4Addr::new(198, 51, 100, 41)),
        port: 22,
    };
    let got = Exit::System
        .connect_guarded(&EntryRuntime::new(&entry), &guard, &own)
        .await;
    assert_eq!(refused(&got), Some(Refusal::HostNetwork));
    assert!(seen.lock().unwrap().is_empty());
}

#[tokio::test]
async fn an_exit_proxy_named_after_the_ssh_entrys_own_server_is_ours() {
    let dir = tempfile::tempdir().unwrap();
    let server: std::net::IpAddr = "198.51.100.40".parse().unwrap();
    // The entry's resolver says `vps.test` is the entry server itself.
    let (path, seen, guard) = unix_proxy(Ipv4Addr::new(198, 51, 100, 40), dir.path());
    let entry = EntryRuntime::UnixSocks5(path, vec![server]);
    let exit = Exit::Socks5(Proxy::new("vps.test", 1080, None).unwrap());
    exit.connect_guarded(&entry, &guard, &name("example.com", 443))
        .await
        .unwrap();
    let seen = seen.lock().unwrap();
    assert!(seen.iter().all(|s| s != "name example.com:443"), "{seen:?}");
    assert_eq!(seen.last().unwrap(), "v4 198.51.100.40:443", "{seen:?}");
}

#[tokio::test]
async fn an_exit_proxy_named_into_a_private_network_behind_an_entry_is_ours() {
    let dir = tempfile::tempdir().unwrap();
    let (path, seen, guard) = unix_proxy(Ipv4Addr::new(192, 168, 1, 10), dir.path());
    let entry = EntryRuntime::UnixSocks5(path, Vec::new());
    let exit = Exit::Socks5(Proxy::new("nas.test", 1080, None).unwrap());
    let got = exit
        .connect_guarded(&entry, &guard, &name("10.0.0.5.nip.io", 80))
        .await;
    assert_eq!(refused(&got), Some(Refusal::PrivateNetwork));
    assert!(
        seen.lock()
            .unwrap()
            .iter()
            .all(|s| !s.starts_with("name 10.0.0.5"))
    );
}
