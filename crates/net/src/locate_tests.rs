use std::net::{IpAddr, Ipv4Addr};
use std::sync::{Arc, Mutex};

use rustls::ServerConfig;
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio_rustls::TlsAcceptor;

use super::*;
use crate::exit::{Auth, Proxy};

const TRACE: &str = "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\n\r\n\
    fl=1\nh=cloudflare.com\nip=203.0.113.7\nts=1\nloc=NL\ntls=off\n";

/// A test authority and the page's certificate for `cloudflare.com` it signed.
const CA: &[u8] = include_bytes!("../testdata/echo-ca.pem");
const SERVER: &[u8] = include_bytes!("../testdata/echo-server.pem");

#[test]
fn the_answer_gives_the_address_and_the_country() {
    let found = answer(TRACE.as_bytes()).unwrap();
    assert_eq!(found.ip, IpAddr::from([203, 0, 113, 7]));
    assert_eq!(found.country.as_deref(), Some("NL"));
    let unknown = TRACE.replace("loc=NL", "loc=XX");
    assert_eq!(answer(unknown.as_bytes()).unwrap().country, None);
    let six = TRACE.replace("203.0.113.7", "2001:db8::7");
    assert!(answer(six.as_bytes()).unwrap().ip.is_ipv6());
}

#[test]
fn anything_but_a_page_with_an_address_is_nothing_and_says_what_it_was() {
    let moved = answer(b"HTTP/1.1 301 Moved\r\n\r\nip=1.2.3.4\n").unwrap_err();
    assert_eq!(moved.why, Why::EchoUnreadable);
    assert_eq!(moved.detail, "the page answered «HTTP/1.1 301 Moved»");
    let none = answer(b"HTTP/1.1 200 OK\r\n\r\nloc=NL\n").unwrap_err();
    assert_eq!(none.detail, "the page has no address");
    assert!(answer(b"HTTP/1.1 200 OK\r\n\r\nip=not-an-address\n").is_err());
    assert!(answer(b"ip=1.2.3.4\n").is_err());
}

#[test]
fn the_request_asks_the_page_of_its_host_and_nothing_else() {
    let r = String::from_utf8(request(&ECHO)).unwrap();
    assert_eq!(
        r,
        "GET /cdn-cgi/trace HTTP/1.1\r\nHost: cloudflare.com\r\nAccept: text/plain\r\nConnection: close\r\n\r\n"
    );
}

/// What a test proxy takes, as commercial ones differ.
#[derive(Clone, Copy, Default)]
struct Rules {
    /// Refuses a destination given as an address (not allowed by its rules).
    no_addresses: bool,
    /// Refuses port 80.
    no_port_80: bool,
    /// Refuses everything with this reply.
    refuse_all: Option<u8>,
    login: Option<(&'static str, &'static str)>,
}

/// A SOCKS5 proxy on loopback that plays both the proxy and, for what it lets
/// through, the page itself (`page`, behind the test certificate). Each request
/// lands in the list as "name host:port" or "ip host:port".
async fn socks(rules: Rules, page: &'static str) -> (u16, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&seen);
    tokio::spawn(async move {
        let (mut s, _) = listener.accept().await.unwrap();
        let n = usize::from(s.read_u16().await.unwrap() & 0xFF);
        let mut methods = vec![0u8; n];
        s.read_exact(&mut methods).await.unwrap();
        if let Some((user, password)) = rules.login {
            s.write_all(&[5, 2]).await.unwrap();
            let mut u = vec![0u8; usize::from(s.read_u16().await.unwrap() & 0xFF)];
            s.read_exact(&mut u).await.unwrap();
            let mut p = vec![0u8; usize::from(s.read_u8().await.unwrap())];
            s.read_exact(&mut p).await.unwrap();
            let ok = u == user.as_bytes() && p == password.as_bytes();
            s.write_all(&[1, u8::from(!ok)]).await.unwrap();
            if !ok {
                return;
            }
        } else {
            s.write_all(&[5, 0]).await.unwrap();
        }
        let mut head = [0u8; 4];
        s.read_exact(&mut head).await.unwrap();
        let host = if head[3] == 3 {
            let mut n = vec![0u8; usize::from(s.read_u8().await.unwrap())];
            s.read_exact(&mut n).await.unwrap();
            format!("name {}", String::from_utf8(n).unwrap())
        } else {
            format!("ip {}", Ipv4Addr::from(s.read_u32().await.unwrap()))
        };
        let port = s.read_u16().await.unwrap();
        log.lock().unwrap().push(format!("{host}:{port}"));
        let not_allowed = (rules.no_addresses && host.starts_with("ip")) || (rules.no_port_80 && port == 80);
        let reply = rules.refuse_all.unwrap_or(if not_allowed { 2 } else { 0 });
        s.write_all(&[5, reply, 0, 1, 0, 0, 0, 0, 0, 0]).await.unwrap();
        if reply == 0 {
            serve_page(s, page).await;
        }
    });
    (port, seen)
}

/// The page over TLS with the test certificate, as the service would.
async fn serve_page(s: impl AsyncRead + AsyncWrite + Unpin, page: &str) {
    let certs = CertificateDer::pem_slice_iter(SERVER)
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    let key = PrivateKeyDer::from_pem_slice(SERVER).unwrap();
    let config = ServerConfig::builder_with_provider(provider())
        .with_protocol_versions(&[&rustls::version::TLS13])
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(certs, key)
        .unwrap();
    let Ok(tls) = TlsAcceptor::from(Arc::new(config)).accept(s).await else {
        return;
    };
    let mut r = BufReader::new(tls);
    let mut line = String::new();
    while line != "\r\n" {
        line.clear();
        if r.read_line(&mut line).await.unwrap_or(0) == 0 {
            return;
        }
    }
    let mut tls = r.into_inner();
    tls.write_all(page.as_bytes()).await.unwrap();
    tls.shutdown().await.unwrap();
}

/// Trusts the test authority only.
fn test_roots() -> Arc<ClientConfig> {
    let mut roots = RootCertStore::empty();
    roots.add(CertificateDer::from_pem_slice(CA).unwrap()).unwrap();
    config(roots).unwrap()
}

fn socks_exit(port: u16, auth: Option<Auth>) -> Exit {
    Exit::Socks5(Proxy::new("127.0.0.1", port, auth).unwrap())
}

#[tokio::test]
async fn a_proxy_that_refuses_addresses_is_asked_by_name() {
    let rules = Rules {
        no_addresses: true,
        ..Rules::default()
    };
    let (port, seen) = socks(rules, TRACE).await;
    let found = ask(&socks_exit(port, None), &ECHO, test_roots()).await.unwrap();
    assert_eq!(found.country.as_deref(), Some("NL"));
    assert_eq!(*seen.lock().unwrap(), ["name cloudflare.com:443"]);
}

#[tokio::test]
async fn a_proxy_that_refuses_port_80_is_asked_on_443() {
    let rules = Rules {
        no_port_80: true,
        ..Rules::default()
    };
    let (port, _) = socks(rules, TRACE).await;
    let found = ask(&socks_exit(port, None), &ECHO, test_roots()).await.unwrap();
    assert_eq!(found.ip, IpAddr::from([203, 0, 113, 7]));
}

#[tokio::test]
async fn a_proxy_with_a_login_is_asked_with_it() {
    let rules = Rules {
        login: Some(("alice", "s3cret")),
        no_addresses: true,
        no_port_80: true,
        ..Rules::default()
    };
    let (port, _) = socks(rules, TRACE).await;
    let auth = Auth {
        user: "alice".into(),
        password: "s3cret".into(),
    };
    let found = ask(&socks_exit(port, Some(auth)), &ECHO, test_roots()).await;
    assert_eq!(found.unwrap().country.as_deref(), Some("NL"));
}

#[tokio::test]
async fn a_refusal_carries_the_proxys_own_answer_without_secrets() {
    let rules = Rules {
        refuse_all: Some(2),
        login: Some(("alice", "s3cret")),
        ..Rules::default()
    };
    let (port, _) = socks(rules, TRACE).await;
    let auth = Auth {
        user: "alice".into(),
        password: "s3cret".into(),
    };
    let missed = ask(&socks_exit(port, Some(auth)), &ECHO, test_roots())
        .await
        .unwrap_err();
    assert_eq!(missed.why, Why::ProxyFailed);
    assert_eq!(
        missed.detail,
        format!(
            "socks5 127.0.0.1:{port} to cloudflare.com:443: \
             proxy: the proxy answered 2 (not allowed by its rules)"
        )
    );
    assert!(!missed.detail.contains("s3cret"));
}

#[tokio::test]
async fn a_page_behind_a_certificate_nobody_trusts_is_not_believed() {
    let (port, _) = socks(Rules::default(), TRACE).await;
    let nobody = config(RootCertStore::empty()).unwrap();
    let missed = ask(&socks_exit(port, None), &ECHO, nobody).await.unwrap_err();
    assert_eq!(missed.why, Why::EchoUntrusted);
    assert!(
        missed
            .detail
            .starts_with("TLS with cloudflare.com:443 through socks5"),
        "{}",
        missed.detail
    );
}

#[tokio::test]
async fn a_page_without_an_address_says_so() {
    let (port, _) = socks(Rules::default(), "HTTP/1.1 200 OK\r\n\r\nnothing\n").await;
    let missed = ask(&socks_exit(port, None), &ECHO, test_roots())
        .await
        .unwrap_err();
    assert_eq!(missed.why, Why::EchoUnreadable);
}

/// An HTTP proxy on loopback that opens any tunnel and serves the page itself.
#[tokio::test]
async fn an_http_proxy_is_asked_for_a_tunnel_by_name() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let asked = tokio::spawn(async move {
        let (s, _): (TcpStream, _) = listener.accept().await.unwrap();
        let mut r = BufReader::new(s);
        let mut first = String::new();
        r.read_line(&mut first).await.unwrap();
        let mut line = String::new();
        while line != "\r\n" {
            line.clear();
            r.read_line(&mut line).await.unwrap();
        }
        let mut s = r.into_inner();
        s.write_all(b"HTTP/1.1 200 Connection established\r\n\r\n")
            .await
            .unwrap();
        serve_page(s, TRACE).await;
        first
    });
    let exit = Exit::Http(Proxy::new("127.0.0.1", port, None).unwrap());
    let found = ask(&exit, &ECHO, test_roots()).await.unwrap();
    assert_eq!(found.country.as_deref(), Some("NL"));
    assert_eq!(asked.await.unwrap(), "CONNECT cloudflare.com:443 HTTP/1.1\r\n");
    assert_eq!(through(&Exit::None, &ECHO).await, Err(Why::NoExit.into()));
}
