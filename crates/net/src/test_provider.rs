//! A fake model provider for the VM tests (ADR 0025): HTTPS on this computer's
//! loopback with a certificate of its own for one name, answering every request
//! with the same bytes. Built only with the `test-peer` feature.

use std::sync::Arc;

use rustls::ServerConfig;
use rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;

/// A provider serving `answer` for `name`; its port and its certificate (PEM),
/// which the machine's side must trust. Runs on a thread for the process's life.
pub fn provider(name: &str, answer: Vec<u8>) -> std::io::Result<(u16, String)> {
    let key = rcgen::KeyPair::generate().map_err(std::io::Error::other)?;
    let cert = rcgen::CertificateParams::new(vec![name.to_owned()])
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
    let answer = Arc::new(answer);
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
                            seen.drain(..used);
                            if s.write_all(&answer).await.is_err() || s.flush().await.is_err() {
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
