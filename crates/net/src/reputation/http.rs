//! Fail-closed HTTPS/1.1 JSON GET client routed strictly through an `anclav-net`
//! exit (`Entry -> Exit`, including WireGuard and Tor). Never falls back to direct
//! host networking and never logs credentials or API keys.

use std::sync::Arc;
use std::time::Duration;

use rustls::ClientConfig;
use rustls::pki_types::ServerName;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio_rustls::TlsConnector;

use crate::entry::{Entry, EntryRuntime, WgClient};
use crate::exit::{Exit, Host, Target, Upstream};
use crate::locate::{TLS_PORT, TOR_PROVIDER_TIMEOUT, trusted};
use crate::why::Why;

pub(crate) const MAX_JSON_BYTES: usize = 64 * 1024;
pub(crate) const DEFAULT_PROVIDER_TIMEOUT: Duration = Duration::from_secs(8);

#[derive(Debug)]
pub(crate) enum FetchError {
    /// Transport/exit failure (dead proxy, dead entry hop, WireGuard/Tor down).
    Exit { why: Why, detail: String },
    /// Timed out waiting for this provider.
    TimedOut,
    /// HTTP 429 rate-limit from the provider.
    RateLimited,
    /// HTTP 401/403 rejected BYOK key.
    InvalidKey,
    /// Non-200 HTTP status or unreadable response from this provider.
    Provider(String),
}

pub(crate) struct Transport {
    exit: Exit,
    entry: EntryRuntime,
    wg: Option<Arc<WgClient>>,
    tls: Arc<ClientConfig>,
    pub(crate) timeout: Duration,
}

impl Transport {
    pub(crate) async fn open(entry: &Entry, exit: &Exit) -> Result<Self, (Why, String)> {
        if matches!(exit, Exit::None) {
            return Err((Why::NoExit, "no exit configured".into()));
        }
        let tls = trusted().map_err(|e| (Why::EchoUntrusted, format!("TLS: {e}")))?;
        let entry_rt = EntryRuntime::new(entry);
        let mut timeout = DEFAULT_PROVIDER_TIMEOUT;

        let wg = match exit {
            Exit::WireGuard(cfg) => {
                if !entry_rt.is_direct() {
                    return Err((
                        Why::IncompatibleEntry,
                        "entry hop cannot chain with WireGuard".into(),
                    ));
                }
                let client = Arc::new(WgClient::from_config((**cfg).clone()));
                client
                    .probe()
                    .await
                    .map_err(|e| (e.why(), format!("wireguard handshake: {e}")))?;
                Some(client)
            }
            Exit::Tor(tor) => {
                if !entry_rt.is_direct() {
                    return Err((Why::IncompatibleEntry, "entry hop cannot chain with Tor".into()));
                }
                tor.ensure_bootstrapped()
                    .await
                    .map_err(|e| (e.why(), e.to_string()))?;
                timeout = timeout.max(TOR_PROVIDER_TIMEOUT);
                None
            }
            _ => None,
        };

        Ok(Self {
            exit: exit.clone(),
            entry: entry_rt,
            wg,
            tls,
            timeout,
        })
    }

    async fn connect(&self, host: &str) -> Result<Upstream, FetchError> {
        let target = Target {
            host: Host::Name(host.to_owned()),
            port: TLS_PORT,
        };
        if let Some(wg) = &self.wg {
            return wg.connect_tcp(&target).await.map_err(|e| FetchError::Exit {
                why: e.why(),
                detail: format!("wireguard to {host}: {e}"),
            });
        }
        self.exit
            .connect_via(&self.entry, &target)
            .await
            .map_err(|e| FetchError::Exit {
                why: e.why(),
                detail: format!("{} to {host}: {e}", self.exit.label()),
            })
    }

    pub(crate) async fn get_json(
        &self,
        host: &str,
        path: &str,
        extra_headers: &[(&str, &str)],
    ) -> Result<serde_json::Value, FetchError> {
        let fut = self.get_json_inner(host, path, extra_headers);
        tokio::time::timeout(self.timeout, fut)
            .await
            .unwrap_or(Err(FetchError::TimedOut))
    }

    async fn get_json_inner(
        &self,
        host: &str,
        path: &str,
        extra_headers: &[(&str, &str)],
    ) -> Result<serde_json::Value, FetchError> {
        let req = build_http_request(host, path, extra_headers)?;
        let up = self.connect(host).await?;
        let name = ServerName::try_from(host)
            .map_err(|e| FetchError::Provider(format!("server name: {e}")))?
            .to_owned();
        let mut tls_stream = TlsConnector::from(Arc::clone(&self.tls))
            .connect(name, up.io)
            .await
            .map_err(|e| FetchError::Provider(format!("TLS handshake: {e}")))?;

        tls_stream
            .write_all(req.as_bytes())
            .await
            .map_err(|e| FetchError::Provider(format!("write: {e}")))?;
        tls_stream
            .flush()
            .await
            .map_err(|e| FetchError::Provider(format!("flush: {e}")))?;

        let mut raw = Vec::new();
        match tls_stream
            .take((MAX_JSON_BYTES + 4096) as u64)
            .read_to_end(&mut raw)
            .await
        {
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof && !raw.is_empty() => {}
            Err(e) => return Err(FetchError::Provider(format!("read: {e}"))),
        }

        let (status, body) = parse_http_response(&raw)?;
        match status {
            200 => {
                serde_json::from_slice(&body).map_err(|e| FetchError::Provider(format!("invalid JSON: {e}")))
            }
            401 | 403 => Err(FetchError::InvalidKey),
            429 => Err(FetchError::RateLimited),
            code => Err(FetchError::Provider(format!("HTTP {code}"))),
        }
    }
}

pub(crate) fn build_http_request(
    host: &str,
    path: &str,
    extra_headers: &[(&str, &str)],
) -> Result<String, FetchError> {
    let has_ctl = |s: &str| s.chars().any(char::is_control);
    if host.is_empty() || has_ctl(host) || host.chars().any(char::is_whitespace) {
        return Err(FetchError::Provider("invalid request host".into()));
    }
    if !path.starts_with('/') || has_ctl(path) || path.chars().any(char::is_whitespace) {
        return Err(FetchError::Provider("invalid request path".into()));
    }
    let mut req = format!(
        "GET {path} HTTP/1.1\r\nHost: {host}\r\nUser-Agent: anclav\r\nAccept: application/json\r\nConnection: close\r\n"
    );
    for (k, v) in extra_headers {
        if k.is_empty() || has_ctl(k) || k.chars().any(|c| c.is_whitespace() || c == ':') || has_ctl(v) {
            return Err(FetchError::Provider("invalid request header".into()));
        }
        req.push_str(k);
        req.push_str(": ");
        req.push_str(v);
        req.push_str("\r\n");
    }
    req.push_str("\r\n");
    Ok(req)
}

pub(crate) fn parse_http_response(raw: &[u8]) -> Result<(u16, Vec<u8>), FetchError> {
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| FetchError::Provider("incomplete HTTP response".into()))?;
    let head = std::str::from_utf8(&raw[..split])
        .map_err(|_| FetchError::Provider("non-UTF-8 HTTP headers".into()))?;
    let body_raw = &raw[split + 4..];

    let mut lines = head.split("\r\n");
    let status_line = lines
        .next()
        .ok_or_else(|| FetchError::Provider("missing HTTP status line".into()))?;
    let status: u16 = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| FetchError::Provider("malformed HTTP status line".into()))?;

    let is_chunked = lines.any(|line| {
        line.split_once(':').is_some_and(|(k, v)| {
            k.trim().eq_ignore_ascii_case("transfer-encoding") && v.to_ascii_lowercase().contains("chunked")
        })
    });

    let body = if is_chunked {
        decode_chunked(body_raw)?
    } else {
        if body_raw.len() > MAX_JSON_BYTES {
            return Err(FetchError::Provider("response exceeded size limit".into()));
        }
        body_raw.to_vec()
    };
    Ok((status, body))
}

fn decode_chunked(mut input: &[u8]) -> Result<Vec<u8>, FetchError> {
    let mut out = Vec::new();
    loop {
        let crlf = input
            .windows(2)
            .position(|w| w == b"\r\n")
            .ok_or_else(|| FetchError::Provider("malformed chunked response".into()))?;
        let size_str = std::str::from_utf8(&input[..crlf])
            .map_err(|_| FetchError::Provider("malformed chunk size".into()))?
            .split(';')
            .next()
            .unwrap_or("")
            .trim();
        let size = usize::from_str_radix(size_str, 16)
            .map_err(|_| FetchError::Provider("invalid chunk size".into()))?;
        input = &input[crlf + 2..];
        if size == 0 {
            break;
        }
        if out.len().saturating_add(size) > MAX_JSON_BYTES {
            return Err(FetchError::Provider(
                "chunked response exceeded size limit".into(),
            ));
        }
        if input.len() < size + 2 {
            return Err(FetchError::Provider("truncated chunked response".into()));
        }
        out.extend_from_slice(&input[..size]);
        input = &input[size + 2..];
    }
    Ok(out)
}
