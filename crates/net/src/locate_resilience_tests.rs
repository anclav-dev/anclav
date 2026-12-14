//! Resilience unit tests for HTTP 429/5xx fallback and bounded retry in
//! `crate::locate`, ensuring single-provider rate limits never poison consensus.

use std::collections::{HashMap, VecDeque};
use std::net::IpAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use rustls::ServerConfig;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;

use super::*;
use crate::exit::Proxy;
use crate::intercept::Authority;

fn mock_tls(hosts: &[&str]) -> (Arc<ClientConfig>, Arc<ServerConfig>) {
    let names: Vec<String> = hosts.iter().map(|s| (*s).to_owned()).collect();
    let auth = Arc::new(Authority::new(&names, SystemTime::now()).unwrap());
    let mut roots = RootCertStore::empty();
    roots.add(auth.certificate()).unwrap();
    let client = config(roots).unwrap();
    let server = ServerConfig::builder_with_provider(provider())
        .with_protocol_versions(&[&rustls::version::TLS13])
        .unwrap()
        .with_no_client_auth()
        .with_cert_resolver(Arc::new(crate::intercept::Leaves(auth)));
    (client, Arc::new(server))
}

async fn serve_http(s: impl AsyncRead + AsyncWrite + Unpin, server: Arc<ServerConfig>, body: &str) {
    let Ok(tls) = TlsAcceptor::from(server).accept(s).await else {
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
    let _ = tls.write_all(body.as_bytes()).await;
    let _ = tls.shutdown().await;
}

/// Mock SOCKS5 exit where each host pops sequential HTTP responses from a queue.
async fn scripted_socks(
    script: HashMap<&'static str, VecDeque<String>>,
    server: Arc<ServerConfig>,
) -> (u16, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let script = Arc::new(Mutex::new(script));
    let log = Arc::clone(&seen);
    tokio::spawn(async move {
        while let Ok((mut s, _)) = listener.accept().await {
            let script = Arc::clone(&script);
            let server = Arc::clone(&server);
            let log = Arc::clone(&log);
            tokio::spawn(async move {
                let Ok(header) = s.read_u16().await else { return };
                let mut methods = vec![0u8; usize::from(header & 0xFF)];
                if s.read_exact(&mut methods).await.is_err() || s.write_all(&[5, 0]).await.is_err() {
                    return;
                }
                let mut head = [0u8; 4];
                if s.read_exact(&mut head).await.is_err() || head[3] != 3 {
                    return;
                }
                let Ok(len) = s.read_u8().await else { return };
                let mut host_bytes = vec![0u8; usize::from(len)];
                if s.read_exact(&mut host_bytes).await.is_err() || s.read_u16().await.is_err() {
                    return;
                }
                let host = String::from_utf8_lossy(&host_bytes).into_owned();
                log.lock().unwrap().push(host.clone());
                let page = {
                    let mut map = script.lock().unwrap();
                    map.get_mut(host.as_str()).and_then(VecDeque::pop_front)
                };
                if let Some(page) = page {
                    if s.write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0]).await.is_ok() {
                        serve_http(s, server, &page).await;
                    }
                } else {
                    let _ = s.write_all(&[5, 4, 0, 1, 0, 0, 0, 0, 0, 0]).await;
                }
            });
        }
    });
    (port, seen)
}

#[test]
fn not_found_transient_classification_separates_429_5xx_from_hard_errors() {
    let r429 = answer_for(b"HTTP/1.1 429 Too Many Requests\r\n\r\n{}", EchoFormat::Json).unwrap_err();
    assert!(r429.is_transient_http());
    assert!(r429.is_transient());

    let r503 = answer_for(b"HTTP/1.1 503 Service Unavailable\r\n\r\n", EchoFormat::Trace).unwrap_err();
    assert!(r503.is_transient_http());
    assert!(r503.is_transient());

    let r403 = answer_for(b"HTTP/1.1 403 Forbidden\r\n\r\n", EchoFormat::Json).unwrap_err();
    assert!(!r403.is_transient_http());
    assert!(!r403.is_transient());

    assert!(NotFound::from(Why::TimedOut).is_transient());
    assert!(!NotFound::from(Why::EchoUntrusted).is_transient());
    assert!(!NotFound::from(Why::ProxyFailed).is_transient());
    assert!(!NotFound::from(Why::EntryUnreachable).is_transient());
}

#[tokio::test]
async fn single_provider_429_falls_back_to_third_provider_with_cross_check() {
    let (client, server) = mock_tls(&["cloudflare.com", "api.country.is", "ipinfo.io"]);
    let script = HashMap::from([
        (
            "cloudflare.com",
            VecDeque::from(["HTTP/1.0 200 OK\r\n\r\nip=203.0.113.7\nloc=NL\n".into()]),
        ),
        (
            "api.country.is",
            VecDeque::from(["HTTP/1.1 429 Too Many Requests\r\n\r\n{}".into()]),
        ),
        (
            "ipinfo.io",
            VecDeque::from(["HTTP/1.0 200 OK\r\n\r\n{\"ip\":\"203.0.113.7\",\"country\":\"NL\"}".into()]),
        ),
    ]);
    let (port, seen) = scripted_socks(script, server).await;
    let exit = Exit::Socks5(Proxy::new("127.0.0.1", port, None).unwrap());
    let verified = verify_via(
        &exit,
        &EntryRuntime::Direct,
        PROVIDERS,
        client,
        Duration::from_secs(5),
    )
    .await
    .unwrap();
    assert!(verified.cross_checked);
    assert_eq!(verified.observations.len(), 2);
    assert_eq!(verified.located.ip, IpAddr::from([203, 0, 113, 7]));
    assert_eq!(verified.located.country.as_deref(), Some("NL"));
    assert_eq!(seen.lock().unwrap().len(), 3);
}

#[tokio::test]
async fn transient_429_and_503_recover_via_bounded_retry_with_backoff() {
    let (client, server) = mock_tls(&["cloudflare.com", "api.country.is", "ipinfo.io"]);
    let script = HashMap::from([
        (
            "ipinfo.io",
            VecDeque::from([
                "HTTP/1.1 429 Too Many Requests\r\n\r\n{}".into(),
                "HTTP/1.0 200 OK\r\n\r\n{\"ip\":\"198.51.100.11\",\"country\":\"SG\"}".into(),
            ]),
        ),
        (
            "api.country.is",
            VecDeque::from([
                "HTTP/1.1 503 Service Unavailable\r\n\r\n".into(),
                "HTTP/1.0 200 OK\r\n\r\n{\"ip\":\"198.51.100.11\",\"country\":\"SG\"}".into(),
            ]),
        ),
        (
            "cloudflare.com",
            VecDeque::from(["HTTP/1.1 429 Too Many Requests\r\n\r\n".into()]),
        ),
    ]);
    let (port, _) = scripted_socks(script, server).await;
    let exit = Exit::Socks5(Proxy::new("127.0.0.1", port, None).unwrap());
    let verified = verify_via(
        &exit,
        &EntryRuntime::Direct,
        PROVIDERS,
        client,
        Duration::from_secs(5),
    )
    .await
    .unwrap();
    assert!(verified.cross_checked);
    assert_eq!(verified.observations.len(), 2);
    assert_eq!(verified.located.ip, IpAddr::from([198, 51, 100, 11]));
    assert_eq!(verified.located.country.as_deref(), Some("SG"));
}

#[tokio::test]
async fn missing_country_observations_still_trigger_transient_retry() {
    let (client, server) = mock_tls(&["cloudflare.com", "api.country.is", "ipinfo.io"]);
    let script = HashMap::from([
        (
            "cloudflare.com",
            VecDeque::from(["HTTP/1.0 200 OK\r\n\r\nip=203.0.113.7\nloc=XX\n".into()]),
        ),
        (
            "api.country.is",
            VecDeque::from([
                "HTTP/1.1 429 Too Many Requests\r\n\r\n{}".into(),
                "HTTP/1.0 200 OK\r\n\r\n{\"ip\":\"203.0.113.7\",\"country\":\"DE\"}".into(),
            ]),
        ),
        (
            "ipinfo.io",
            VecDeque::from(["HTTP/1.0 200 OK\r\n\r\n{\"ip\":\"203.0.113.7\"}".into()]),
        ),
    ]);
    let (port, seen) = scripted_socks(script, server).await;
    let exit = Exit::Socks5(Proxy::new("127.0.0.1", port, None).unwrap());
    let verified = verify_via(
        &exit,
        &EntryRuntime::Direct,
        PROVIDERS,
        client,
        Duration::from_secs(5),
    )
    .await
    .unwrap();
    assert!(verified.cross_checked);
    assert_eq!(verified.located.ip, IpAddr::from([203, 0, 113, 7]));
    assert_eq!(verified.located.country.as_deref(), Some("DE"));
    assert_eq!(
        seen.lock().unwrap().len(),
        4,
        "missing country must trigger retry of the 429 provider"
    );
}

#[tokio::test]
async fn tls_eof_without_close_notify_parses_received_answer_and_rejects_empty() {
    let (client, server) = mock_tls(&["cloudflare.com"]);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let bodies = Arc::new(Mutex::new(VecDeque::from([
        "HTTP/1.0 200 OK\r\n\r\nip=203.0.113.9\nloc=NL\n".to_owned(),
        String::new(),
    ])));
    let bodies_srv = Arc::clone(&bodies);
    tokio::spawn(async move {
        while let Ok((mut s, _)) = listener.accept().await {
            let server = Arc::clone(&server);
            let bodies = Arc::clone(&bodies_srv);
            tokio::spawn(async move {
                let Ok(header) = s.read_u16().await else { return };
                let mut methods = vec![0u8; usize::from(header & 0xFF)];
                if s.read_exact(&mut methods).await.is_err() || s.write_all(&[5, 0]).await.is_err() {
                    return;
                }
                let mut head = [0u8; 4];
                if s.read_exact(&mut head).await.is_err() || head[3] != 3 {
                    return;
                }
                let Ok(len) = s.read_u8().await else { return };
                let mut host = vec![0u8; usize::from(len)];
                if s.read_exact(&mut host).await.is_err() || s.read_u16().await.is_err() {
                    return;
                }
                if s.write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0]).await.is_err() {
                    return;
                }
                let Ok(tls) = TlsAcceptor::from(server).accept(s).await else {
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
                let body = bodies.lock().unwrap().pop_front().unwrap_or_default();
                if !body.is_empty() {
                    let _ = tls.write_all(body.as_bytes()).await;
                    let _ = tls.flush().await;
                }
                // Drop `tls` intentionally without calling `shutdown()`, omitting TLS `close_notify`.
            });
        }
    });

    let exit = Exit::Socks5(Proxy::new("127.0.0.1", port, None).unwrap());
    let ok = ask_via_timeout(
        &exit,
        &EntryRuntime::Direct,
        &ECHO,
        Arc::clone(&client),
        Duration::from_secs(5),
    )
    .await
    .unwrap();
    assert_eq!(ok.ip, IpAddr::from([203, 0, 113, 9]));
    assert_eq!(ok.country.as_deref(), Some("NL"));

    let err = ask_via_timeout(
        &exit,
        &EntryRuntime::Direct,
        &ECHO,
        client,
        Duration::from_secs(5),
    )
    .await
    .unwrap_err();
    assert_eq!(err.why, Why::Unreachable);
}
