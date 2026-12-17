//! A fake model provider for the VM tests (ADR 0025): HTTPS on this computer's
//! loopback with a certificate of its own for one name, answering every request
//! with the same bytes. Built only with the `test-peer` feature.

use std::sync::Arc;

use rustls::ServerConfig;
use rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;

/// The bytes a request (its head and body) is answered with.
pub(crate) type Answer = Arc<dyn Fn(&[u8]) -> Vec<u8> + Send + Sync>;

/// A provider serving `answer` for `name`; its port and its certificate (PEM),
/// which the machine's side must trust. Runs on a thread for the process's life.
pub fn provider(name: &str, answer: Vec<u8>) -> std::io::Result<(u16, String)> {
    serve(&[name], Arc::new(move |_: &[u8]| answer.clone()), false)
}

/// An HTTPS server for `names` (one certificate for all) answering each request
/// with `answer`'s bytes; `once`: closing the connection after it, as a page read
/// to its end needs.
pub(crate) fn serve(names: &[&str], answer: Answer, once: bool) -> std::io::Result<(u16, String)> {
    let key = rcgen::KeyPair::generate().map_err(std::io::Error::other)?;
    let names: Vec<String> = names.iter().map(|n| (*n).to_owned()).collect();
    let cert = rcgen::CertificateParams::new(names)
        .and_then(|p| p.self_signed(&key))
        .map_err(std::io::Error::other)?;
    let config = ServerConfig::builder_with_provider(crate::locate::provider())
        .with_safe_default_protocol_versions()
        .and_then(|b| {
            b.with_no_client_auth().with_single_cert(
                vec![cert.der().clone()],
                PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key.serialize_der())),
            )
        })
        .map_err(std::io::Error::other)?;
    let std_listener = std::net::TcpListener::bind("127.0.0.1:0")?;
    let port = std_listener.local_addr()?.port();
    std_listener.set_nonblocking(true)?;
    let acceptor = TlsAcceptor::from(Arc::new(config));
    std::thread::spawn(move || {
        let Ok(rt) = tokio::runtime::Builder::new_current_thread().enable_all().build() else {
            return;
        };
        rt.block_on(async move {
            let Ok(listener) = TcpListener::from_std(std_listener) else {
                return;
            };
            while let Ok((tcp, _)) = listener.accept().await {
                let (acceptor, answer) = (acceptor.clone(), Arc::clone(&answer));
                tokio::spawn(async move {
                    let Ok(mut s) = acceptor.accept(tcp).await else {
                        return;
                    };
                    let mut seen = Vec::new();
                    let mut buf = vec![0u8; 16 * 1024];
                    while let Ok(n) = s.read(&mut buf).await {
                        if n == 0 {
                            return;
                        }
                        seen.extend_from_slice(&buf[..n]);
                        while let Some(used) = whole_request(&seen) {
                            let reply = answer(&seen[..used]);
                            seen.drain(..used);
                            if s.write_all(&reply).await.is_err() || s.flush().await.is_err() {
                                return;
                            }
                            if once {
                                let _ = s.shutdown().await;
                                return;
                            }
                        }
                    }
                });
            }
        });
    });
    Ok((port, cert.pem()))
}

/// The length of the first whole request in `b` (its head and a body by length).
fn whole_request(b: &[u8]) -> Option<usize> {
    let end = b.windows(4).position(|w| w == b"\r\n\r\n")? + 4;
    let head = String::from_utf8_lossy(&b[..end]).to_ascii_lowercase();
    let body = head
        .lines()
        .find_map(|l| l.strip_prefix("content-length:"))
        .and_then(|v| v.trim().parse::<usize>().ok())
        .unwrap_or(0);
    (b.len() >= end + body).then_some(end + body)
}

/// Trusts the certificates of `pem` besides Mozilla's roots for every page the
/// network asks for itself (location lookups, names asked of a public resolver):
/// the VM tests serve those on this computer. The config, for the lookups' own.
pub(crate) fn trust_for_tests(pem: &str) -> Option<Arc<rustls::ClientConfig>> {
    use rustls::pki_types::CertificateDer;
    use rustls::pki_types::pem::PemObject;
    let mut roots = rustls::RootCertStore {
        roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
    };
    for cert in CertificateDer::pem_slice_iter(pem.as_bytes()) {
        roots.add(cert.ok()?).ok()?;
    }
    let config = crate::locate::config(roots).ok()?;
    let _ = crate::locate::TRUSTED_TLS.set(Arc::clone(&config));
    Some(config)
}
