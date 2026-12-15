//! Host-side HTTP/1.1 API key injector for `DirectHost` VPS profiles (ADR 0032).
//!
//! Real API keys stay strictly in host RAM (`Zeroizing<String>`) and are NEVER
//! written to the VPS disk, environment, or shell rc files. Every proxied call
//! authenticates the random per-session dummy token in constant time, injects
//! the real credential upstream over TLS (`rustls`), and logs secret-free
//! metadata into [`ProxyJournal`] for AI Agents → Request journal.

use std::fmt::Write as _;
use std::fs;
use std::io::{self, BufReader};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError, RwLock};
use std::thread;
use std::time::{Duration, Instant};

use anclav_domain::{Exit, JournalEntry, JournalRow, SecretVar};
use rustls::pki_types::ServerName;
use rustls::{ClientConfig, ClientConnection, StreamOwned};
use zeroize::Zeroizing;

use crate::vault_dial::{
    ConnGuard, LineRead, STREAM_IO_TIMEOUT, Upstream, UpstreamDialer, Upstreams, build_tls_config,
    generate_token, parse_header_line, parse_request_line, read_bounded_line,
};
use crate::vault_journal::{
    ProxyJournal, ProxyRequestMeta, RequestBody, authorize, classify_body, forward_http, now_ms,
    tool_from_headers, write_status,
};

const MAX_HEADER_BYTES: usize = 64 * 1024;
const HEADER_READ_TIMEOUT: Duration = Duration::from_secs(30);
const PRIVATE_SOCKET: u32 = 0o600;

#[derive(Default)]
struct Keys {
    anthropic: Option<Zeroizing<String>>,
    openai: Option<Zeroizing<String>>,
}

impl Keys {
    fn from_secrets(secrets: &[SecretVar]) -> Self {
        let mut keys = Self::default();
        for s in secrets {
            let val = s.value.expose();
            match s.name.as_str() {
                "ANTHROPIC_API_KEY" if !val.is_empty() => {
                    keys.anthropic = Some(Zeroizing::new(val.to_owned()));
                }
                "OPENAI_API_KEY" if !val.is_empty() => {
                    keys.openai = Some(Zeroizing::new(val.to_owned()));
                }
                _ => {}
            }
        }
        keys
    }
}

/// Running host-side Vault proxy bound to `<local_run>/vault-proxy.sock`.
pub struct VaultProxyHandle {
    socket: PathBuf,
    token: Zeroizing<String>,
    keys: Arc<RwLock<Keys>>,
    journal: Arc<Mutex<ProxyJournal>>,
    stop: Arc<AtomicBool>,
}

impl std::fmt::Debug for VaultProxyHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VaultProxyHandle")
            .field("socket", &self.socket)
            .finish_non_exhaustive()
    }
}

impl VaultProxyHandle {
    /// Starts the proxy; when `route` is `Some` (non-`System`), every upstream
    /// request dials strictly through `route` with zero host DNS/direct fallback.
    pub fn start_routed(socket: PathBuf, secrets: &[SecretVar], route: Option<&Exit>) -> io::Result<Self> {
        Self::start_with_upstreams_and_route(socket, secrets, Upstreams::default(), route)
    }

    #[cfg(test)]
    pub(crate) fn start_with_upstreams(
        socket: PathBuf,
        secrets: &[SecretVar],
        upstreams: Upstreams,
    ) -> io::Result<Self> {
        Self::start_with_upstreams_and_route(socket, secrets, upstreams, None)
    }

    pub(crate) fn start_with_upstreams_and_route(
        socket: PathBuf,
        secrets: &[SecretVar],
        upstreams: Upstreams,
        route: Option<&Exit>,
    ) -> io::Result<Self> {
        let dialer = UpstreamDialer::new(route)?;
        let token = generate_token()?;
        let _ = fs::remove_file(&socket);
        let listener = UnixListener::bind(&socket)?;
        fs::set_permissions(&socket, fs::Permissions::from_mode(PRIVATE_SOCKET))?;
        listener.set_nonblocking(true)?;

        let tls_cfg = Arc::new(build_tls_config()?);
        let keys = Arc::new(RwLock::new(Keys::from_secrets(secrets)));
        let journal = Arc::new(Mutex::new(ProxyJournal::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let active_conns = Arc::new(AtomicUsize::new(0));

        let expected = Arc::new(Zeroizing::new(format!("anclav-proxy-{}", token.as_str())));
        let keys_c = Arc::clone(&keys);
        let journal_c = Arc::clone(&journal);
        let stop_c = Arc::clone(&stop);
        thread::spawn(move || {
            while !stop_c.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        // macOS BSD sockets inherit O_NONBLOCK from the listener.
                        if stream.set_nonblocking(false).is_err() {
                            continue;
                        }
                        let Some(guard) = ConnGuard::try_acquire(&active_conns) else {
                            let _ = write_status(&mut stream, 503, "Service Unavailable", b"proxy busy");
                            continue;
                        };
                        let exp = Arc::clone(&expected);
                        let ks = Arc::clone(&keys_c);
                        let jn = Arc::clone(&journal_c);
                        let tls = Arc::clone(&tls_cfg);
                        let ups = upstreams.clone();
                        let dl = dialer.clone();
                        thread::spawn(move || {
                            let _guard = guard;
                            let _ = handle_conn(stream, &exp, &ks, &jn, &tls, &ups, &dl);
                        });
                    }
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(15));
                    }
                    Err(_) => break,
                }
            }
        });

        Ok(Self {
            socket,
            token,
            keys,
            journal,
            stop,
        })
    }

    pub fn token(&self) -> &str {
        &self.token
    }

    pub fn socket_path(&self) -> &Path {
        &self.socket
    }

    pub fn update_secrets(&self, secrets: &[SecretVar]) {
        *self.keys.write().unwrap_or_else(PoisonError::into_inner) = Keys::from_secrets(secrets);
    }

    pub fn journal_rows(&self, after: u64) -> Vec<JournalRow> {
        self.journal
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .rows(after)
    }

    pub fn journal_entry(&self, id: u64) -> Option<JournalEntry> {
        self.journal
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(id)
    }

    pub fn journal_clear(&self) {
        self.journal
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = fs::remove_file(&self.socket);
    }
}

impl Drop for VaultProxyHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

type HttpHead = (String, String, Vec<(String, String)>);

fn read_http_head(
    reader: &mut BufReader<UnixStream>,
    client: &mut UnixStream,
) -> io::Result<Option<HttpHead>> {
    let req_line = match read_bounded_line(reader, MAX_HEADER_BYTES)? {
        LineRead::Eof => return Ok(None),
        LineRead::TooLong => {
            write_status(client, 431, "Request Header Fields Too Large", b"")?;
            return Ok(None);
        }
        LineRead::Line(l) => l,
    };
    let (method, path) = match parse_request_line(&req_line) {
        Ok((m, p)) => (m.to_owned(), p.to_owned()),
        Err((code, msg)) => {
            write_status(client, code, msg, msg.as_bytes())?;
            return Ok(None);
        }
    };
    let mut headers = Vec::new();
    let mut total = req_line.len();
    loop {
        let remaining = MAX_HEADER_BYTES.saturating_sub(total);
        let line = match read_bounded_line(reader, remaining)? {
            LineRead::Eof => {
                write_status(client, 400, "Bad Request", b"truncated headers")?;
                return Ok(None);
            }
            LineRead::TooLong => {
                write_status(client, 431, "Request Header Fields Too Large", b"")?;
                return Ok(None);
            }
            LineRead::Line(l) => l,
        };
        total = total.saturating_add(line.len());
        match parse_header_line(&line) {
            Ok(Some(pair)) => headers.push(pair),
            Ok(None) => break,
            Err((code, msg)) => {
                write_status(client, code, msg, msg.as_bytes())?;
                return Ok(None);
            }
        }
    }
    Ok(Some((method, path, headers)))
}

fn handle_conn(
    mut client: UnixStream,
    expected_token: &str,
    keys: &RwLock<Keys>,
    journal: &Mutex<ProxyJournal>,
    tls_cfg: &Arc<ClientConfig>,
    upstreams: &Upstreams,
    dialer: &UpstreamDialer,
) -> io::Result<()> {
    let _ = client.set_read_timeout(Some(HEADER_READ_TIMEOUT));
    let _ = client.set_write_timeout(Some(STREAM_IO_TIMEOUT));
    let mut reader = BufReader::new(client.try_clone()?);
    let Some((method, path, headers)) = read_http_head(&mut reader, &mut client)? else {
        return Ok(());
    };

    if !authorize(&headers, expected_token) {
        return write_status(&mut client, 403, "Forbidden", b"invalid proxy token");
    }

    let (provider, upstream, stripped_path, auth_header) = match route_request(&path, keys, upstreams) {
        Ok(r) => r,
        Err((code, msg)) => return write_status(&mut client, code, msg, msg.as_bytes()),
    };

    let body = match classify_body(&headers) {
        Ok(b) => b,
        Err((code, msg)) => return write_status(&mut client, code, msg, msg.as_bytes()),
    };

    let mut out = Zeroizing::new(format!(
        "{method} {stripped_path} HTTP/1.1\r\nHost: {}\r\n",
        upstream.host
    ));
    for (k, v) in &headers {
        let lower = k.to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "host" | "connection" | "x-api-key" | "authorization" | "proxy-authorization"
        ) || (body == RequestBody::Chunked && lower == "content-length")
        {
            continue;
        }
        let _ = write!(out, "{k}: {v}\r\n");
    }
    out.reserve(auth_header.len() + "Connection: close\r\n\r\n".len());
    out.push_str(&auth_header);
    out.push_str("Connection: close\r\n\r\n");

    let at_ms = now_ms();
    let started = Instant::now();
    let Ok(upstream_io) = dialer.connect(&upstream.host, upstream.port) else {
        return write_status(&mut client, 502, "Bad Gateway", b"upstream connection failed");
    };
    let _ = client.set_read_timeout(Some(STREAM_IO_TIMEOUT));

    let leftover = reader.buffer().to_vec();
    let mut raw_client = reader.into_inner();
    let (sent, received, status) = if upstream.tls {
        let server_name = ServerName::try_from(upstream.host.clone())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "invalid upstream host"))?;
        let conn = ClientConnection::new(Arc::clone(tls_cfg), server_name)
            .map_err(|e| io::Error::other(e.to_string()))?;
        let mut tls_stream = StreamOwned::new(conn, upstream_io);
        forward_http(&mut tls_stream, out.as_bytes(), &leftover, body, &mut raw_client)?
    } else {
        let mut plain = upstream_io;
        forward_http(&mut plain, out.as_bytes(), &leftover, body, &mut raw_client)?
    };

    let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(0);
    journal
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .record(ProxyRequestMeta {
            at_ms,
            duration_ms,
            tool: tool_from_headers(&headers),
            provider: provider.to_owned(),
            host: upstream.host,
            method,
            path: stripped_path,
            status,
            sent,
            received,
        });
    let _ = raw_client.shutdown(std::net::Shutdown::Write);
    Ok(())
}

type RoutedRequest = (&'static str, Upstream, String, Zeroizing<String>);

fn strip_route_prefix(path: &str, prefix: &str) -> Option<String> {
    let rest = path.strip_prefix(prefix)?;
    if rest.is_empty() {
        Some("/".to_owned())
    } else if rest.starts_with('/') {
        Some(rest.to_owned())
    } else if rest.starts_with('?') {
        Some(format!("/{rest}"))
    } else {
        None
    }
}

fn route_request(
    path: &str,
    keys: &RwLock<Keys>,
    upstreams: &Upstreams,
) -> Result<RoutedRequest, (u16, &'static str)> {
    let guard = keys.read().unwrap_or_else(PoisonError::into_inner);
    if let Some(target) = strip_route_prefix(path, "/anthropic") {
        let key = guard
            .anthropic
            .as_ref()
            .ok_or((503, "anclav vault key not configured"))?;
        return Ok((
            "anthropic",
            upstreams.anthropic.clone(),
            target,
            Zeroizing::new(format!("x-api-key: {}\r\n", key.as_str())),
        ));
    }
    if let Some(target) = strip_route_prefix(path, "/openai") {
        let key = guard
            .openai
            .as_ref()
            .ok_or((503, "anclav vault key not configured"))?;
        return Ok((
            "openai",
            upstreams.openai.clone(),
            target,
            Zeroizing::new(format!("Authorization: Bearer {}\r\n", key.as_str())),
        ));
    }
    Err((404, "unknown vault proxy route"))
}

#[cfg(test)]
#[path = "vault_proxy_tests.rs"]
mod tests;
