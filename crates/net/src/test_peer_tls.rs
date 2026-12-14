//! HTTPS/TLS 1.3 responder on port 443 for `TestPeer` (feature `test-peer`),
//! serving Cloudflare trace and JSON echo pages over smoltcp TCP sockets with
//! a test CA trusted by `Network::with_test_locate_ca`.

use std::io::{Cursor, ErrorKind, Read, Write};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use rustls::{ServerConfig, ServerConnection};
use smoltcp::socket::tcp;
use smoltcp::wire::IpListenEndpoint;

use super::{CLIENT_ADDRESS, COUNTRY};
use crate::intercept::{Authority, Leaves};
use crate::locate::TLS_PORT;

const ECHO_HOSTS: &[&str] = &["cloudflare.com", "api.country.is", "ipinfo.io"];

/// Builds a self-signed test CA + SNI-resolving TLS server config for the echo providers.
pub(super) fn make_tls() -> (Vec<u8>, Arc<ServerConfig>) {
    let names: Vec<String> = ECHO_HOSTS.iter().map(|s| (*s).to_owned()).collect();
    let auth = Arc::new(Authority::new(&names, SystemTime::now()).unwrap());
    let ca_der = auth.certificate().to_vec();
    let server = ServerConfig::builder_with_provider(crate::locate::provider())
        .with_protocol_versions(&[&rustls::version::TLS13])
        .unwrap()
        .with_no_client_auth()
        .with_cert_resolver(Arc::new(Leaves(auth)));
    (ca_der, Arc::new(server))
}

pub(super) fn listen_tls(sock: &mut tcp::Socket<'_>) {
    sock.listen(IpListenEndpoint {
        addr: None,
        port: TLS_PORT,
    })
    .unwrap();
}

pub(super) struct HttpsConn {
    conn: ServerConnection,
    request: Vec<u8>,
    tls_out: Vec<u8>,
    tls_out_at: usize,
    replied: bool,
}

impl HttpsConn {
    pub(super) fn new(cfg: &Arc<ServerConfig>) -> Self {
        Self {
            conn: ServerConnection::new(Arc::clone(cfg)).unwrap(),
            request: Vec::new(),
            tls_out: Vec::new(),
            tls_out_at: 0,
            replied: false,
        }
    }

    pub(super) fn poll(&mut self, sock: &mut tcp::Socket<'_>, seen: &Mutex<Vec<String>>) {
        while sock.can_recv() && self.conn.wants_read() {
            let mut consumed = 0usize;
            let got = sock.recv(|b| {
                let mut cur = Cursor::new(b);
                match self.conn.read_tls(&mut cur) {
                    Ok(n) => {
                        consumed = n;
                        (n, Ok(()))
                    }
                    Err(e) => (0, Err(e)),
                }
            });
            match got {
                Ok(Ok(())) if consumed > 0 => {}
                _ => break,
            }
        }
        if self.conn.process_new_packets().is_err() {
            sock.abort();
            return;
        }
        if !self.replied {
            let mut buf = [0u8; 1024];
            loop {
                match self.conn.reader().read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => self.request.extend_from_slice(&buf[..n]),
                    Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                    Err(_) => break,
                }
            }
            if let Some(end) = self.request.windows(4).position(|w| w == b"\r\n\r\n") {
                let head = String::from_utf8_lossy(&self.request[..end]).into_owned();
                let path = head.split_whitespace().nth(1).unwrap_or("/").to_owned();
                let sni = self.conn.server_name().unwrap_or("unknown").to_owned();
                seen.lock().unwrap().push(format!("https {sni} {path}"));
                let page = if sni == "cloudflare.com" || path == crate::locate::ECHO.path {
                    let body = format!("h=cloudflare.com\nip={CLIENT_ADDRESS}\nloc={COUNTRY}\n");
                    format!("HTTP/1.0 200 OK\r\nContent-Type: text/plain\r\n\r\n{body}")
                } else {
                    let body = format!(r#"{{"ip":"{CLIENT_ADDRESS}","country":"{COUNTRY}"}}"#);
                    format!("HTTP/1.0 200 OK\r\nContent-Type: application/json\r\n\r\n{body}")
                };
                let _ = self.conn.writer().write_all(page.as_bytes());
                self.conn.send_close_notify();
                self.replied = true;
            }
        }
        loop {
            if self.tls_out_at < self.tls_out.len() {
                if !sock.can_send() {
                    break;
                }
                match sock.send_slice(&self.tls_out[self.tls_out_at..]) {
                    Ok(n) if n > 0 => self.tls_out_at += n,
                    _ => break,
                }
            } else {
                self.tls_out.clear();
                self.tls_out_at = 0;
                if !self.conn.wants_write() || !sock.can_send() {
                    break;
                }
                if self.conn.write_tls(&mut self.tls_out).unwrap_or(0) == 0 {
                    break;
                }
            }
        }
        if self.replied && !self.conn.wants_write() && self.tls_out_at >= self.tls_out.len() {
            sock.close();
        }
    }
}
