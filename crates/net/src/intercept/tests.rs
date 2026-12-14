#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test helpers fail the test on purpose"
)]

//! A watched connection end to end without a VM: a client that trusts the boot's
//! authority, the relay, and a fake provider with a certificate of its own.

use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName};
use rustls::{ClientConfig, RootCertStore, ServerConfig};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Notify, mpsc};
use tokio_rustls::{TlsAcceptor, TlsConnector};

use super::*;
use crate::exit::{Host, Target};

const HOST: &str = "api.example.test";

const EVENTS: [&str; 2] = ["event: message_start\ndata: {}\n\n", "data: {\"type\":\"x\"}\n\n"];

/// A streamed answer in two chunks.
fn answer() -> Vec<u8> {
    let mut a =
        b"HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ntransfer-encoding: chunked\r\n\r\n".to_vec();
    for e in EVENTS {
        a.extend_from_slice(format!("{:x}\r\n{e}\r\n", e.len()).as_bytes());
    }
    a.extend_from_slice(b"0\r\n\r\n");
    a
}

/// The provider: answers every request on a connection with [`answer`].
async fn provider_with(answer: Vec<u8>) -> (u16, CertificateDer<'static>) {
    let answer = Arc::new(answer);
    let key = rcgen::KeyPair::generate().unwrap();
    let cert = rcgen::CertificateParams::new(vec![HOST.to_owned()])
        .unwrap()
        .self_signed(&key)
        .unwrap();
    let der = cert.der().clone();
    let config = ServerConfig::builder_with_provider(crate::locate::provider())
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(
            vec![der.clone()],
            PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key.serialize_der())),
        )
        .unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let acceptor = TlsAcceptor::from(Arc::new(config));
    tokio::spawn(async move {
        while let Ok((tcp, _)) = listener.accept().await {
            let (acceptor, answer) = (acceptor.clone(), Arc::clone(&answer));
            tokio::spawn(async move {
                let Ok(mut s) = acceptor.accept(tcp).await else {
                    return;
                };
                let mut buf = vec![0u8; 8192];
                let mut seen = Vec::new();
                while let Ok(n) = s.read(&mut buf).await {
                    if n == 0 {
                        return;
                    }
                    seen.extend_from_slice(&buf[..n]);
                    // A request's head and its 2-byte body.
                    while let Some(end) = seen.windows(4).position(|w| w == b"\r\n\r\n") {
                        if seen.len() < end + 6 {
                            break;
                        }
                        seen.drain(..end + 6);
                        s.write_all(&answer).await.unwrap();
                        s.flush().await.unwrap();
                    }
                }
            });
        }
    });
    (port, der)
}

fn client(root: CertificateDer<'static>) -> TlsConnector {
    let mut roots = RootCertStore::empty();
    roots.add(root).unwrap();
    let mut c = ClientConfig::builder_with_provider(crate::locate::provider())
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_root_certificates(roots)
        .with_no_client_auth();
    c.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
    TlsConnector::from(Arc::new(c))
}

struct Setup {
    journal: Arc<Journal>,
    records: Arc<Mutex<Vec<Record>>>,
    authority: Arc<Authority>,
    port: u16,
    provider_root: CertificateDer<'static>,
}

async fn setup() -> Setup {
    setup_with(answer()).await
}

async fn setup_with(answer: Vec<u8>) -> Setup {
    setup_trusting(answer, true).await
}

/// `trust`: our own TLS trusts the provider's certificate (else it is a
/// private one, as a person's endpoint may have).
async fn setup_trusting(answer: Vec<u8>, trust: bool) -> Setup {
    let (port, provider_root) = provider_with(answer).await;
    let authority = Arc::new(Authority::new(&[HOST.to_owned()], SystemTime::now()).unwrap());
    let records = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&records);
    let mut roots = RootCertStore::empty();
    if trust {
        roots.add(provider_root.clone()).unwrap();
    }
    let journal = Journal::new(
        Some(Arc::clone(&authority)),
        vec![Watched {
            host: HOST.into(),
            port: 443,
            open: true,
        }],
        Arc::new(AtomicBool::new(true)),
        Arc::new(move |r| sink.lock().unwrap().push(r)),
    )
    .unwrap()
    .trusting(roots)
    .unwrap();
    Setup {
        journal: Arc::new(journal),
        records,
        authority,
        port,
        provider_root,
    }
}

/// The guest's end of one watched connection: a stream whose bytes go through
/// the stack's channels to [`carry`].
async fn guest_conn(s: &Setup) -> tokio::io::DuplexStream {
    let up = TcpStream::connect(("127.0.0.1", s.port)).await.unwrap();
    let watch = s
        .journal
        .watch(
            &Target {
                host: Host::Name(HOST.into()),
                port: 443,
            },
            false,
        )
        .unwrap();
    let (to_exit, from_guest) = mpsc::channel::<Vec<u8>>(4);
    let (to_guest, mut from_exit) = mpsc::channel::<Vec<u8>>(4);
    tokio::spawn(async move {
        let (wake, failed) = (Notify::new(), AtomicBool::new(false));
        carry(Box::new(up), from_guest, to_guest, &wake, &failed, watch).await;
    });
    let (mine, bridge) = tokio::io::duplex(64 * 1024);
    let (mut rd, mut wr) = tokio::io::split(bridge);
    tokio::spawn(async move {
        let mut buf = vec![0u8; 8192];
        while let Ok(n) = rd.read(&mut buf).await {
            if n == 0 || to_exit.send(buf[..n].to_vec()).await.is_err() {
                break;
            }
        }
    });
    tokio::spawn(async move {
        while let Some(c) = from_exit.recv().await {
            if wr.write_all(&c).await.is_err() {
                break;
            }
        }
        let _ = wr.shutdown().await;
    });
    mine
}

async fn wait_for(records: &Mutex<Vec<Record>>, n: usize) {
    for _ in 0..200 {
        if records.lock().unwrap().len() >= n {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("{} records, wanted {n}", records.lock().unwrap().len());
}

const REQUEST: &[u8] =
    b"POST /v1/messages HTTP/1.1\r\nhost: api.example.test\r\nx-api-key: sk-1\r\ncontent-length: 2\r\n\r\n{}";

#[tokio::test]
async fn a_client_trusting_the_authority_is_read_on_the_way_to_the_real_host() {
    let s = setup().await;
    let name = ServerName::try_from(HOST).unwrap();
    let mut tls = client(s.authority.certificate())
        .connect(name, guest_conn(&s).await)
        .await
        .unwrap();
    assert_eq!(tls.get_ref().1.alpn_protocol(), Some(&b"http/1.1"[..]));
    for _ in 0..2 {
        tls.write_all(REQUEST).await.unwrap();
        let mut got = Vec::new();
        while !got.ends_with(b"0\r\n\r\n") {
            let mut buf = [0u8; 1024];
            let n = tls.read(&mut buf).await.unwrap();
            assert!(n > 0, "closed early");
            got.extend_from_slice(&buf[..n]);
        }
        assert_eq!(got, answer(), "the answer passes unchanged");
    }
    wait_for(&s.records, 2).await;
    let r = s.records.lock().unwrap();
    let Kind::Exchange(ex) = &r[0].kind else {
        panic!("{:?}", r[0])
    };
    assert_eq!(ex.request.path, "/v1/messages");
    assert_eq!(ex.request_body, b"{}");
    assert_eq!(ex.response.as_ref().map(|h| h.status), Some(200));
    assert!(ex.complete);
    assert!(String::from_utf8_lossy(&ex.response_body).contains("message_start"));
    assert_eq!(r[0].host, HOST);
}

#[tokio::test]
async fn a_client_that_refuses_the_authority_fails_once_then_passes() {
    let s = setup().await;
    let connect = |root| {
        let s = &s;
        async move {
            let name = ServerName::try_from(HOST).unwrap();
            client(root).connect(name, guest_conn(s).await).await
        }
    };
    assert!(connect(s.provider_root.clone()).await.is_err());
    wait_for(&s.records, 1).await;
    assert!(matches!(s.records.lock().unwrap()[0].kind, Kind::Refused));
    let mut tls = connect(s.provider_root.clone()).await.unwrap();
    tls.write_all(REQUEST).await.unwrap();
    let mut buf = [0u8; 16];
    assert!(tls.read(&mut buf).await.unwrap() > 0);
    drop(tls);
    wait_for(&s.records, 2).await;
    assert!(matches!(
        s.records.lock().unwrap()[1].kind,
        Kind::Passed(Passed::Refused)
    ));
}

#[tokio::test]
async fn a_host_whose_certificate_we_cannot_verify_fails_once_then_passes() {
    let s = setup_trusting(answer(), false).await;
    let connect = |root| {
        let s = &s;
        async move {
            let name = ServerName::try_from(HOST).unwrap();
            client(root).connect(name, guest_conn(s).await).await
        }
    };
    // The guest's side is ours; our own to the host fails on its certificate.
    if let Ok(mut tls) = connect(s.authority.certificate()).await {
        let _ = tls.write_all(REQUEST).await;
        let mut buf = [0u8; 16];
        assert!(!matches!(tls.read(&mut buf).await, Ok(n) if n > 0));
    }
    wait_for(&s.records, 1).await;
    assert!(matches!(s.records.lock().unwrap()[0].kind, Kind::Unverified(_)));
    // From then on the tool meets the host itself and checks it itself.
    let mut tls = connect(s.provider_root.clone()).await.unwrap();
    tls.write_all(REQUEST).await.unwrap();
    let mut buf = [0u8; 16];
    assert!(tls.read(&mut buf).await.unwrap() > 0);
    drop(tls);
    wait_for(&s.records, 2).await;
    assert!(matches!(
        s.records.lock().unwrap()[1].kind,
        Kind::Passed(Passed::Unverified)
    ));
}

#[test]
fn the_authority_vouches_only_for_its_names() {
    let a = Authority::new(&[HOST.to_owned()], SystemTime::now()).unwrap();
    assert!(a.leaf(HOST).is_some());
    assert!(a.leaf("eu.api.example.test").is_some());
    assert!(a.leaf("example.org").is_none());
    assert!(a.leaf("evilapi.example.test").is_none());
    let pem = a.certificate_pem().to_lowercase();
    assert!(!pem.contains("anclav") && !pem.contains("enclave"));
}

/// What reading costs: a long streamed answer through an opened connection,
/// against the same bytes untouched (run in release with `--ignored --nocapture`).
#[tokio::test]
#[ignore = "a measurement, not a check"]
async fn measure_reading_a_long_stream() {
    const EVENTS: usize = 32 * 1024;
    let event = format!(
        "event: content_block_delta\ndata: {{\"type\":\"content_block_delta\",\"delta\":{{\"type\":\"text_delta\",\"text\":\"{}\"}}}}\n\n",
        "x".repeat(900)
    );
    let mut a =
        b"HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ntransfer-encoding: chunked\r\n\r\n".to_vec();
    for _ in 0..EVENTS {
        a.extend_from_slice(format!("{:x}\r\n{event}\r\n", event.len()).as_bytes());
    }
    a.extend_from_slice(b"0\r\n\r\n");
    let total = a.len();
    let s = setup_with(a).await;
    let name = ServerName::try_from(HOST).unwrap();
    let started = std::time::Instant::now();
    let mut tls = client(s.authority.certificate())
        .connect(name, guest_conn(&s).await)
        .await
        .unwrap();
    tls.write_all(REQUEST).await.unwrap();
    let mut got = 0;
    let mut buf = vec![0u8; 64 * 1024];
    while got < total {
        let n = tls.read(&mut buf).await.unwrap();
        assert!(n > 0);
        got += n;
    }
    let opened = started.elapsed();
    wait_for(&s.records, 1).await;
    eprintln!(
        "{} MiB streamed and read in {opened:?}: {:.0} MiB/s on one core (TLS twice, the copy read, the body kept to 16 MiB)",
        total >> 20,
        f64::from(u32::try_from(total >> 20).unwrap()) / opened.as_secs_f64()
    );
}
