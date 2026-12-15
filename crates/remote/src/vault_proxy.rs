//! Host-side HTTP/1.1 API key injector for `DirectHost` VPS profiles (ADR 0032).
//!
//! Real API keys stay strictly in host RAM (`Zeroizing<String>`) and are NEVER
//! written to the VPS disk, environment, or shell rc files. Every proxied call
//! authenticates the random per-session dummy token in constant time, injects
//! the real credential upstream over TLS (`rustls`), and logs secret-free
//! metadata into [`ProxyJournal`] for AI Agents → Request journal.

use std::fmt::Write as _;
use std::fs;
use std::io::{self, BufRead, BufReader};
use std::net::TcpStream;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError, RwLock};
use std::thread;
use std::time::{Duration, Instant};

use anclav_domain::{JournalEntry, JournalRow, SecretVar};
use ring::rand::{SecureRandom, SystemRandom};
use rustls::pki_types::ServerName;
use rustls::{ClientConfig, ClientConnection, RootCertStore, StreamOwned};
use zeroize::Zeroizing;

use crate::vault_journal::{
    ProxyJournal, ProxyRequestMeta, RequestBody, authorize, classify_body, forward_http, now_ms,
    tool_from_headers, write_status,
};

const MAX_HEADER_BYTES: usize = 64 * 1024;
const PRIVATE_SOCKET: u32 = 0o600;

#[derive(Debug, Clone)]
pub(crate) struct Upstream {
    pub host: String,
    pub port: u16,
    pub tls: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct Upstreams {
    pub anthropic: Upstream,
    pub openai: Upstream,
}

impl Default for Upstreams {
    fn default() -> Self {
        Self {
            anthropic: Upstream {
                host: "api.anthropic.com".to_owned(),
                port: 443,
                tls: true,
            },
            openai: Upstream {
                host: "api.openai.com".to_owned(),
                port: 443,
                tls: true,
            },
        }
    }
}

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
    pub fn start(socket: PathBuf, secrets: &[SecretVar]) -> io::Result<Self> {
        Self::start_with_upstreams(socket, secrets, Upstreams::default())
    }

    pub(crate) fn start_with_upstreams(
        socket: PathBuf,
        secrets: &[SecretVar],
        upstreams: Upstreams,
    ) -> io::Result<Self> {
        let token = generate_token()?;
        let _ = fs::remove_file(&socket);
        let listener = UnixListener::bind(&socket)?;
        fs::set_permissions(&socket, fs::Permissions::from_mode(PRIVATE_SOCKET))?;
        listener.set_nonblocking(true)?;

        let tls_cfg = Arc::new(build_tls_config()?);
        let keys = Arc::new(RwLock::new(Keys::from_secrets(secrets)));
        let journal = Arc::new(Mutex::new(ProxyJournal::default()));
        let stop = Arc::new(AtomicBool::new(false));

        let expected = Arc::new(Zeroizing::new(format!("anclav-proxy-{}", token.as_str())));
        let keys_c = Arc::clone(&keys);
        let journal_c = Arc::clone(&journal);
        let stop_c = Arc::clone(&stop);
        thread::spawn(move || {
            while !stop_c.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let exp = Arc::clone(&expected);
                        let ks = Arc::clone(&keys_c);
                        let jn = Arc::clone(&journal_c);
                        let tls = Arc::clone(&tls_cfg);
                        let ups = upstreams.clone();
                        thread::spawn(move || {
                            let _ = handle_conn(stream, &exp, &ks, &jn, &tls, &ups);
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

fn generate_token() -> io::Result<Zeroizing<String>> {
    let mut raw = [0u8; 32];
    SystemRandom::new()
        .fill(&mut raw)
        .map_err(|_| io::Error::other("CSPRNG failure"))?;
    let mut hex = String::with_capacity(64);
    for b in raw {
        let _ = write!(hex, "{b:02x}");
    }
    Ok(Zeroizing::new(hex))
}

#[expect(deprecated, reason = "ring is the workspace-wide rustls provider")]
fn build_tls_config() -> io::Result<ClientConfig> {
    let mut roots = RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| io::Error::other(e.to_string()))?
        .with_root_certificates(roots)
        .with_no_client_auth()
        .pipe(Ok)
}

trait Pipe: Sized {
    fn pipe<T>(self, f: impl FnOnce(Self) -> T) -> T {
        f(self)
    }
}
impl<T> Pipe for T {}

fn handle_conn(
    mut client: UnixStream,
    expected_token: &str,
    keys: &RwLock<Keys>,
    journal: &Mutex<ProxyJournal>,
    tls_cfg: &Arc<ClientConfig>,
    upstreams: &Upstreams,
) -> io::Result<()> {
    let _ = client.set_read_timeout(Some(Duration::from_secs(30)));
    let mut reader = BufReader::new(client.try_clone()?);
    let mut req_line = String::new();
    if reader.read_line(&mut req_line)? == 0 {
        return Ok(());
    }
    let mut headers = Vec::new();
    let mut total = req_line.len();
    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line)?;
        total = total.saturating_add(n);
        if n == 0 || total > MAX_HEADER_BYTES {
            return write_status(&mut client, 431, "Request Header Fields Too Large", b"");
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            headers.push((k.trim().to_owned(), v.trim().to_owned()));
        }
    }

    if !authorize(&headers, expected_token) {
        return write_status(&mut client, 403, "Forbidden", b"invalid proxy token");
    }

    let mut parts = req_line.split_whitespace();
    let (Some(method), Some(path)) = (parts.next(), parts.next()) else {
        return write_status(&mut client, 400, "Bad Request", b"malformed request");
    };

    let (provider, upstream, stripped_path, auth_header) = match route_request(path, keys, upstreams) {
        Ok(r) => r,
        Err((code, msg)) => return write_status(&mut client, code, msg, msg.as_bytes()),
    };

    let body = match classify_body(&headers) {
        Ok(b) => b,
        Err((code, msg)) => return write_status(&mut client, code, msg, msg.as_bytes()),
    };

    let mut out = format!("{method} {stripped_path} HTTP/1.1\r\nHost: {}\r\n", upstream.host);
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
    out.push_str(&auth_header);
    out.push_str("Connection: close\r\n\r\n");

    let at_ms = now_ms();
    let started = Instant::now();
    let tcp = TcpStream::connect((upstream.host.as_str(), upstream.port))?;
    let _ = tcp.set_nodelay(true);
    let _ = client.set_read_timeout(None);

    let leftover = reader.buffer().to_vec();
    let mut raw_client = reader.into_inner();
    let (sent, received, status) = if upstream.tls {
        let server_name = ServerName::try_from(upstream.host.clone())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "invalid upstream host"))?;
        let conn = ClientConnection::new(Arc::clone(tls_cfg), server_name)
            .map_err(|e| io::Error::other(e.to_string()))?;
        let mut tls_stream = StreamOwned::new(conn, tcp);
        forward_http(&mut tls_stream, out.as_bytes(), &leftover, body, &mut raw_client)?
    } else {
        let mut plain = tcp;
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
            method: method.to_owned(),
            path: stripped_path,
            status,
            sent,
            received,
        });
    let _ = raw_client.shutdown(std::net::Shutdown::Write);
    Ok(())
}

type RoutedRequest = (&'static str, Upstream, String, Zeroizing<String>);

fn route_request(
    path: &str,
    keys: &RwLock<Keys>,
    upstreams: &Upstreams,
) -> Result<RoutedRequest, (u16, &'static str)> {
    let guard = keys.read().unwrap_or_else(PoisonError::into_inner);
    if let Some(rest) = path.strip_prefix("/anthropic") {
        let key = guard
            .anthropic
            .as_ref()
            .ok_or((503, "anclav vault key not configured"))?;
        let target = if rest.is_empty() { "/" } else { rest };
        return Ok((
            "anthropic",
            upstreams.anthropic.clone(),
            target.to_owned(),
            Zeroizing::new(format!("x-api-key: {}\r\n", key.as_str())),
        ));
    }
    if let Some(rest) = path.strip_prefix("/openai") {
        let key = guard
            .openai
            .as_ref()
            .ok_or((503, "anclav vault key not configured"))?;
        let target = if rest.is_empty() { "/" } else { rest };
        return Ok((
            "openai",
            upstreams.openai.clone(),
            target.to_owned(),
            Zeroizing::new(format!("Authorization: Bearer {}\r\n", key.as_str())),
        ));
    }
    Err((404, "unknown vault proxy route"))
}

#[cfg(test)]
#[path = "vault_proxy_tests.rs"]
mod tests;
