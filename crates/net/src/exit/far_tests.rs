//! ADR 0035 end to end at the exits: a far end of ours (a proxy on this computer,
//! the SSH tunnel, the system network) never gets a guest's name unchecked, and
//! only a proxy client on this computer gets the name at all.

use std::net::{Ipv4Addr, Ipv6Addr};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use rustls::RootCertStore;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio_rustls::TlsAcceptor;

use super::lookup::Resolvers;
use super::*;
use crate::guard::Guard;
use crate::intercept::{Authority, Leaves};
use crate::policy::Refusal;

/// The resolver the tests' far end answers for, and its name.
const RESOLVER: Ipv4Addr = Ipv4Addr::new(203, 0, 113, 53);
const RESOLVER_NAME: &str = "dns.test";

pub(super) type Seen = Arc<Mutex<Vec<String>>>;

/// A TLS server for `RESOLVER_NAME` and a client config that trusts it.
pub(super) fn tls() -> (Arc<rustls::ServerConfig>, Arc<rustls::ClientConfig>) {
    let auth = Arc::new(Authority::new(&[RESOLVER_NAME.to_owned()], SystemTime::now()).unwrap());
    let mut roots = RootCertStore::empty();
    roots.add(auth.certificate()).unwrap();
    let server = rustls::ServerConfig::builder_with_provider(crate::locate::provider())
        .with_protocol_versions(&[&rustls::version::TLS13])
        .unwrap()
        .with_no_client_auth()
        .with_cert_resolver(Arc::new(Leaves(auth)));
    (Arc::new(server), crate::locate::config(roots).unwrap())
}

/// What the tests' resolver answers for every name: one IPv4 address, and an IPv6
/// one when given.
#[derive(Debug, Clone, Copy)]
pub(super) struct Answer(pub(super) Ipv4Addr, pub(super) Option<Ipv6Addr>);

impl From<Ipv4Addr> for Answer {
    fn from(ip: Ipv4Addr) -> Self {
        Self(ip, None)
    }
}

/// A DNS answer to `query` (`A` or `AAAA`) from `ip`.
pub(super) fn dns_answer(query: &[u8], ip: Answer) -> Vec<u8> {
    let mut r = query.to_vec();
    r[2] |= 0x80;
    r[3] = 0x80;
    let aaaa = query[query.len() - 3] == 28;
    let data = match (aaaa, ip.1) {
        (false, _) => ip.0.octets().to_vec(),
        (true, Some(v6)) => v6.octets().to_vec(),
        (true, None) => return r,
    };
    r[6..8].copy_from_slice(&1_u16.to_be_bytes());
    let kind = if aaaa { 28 } else { 1 };
    r.extend_from_slice(&[
        0xC0,
        0x0C,
        0,
        kind,
        0,
        1,
        0,
        0,
        0,
        60,
        0,
        u8::try_from(data.len()).unwrap(),
    ]);
    r.extend_from_slice(&data);
    r
}

/// Answers one `DoH` request on `s` with `ip`.
pub(super) async fn doh<S: AsyncRead + AsyncWrite + Unpin>(
    s: S,
    server: Arc<rustls::ServerConfig>,
    ip: Answer,
) {
    let mut s = TlsAcceptor::from(server).accept(s).await.unwrap();
    let mut req = Vec::new();
    while !req.ends_with(b"\r\n\r\n") {
        req.push(s.read_u8().await.unwrap());
    }
    let text = String::from_utf8(req).unwrap();
    let encoded = text.split("dns=").nth(1).unwrap().split(' ').next().unwrap();
    let body = dns_answer(&URL_SAFE_NO_PAD.decode(encoded).unwrap(), ip);
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/dns-message\r\nContent-Length: {}\r\n\r\n",
        body.len()
    );
    s.write_all(head.as_bytes()).await.unwrap();
    s.write_all(&body).await.unwrap();
    s.flush().await.unwrap();
}

/// A SOCKS5 server: records each request as `v4 <ip>:<port>` or `name <name>:<port>`,
/// answers `DoH` for `RESOLVER` with `ip`, and takes every other request, after
/// which it serves SOCKS5 again on the same stream (an entry hop and the exit
/// proxy behind it in one).
pub(super) async fn socks<S: AsyncRead + AsyncWrite + Unpin>(
    mut s: S,
    server: Arc<rustls::ServerConfig>,
    ip: Answer,
    seen: Seen,
) {
    loop {
        let mut hello = [0_u8; 3];
        if s.read_exact(&mut hello).await.is_err() {
            return;
        }
        s.write_all(&[5, 0]).await.unwrap();
        let mut head = [0_u8; 4];
        s.read_exact(&mut head).await.unwrap();
        let (asked, to) = if head[3] == 1 {
            let mut a = [0_u8; 4];
            s.read_exact(&mut a).await.unwrap();
            (format!("v4 {}", Ipv4Addr::from(a)), Some(Ipv4Addr::from(a)))
        } else {
            let mut name = vec![0_u8; usize::from(s.read_u8().await.unwrap())];
            s.read_exact(&mut name).await.unwrap();
            (format!("name {}", String::from_utf8(name).unwrap()), None)
        };
        let port = s.read_u16().await.unwrap();
        seen.lock().unwrap().push(format!("{asked}:{port}"));
        s.write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0]).await.unwrap();
        if to == Some(RESOLVER) {
            return doh(s, server, ip).await;
        }
    }
}

/// A SOCKS5 proxy on this computer whose resolver answers `ip` for every name.
pub(super) async fn tcp_proxy(ip: impl Into<Answer>) -> (u16, Seen, Guard) {
    let ip = ip.into();
    let (server, client) = tls();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let seen = Seen::default();
    let kept = Arc::clone(&seen);
    tokio::spawn(async move {
        while let Ok((s, _)) = listener.accept().await {
            tokio::spawn(socks(s, Arc::clone(&server), ip, Arc::clone(&kept)));
        }
    });
    let guard = Guard::guest_with(Resolvers::new(vec![(RESOLVER, RESOLVER_NAME.to_owned())], client));
    (port, seen, guard)
}

/// The same behind a Unix socket, as `ssh -D <socket>` serves it.
pub(super) fn unix_proxy(ip: Ipv4Addr, dir: &std::path::Path) -> (std::path::PathBuf, Seen, Guard) {
    let ip = Answer::from(ip);
    let (server, client) = tls();
    let path = dir.join("socks");
    let listener = tokio::net::UnixListener::bind(&path).unwrap();
    let seen = Seen::default();
    let kept = Arc::clone(&seen);
    tokio::spawn(async move {
        while let Ok((s, _)) = listener.accept().await {
            tokio::spawn(socks(s, Arc::clone(&server), ip, Arc::clone(&kept)));
        }
    });
    let guard = Guard::guest_with(Resolvers::new(vec![(RESOLVER, RESOLVER_NAME.to_owned())], client));
    (path, seen, guard)
}

pub(super) fn name(n: &str, port: u16) -> Target {
    Target {
        host: Host::Name(n.into()),
        port,
    }
}

/// The policy refusal `got` is, if it is one.
pub(super) fn refused(got: &Result<Upstream, ExitError>) -> Option<Refusal> {
    match got {
        Err(ExitError::Refused(Why::Policy(why))) => Some(*why),
        _ => None,
    }
}

#[tokio::test]
async fn a_guest_name_that_points_home_never_reaches_a_proxy_on_this_computer() {
    let (port, seen, guard) = tcp_proxy(Ipv4Addr::LOCALHOST).await;
    let exit = Exit::Socks5(Proxy::new("127.0.0.1", port, None).unwrap());
    let got = exit
        .connect_guarded(&EntryRuntime::Direct, &guard, &name("127.0.0.1.nip.io", 6379))
        .await;
    assert_eq!(refused(&got), Some(Refusal::Loopback));
    // The proxy was asked for the resolver only (A and AAAA), never for the name.
    assert_eq!(
        *seen.lock().unwrap(),
        ["v4 203.0.113.53:443", "v4 203.0.113.53:443"]
    );
}

#[tokio::test]
async fn a_proxy_on_this_computer_gets_a_guest_name_only_once_its_answers_checked_out() {
    let (port, seen, guard) = tcp_proxy(Ipv4Addr::new(93, 184, 215, 14)).await;
    let exit = Exit::Socks5(Proxy::new("127.0.0.1", port, None).unwrap());
    for _ in 0..2 {
        exit.connect_guarded(&EntryRuntime::Direct, &guard, &name("example.com", 443))
            .await
            .unwrap();
    }
    // One lookup (A and AAAA), then the name both times (a proxy client's domain
    // rules apply).
    assert_eq!(
        *seen.lock().unwrap(),
        [
            "v4 203.0.113.53:443",
            "v4 203.0.113.53:443",
            "name example.com:443",
            "name example.com:443"
        ]
    );
    // The app's own destinations (address lookups) go as names.
    exit.connect_via(&EntryRuntime::Direct, &name("example.org", 443))
        .await
        .unwrap();
    assert_eq!(seen.lock().unwrap().last().unwrap(), "name example.org:443");
}

#[tokio::test]
async fn a_remote_proxy_gets_guest_names_as_they_are() {
    let (port, seen, guard) = tcp_proxy(Ipv4Addr::LOCALHOST).await;
    let exit = Exit::Socks5(Proxy::new("127.0.0.1", port, None).unwrap().elsewhere());
    exit.connect_guarded(&EntryRuntime::Direct, &guard, &name("example.com", 443))
        .await
        .unwrap();
    assert_eq!(*seen.lock().unwrap(), ["name example.com:443"]);
}

#[tokio::test]
async fn the_ssh_exit_never_hands_its_server_a_name_that_points_into_it() {
    let dir = tempfile::tempdir().unwrap();
    for (answer, why) in [
        (Ipv4Addr::LOCALHOST, Refusal::Loopback),
        (Ipv4Addr::new(10, 0, 0, 5), Refusal::PrivateNetwork),
        (Ipv4Addr::new(169, 254, 169, 254), Refusal::LinkLocal),
    ] {
        let sub = dir.path().join(answer.to_string());
        std::fs::create_dir(&sub).unwrap();
        let (path, seen, guard) = unix_proxy(answer, &sub);
        let exit = Exit::Ssh(SshSocks::new(path, Names::Proxy));
        let got = exit
            .connect_guarded(&EntryRuntime::Direct, &guard, &name("db.example", 5432))
            .await;
        assert_eq!(refused(&got), Some(why), "{answer}");
        assert_eq!(*seen.lock().unwrap(), ["v4 203.0.113.53:443"]);
    }
}

#[tokio::test]
async fn the_system_network_behind_an_ssh_entry_looks_guest_names_up_through_it() {
    let dir = tempfile::tempdir().unwrap();
    let (path, seen, guard) = unix_proxy(Ipv4Addr::new(192, 168, 1, 1), dir.path());
    let entry = EntryRuntime::UnixSocks5(path, Vec::new());
    let got = Exit::System
        .connect_guarded(&entry, &guard, &name("router.example", 80))
        .await;
    assert_eq!(refused(&got), Some(Refusal::PrivateNetwork));
    assert_eq!(*seen.lock().unwrap(), ["v4 203.0.113.53:443"]);
}

#[tokio::test]
async fn an_exit_proxy_behind_an_ssh_entry_never_gets_a_name_that_points_home() {
    let dir = tempfile::tempdir().unwrap();
    let (path, seen, guard) = unix_proxy(Ipv4Addr::LOCALHOST, dir.path());
    let entry = EntryRuntime::UnixSocks5(path, Vec::new());
    let exit = Exit::Socks5(Proxy::new("127.0.0.1", 1080, None).unwrap());
    let got = exit
        .connect_guarded(&entry, &guard, &name("127.0.0.1.nip.io", 8080))
        .await;
    assert_eq!(refused(&got), Some(Refusal::Loopback));
    // The entry reached the exit proxy, which was asked for the resolver only.
    assert_eq!(
        *seen.lock().unwrap(),
        ["v4 127.0.0.1:1080", "v4 203.0.113.53:443"]
    );
}

#[tokio::test]
async fn the_ssh_servers_own_address_is_refused_before_any_lookup() {
    let dir = tempfile::tempdir().unwrap();
    let (path, seen, _) = unix_proxy(Ipv4Addr::LOCALHOST, dir.path());
    let server: std::net::IpAddr = "198.51.100.40".parse().unwrap();
    let exit = Exit::Ssh(SshSocks::new(path, Names::Proxy).server_at(vec![server]));
    let guard = Guard::for_machine(&exit, &crate::Entry::Direct, true);
    guard.observe("203.0.113.200".parse().unwrap());
    let own = Target {
        host: Host::Ip(Ipv4Addr::new(198, 51, 100, 40)),
        port: 6379,
    };
    let got = exit.connect_guarded(&EntryRuntime::Direct, &guard, &own).await;
    assert_eq!(refused(&got), Some(Refusal::HostNetwork));
    assert!(seen.lock().unwrap().is_empty());
}

#[tokio::test(start_paused = true)]
async fn the_system_network_waits_for_its_own_address_before_anything_goes_out() {
    let guard = Guard::for_machine(&Exit::System, &crate::Entry::Direct, true);
    let somewhere = Target {
        host: Host::Ip(Ipv4Addr::new(93, 184, 215, 14)),
        port: 80,
    };
    let got = Exit::System
        .connect_guarded(&EntryRuntime::Direct, &guard, &somewhere)
        .await;
    assert!(
        matches!(got, Err(ExitError::Refused(Why::ExitAddressPending))),
        "{got:?}"
    );
}

#[tokio::test]
async fn the_networks_own_public_address_is_refused_once_seen() {
    let guard = Guard::guest(true);
    guard.observe("198.51.100.23".parse().unwrap());
    let router = Target {
        host: Host::Ip(Ipv4Addr::new(198, 51, 100, 23)),
        port: 80,
    };
    let got = Exit::System
        .connect_guarded(&EntryRuntime::Direct, &guard, &router)
        .await;
    assert_eq!(refused(&got), Some(Refusal::HostNetwork));
}
