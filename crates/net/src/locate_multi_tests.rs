//! Multi-provider exit verification & fallback unit tests using local mock
//! SOCKS5 + TLS servers (no live internet required).

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use rustls::ServerConfig;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio::sync::Barrier;
use tokio_rustls::TlsAcceptor;

use super::*;
use crate::entry::Entry;
use crate::exit::Proxy;
use crate::intercept::Authority;

/// Safety bound on barrier rendezvous so a sequential regression fails fast instead of hanging.
const BARRIER_TIMEOUT: Duration = Duration::from_secs(5);

enum Reply {
    /// SOCKS5 refusal reply code (e.g. 2 = not allowed by rules).
    SocksRefuse(u8),
    /// Serve this HTTP response over TLS with the mock CA's leaf cert.
    Http(String),
    /// Rendezvous at `barrier` before serving the HTTP response over TLS (proves concurrency).
    BarrierHttp(Arc<Barrier>, String),
}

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

/// Mock SOCKS5 exit proxy that routes by destination hostname and records every
/// host asked through it.
async fn mock_socks(
    routes: HashMap<&'static str, Reply>,
    server: Arc<ServerConfig>,
) -> (u16, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let routes = Arc::new(routes);
    let log = Arc::clone(&seen);
    tokio::spawn(async move {
        while let Ok((mut s, _)) = listener.accept().await {
            let routes = Arc::clone(&routes);
            let server = Arc::clone(&server);
            let log = Arc::clone(&log);
            tokio::spawn(async move {
                let Ok(header) = s.read_u16().await else { return };
                let mut methods = vec![0u8; usize::from(header & 0xFF)];
                if s.read_exact(&mut methods).await.is_err() {
                    return;
                }
                if s.write_all(&[5, 0]).await.is_err() {
                    return;
                }
                let mut head = [0u8; 4];
                if s.read_exact(&mut head).await.is_err() || head[3] != 3 {
                    return;
                }
                let Ok(len) = s.read_u8().await else { return };
                let mut host_bytes = vec![0u8; usize::from(len)];
                if s.read_exact(&mut host_bytes).await.is_err() {
                    return;
                }
                let Ok(_port) = s.read_u16().await else { return };
                let host = String::from_utf8_lossy(&host_bytes).into_owned();
                log.lock().unwrap().push(host.clone());
                match routes.get(host.as_str()) {
                    Some(Reply::SocksRefuse(code)) => {
                        let _ = s.write_all(&[5, *code, 0, 1, 0, 0, 0, 0, 0, 0]).await;
                    }
                    Some(Reply::Http(page)) => {
                        if s.write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0]).await.is_ok() {
                            serve_http(s, server, page).await;
                        }
                    }
                    Some(Reply::BarrierHttp(barrier, page)) => {
                        if tokio::time::timeout(BARRIER_TIMEOUT, barrier.wait())
                            .await
                            .is_err()
                        {
                            return;
                        }
                        if s.write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0]).await.is_ok() {
                            serve_http(s, server, page).await;
                        }
                    }
                    None => {
                        let _ = s.write_all(&[5, 4, 0, 1, 0, 0, 0, 0, 0, 0]).await;
                    }
                }
            });
        }
    });
    (port, seen)
}

fn json_ok(ip: &str, country: Option<&str>) -> Reply {
    let body = match country {
        Some(cc) => format!(r#"{{"ip":"{ip}","country":"{cc}"}}"#),
        None => format!(r#"{{"ip":"{ip}"}}"#),
    };
    Reply::Http(format!(
        "HTTP/1.0 200 OK\r\nContent-Type: application/json\r\n\r\n{body}"
    ))
}

fn trace_ok(ip: &str, loc: &str) -> Reply {
    Reply::Http(format!(
        "HTTP/1.0 200 OK\r\nContent-Type: text/plain\r\n\r\nip={ip}\nloc={loc}\n"
    ))
}

#[test]
fn json_provider_answers_are_parsed_and_bad_ones_refused() {
    let ok = b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\r\n{\"ip\":\"198.51.100.9\",\"country\":\"sg\",\"timezone\":\"Asia/Singapore\",\"loc\":\"1.2897,103.8501\"}";
    let loc = answer_for(ok, EchoFormat::Json).unwrap();
    assert_eq!(loc.ip, IpAddr::from([198, 51, 100, 9]));
    assert_eq!(loc.country.as_deref(), Some("SG"));
    assert_eq!(loc.timezone.as_deref(), Some("Asia/Singapore"));
    assert_eq!(loc.coords, Some((1_289_700, 103_850_100)));
    assert_eq!(loc.city, None, "no city named");

    // `ipinfo.io` names the city: kept, trimmed; a name with control characters is dropped.
    let city = b"HTTP/1.1 200 OK\r\n\r\n{\"ip\":\"203.0.113.24\",\"country\":\"US\",\"city\":\" New York \"}";
    assert_eq!(
        answer_for(city, EchoFormat::Json).unwrap().city.as_deref(),
        Some("New York")
    );
    let odd = b"HTTP/1.1 200 OK\r\n\r\n{\"ip\":\"203.0.113.24\",\"city\":\"New\\u0007York\"}";
    assert_eq!(answer_for(odd, EchoFormat::Json).unwrap().city, None);

    let chunked = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n15\r\n{\"ip\":\"198.51.100.9\",\r\n10\r\n\"country\":\"US\"}\n\r\n0\r\n\r\n";
    let c_loc = answer_for(chunked, EchoFormat::Json).unwrap();
    assert_eq!(c_loc.ip, IpAddr::from([198, 51, 100, 9]));
    assert_eq!(c_loc.country.as_deref(), Some("US"));

    let xx = b"HTTP/1.1 200 OK\r\n\r\n{\"ip\":\"198.51.100.9\",\"country\":\"XX\"}";
    assert_eq!(answer_for(xx, EchoFormat::Json).unwrap().country, None);

    let bad_json = b"HTTP/1.1 200 OK\r\n\r\nnot json";
    assert_eq!(
        answer_for(bad_json, EchoFormat::Json).unwrap_err().why,
        Why::EchoUnreadable
    );
    let rate_limited = b"HTTP/1.1 429 Too Many Requests\r\n\r\n{}";
    assert_eq!(
        answer_for(rate_limited, EchoFormat::Json).unwrap_err().why,
        Why::EchoUnreadable
    );
}

#[tokio::test]
async fn primary_blocked_falls_back_to_secondary_json_provider() {
    let (client, server) = mock_tls(&["cloudflare.com", "api.country.is", "ipinfo.io"]);
    let routes = HashMap::from([
        ("ipinfo.io", Reply::SocksRefuse(2)),
        ("api.country.is", json_ok("198.51.100.22", Some("DE"))),
    ]);
    let (port, seen) = mock_socks(routes, server).await;
    let exit = Exit::Socks5(Proxy::new("127.0.0.1", port, None).unwrap());
    let found = through_providers_via(
        &exit,
        &EntryRuntime::Direct,
        PROVIDERS,
        client,
        Duration::from_secs(5),
    )
    .await
    .unwrap();
    assert_eq!(found.ip, IpAddr::from([198, 51, 100, 22]));
    assert_eq!(found.country.as_deref(), Some("DE"));
    assert_eq!(*seen.lock().unwrap(), ["ipinfo.io", "api.country.is"]);
}

#[tokio::test]
async fn unknown_primary_country_is_enriched_from_secondary_provider() {
    let (client, server) = mock_tls(&["cloudflare.com", "api.country.is", "ipinfo.io"]);
    let routes = HashMap::from([
        ("ipinfo.io", json_ok("203.0.113.44", None)),
        ("api.country.is", json_ok("203.0.113.44", Some("JP"))),
    ]);
    let (port, seen) = mock_socks(routes, server).await;
    let exit = Exit::Socks5(Proxy::new("127.0.0.1", port, None).unwrap());
    let found = through_providers_via(
        &exit,
        &EntryRuntime::Direct,
        PROVIDERS,
        client,
        Duration::from_secs(5),
    )
    .await
    .unwrap();
    assert_eq!(found.ip, IpAddr::from([203, 0, 113, 44]));
    assert_eq!(found.country.as_deref(), Some("JP"));
    assert_eq!(*seen.lock().unwrap(), ["ipinfo.io", "api.country.is"]);
}

#[tokio::test]
async fn verify_cross_checks_two_providers_and_breaks_ties_with_third() {
    let (client, server) = mock_tls(&["cloudflare.com", "api.country.is", "ipinfo.io"]);
    // Consistent pair: stops after 2 non-Cloudflare providers.
    let agree = HashMap::from([
        ("ipinfo.io", json_ok("203.0.113.7", Some("NL"))),
        ("api.country.is", json_ok("203.0.113.7", Some("NL"))),
        ("cloudflare.com", trace_ok("203.0.113.7", "NL")),
    ]);
    let (port, seen) = mock_socks(agree, Arc::clone(&server)).await;
    let exit = Exit::Socks5(Proxy::new("127.0.0.1", port, None).unwrap());
    let verified = verify_via(
        &exit,
        &EntryRuntime::Direct,
        PROVIDERS,
        Arc::clone(&client),
        Duration::from_secs(5),
    )
    .await
    .unwrap();
    assert!(verified.cross_checked);
    assert_eq!(verified.observations.len(), 2);
    assert_eq!(verified.located.ip, IpAddr::from([203, 0, 113, 7]));
    let mut first_pair = seen.lock().unwrap().clone();
    first_pair.sort();
    assert_eq!(first_pair, ["api.country.is", "ipinfo.io"]);

    // Rotating/disagreeing pair: consults 3rd provider (Cloudflare) and picks consensus IP.
    let disagree = HashMap::from([
        ("ipinfo.io", json_ok("198.51.100.1", Some("US"))),
        ("api.country.is", json_ok("203.0.113.9", Some("NL"))),
        ("cloudflare.com", trace_ok("203.0.113.9", "NL")),
    ]);
    let (port2, seen2) = mock_socks(disagree, server).await;
    let exit2 = Exit::Socks5(Proxy::new("127.0.0.1", port2, None).unwrap());
    let v2 = verify_via(
        &exit2,
        &EntryRuntime::Direct,
        PROVIDERS,
        client,
        Duration::from_secs(5),
    )
    .await
    .unwrap();
    assert!(v2.cross_checked);
    assert_eq!(v2.observations.len(), 3);
    assert_eq!(v2.located.ip, IpAddr::from([203, 0, 113, 9]));
    assert_eq!(v2.located.country.as_deref(), Some("NL"));
    let log2 = seen2.lock().unwrap().clone();
    assert_eq!(log2.len(), 3);
    let mut pair2 = log2[..2].to_vec();
    pair2.sort();
    assert_eq!(pair2, ["api.country.is", "ipinfo.io"]);
    assert_eq!(log2[2], "cloudflare.com");
}

#[tokio::test]
async fn dead_entry_hop_fails_closed_without_probing_fallbacks_or_exit() {
    let (client, server) = mock_tls(&["cloudflare.com", "api.country.is", "ipinfo.io"]);
    let routes = HashMap::from([("cloudflare.com", trace_ok("203.0.113.7", "NL"))]);
    let (exit_port, seen) = mock_socks(routes, server).await;

    let dead = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let dead_port = dead.local_addr().unwrap().port();
    drop(dead);

    let entry = EntryRuntime::new(&Entry::socks5(Proxy::new("127.0.0.1", dead_port, None).unwrap()));
    let exit = Exit::Socks5(Proxy::new("127.0.0.1", exit_port, None).unwrap());
    let err = through_providers_via(&exit, &entry, PROVIDERS, client, Duration::from_secs(5))
        .await
        .unwrap_err();
    assert_eq!(err.why, Why::EntryUnreachable);
    assert!(
        seen.lock().unwrap().is_empty(),
        "live exit must never be contacted when entry hop is down"
    );
}

#[tokio::test]
async fn verify_breaks_geoip_country_discrepancy_with_third_provider() {
    let (client, server) = mock_tls(&["cloudflare.com", "api.country.is", "ipinfo.io"]);
    let routes = HashMap::from([
        ("ipinfo.io", json_ok("203.0.113.55", Some("US"))),
        ("api.country.is", json_ok("203.0.113.55", Some("DE"))),
        ("cloudflare.com", trace_ok("203.0.113.55", "DE")),
    ]);
    let (port, seen) = mock_socks(routes, server).await;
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
    assert_eq!(verified.located.ip, IpAddr::from([203, 0, 113, 55]));
    assert_eq!(verified.located.country.as_deref(), Some("DE"));
    let log = seen.lock().unwrap().clone();
    assert_eq!(log.len(), 3);
    let mut pair = log[..2].to_vec();
    pair.sort();
    assert_eq!(pair, ["api.country.is", "ipinfo.io"]);
    assert_eq!(log[2], "cloudflare.com");
}

#[test]
fn trusted_tls_config_is_cached_across_calls() {
    let first = trusted().unwrap();
    let second = trusted().unwrap();
    assert!(Arc::ptr_eq(&first, &second));
}

#[tokio::test]
async fn verify_probes_first_two_providers_concurrently() {
    let (client, server) = mock_tls(&["cloudflare.com", "api.country.is", "ipinfo.io"]);
    // Both handlers must reach the barrier concurrently before either answers;
    // a sequential probe deadlocks until `BARRIER_TIMEOUT` and fails fast.
    let barrier = Arc::new(Barrier::new(2));
    let routes = HashMap::from([
        (
            "ipinfo.io",
            Reply::BarrierHttp(
                Arc::clone(&barrier),
                "HTTP/1.0 200 OK\r\nContent-Type: application/json\r\n\r\n{\"ip\":\"203.0.113.7\",\"country\":\"NL\"}"
                    .into(),
            ),
        ),
        (
            "api.country.is",
            Reply::BarrierHttp(
                barrier,
                "HTTP/1.0 200 OK\r\nContent-Type: application/json\r\n\r\n{\"ip\":\"203.0.113.7\",\"country\":\"NL\"}"
                    .into(),
            ),
        ),
        ("cloudflare.com", trace_ok("203.0.113.7", "NL")),
    ]);
    let (port, seen) = mock_socks(routes, server).await;
    let exit = Exit::Socks5(Proxy::new("127.0.0.1", port, None).unwrap());
    let verified = tokio::time::timeout(
        BARRIER_TIMEOUT,
        verify_via(&exit, &EntryRuntime::Direct, PROVIDERS, client, BARRIER_TIMEOUT),
    )
    .await
    .expect("expected first two providers to be probed concurrently")
    .unwrap();
    assert!(verified.cross_checked);
    assert_eq!(verified.observations.len(), 2);
    assert_eq!(verified.located.ip, IpAddr::from([203, 0, 113, 7]));
    let mut probed = seen.lock().unwrap().clone();
    probed.sort();
    assert_eq!(probed, ["api.country.is", "ipinfo.io"]);
}
