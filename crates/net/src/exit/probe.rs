//! Speculative proxy protocol detection (SOCKS5 vs HTTP CONNECT) strictly
//! through the effective entry hop (fail-closed, zero credentials sent).

use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

use super::socks5::{NO_ACCEPTABLE, NO_AUTH, USER_PASSWORD, VERSION};
use super::{ExitError, Proxy, Stream};
use crate::entry::{Entry, EntryRuntime};
use crate::why::Why;

/// Maximum time allowed for each speculative handshake (SOCKS5 greeting or HTTP status line).
const PROBE_HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(4);

/// Maximum bytes read from the first HTTP response line.
const HTTP_STATUS_LINE_MAX: usize = 512;

/// Minimal HTTP CONNECT probe with zero credentials.
const HTTP_CONNECT_PROBE: &[u8] = b"CONNECT example.com:443 HTTP/1.1\r\nHost: example.com:443\r\n\r\n";

/// Result of probing whether a proxy speaks SOCKS5 or HTTP CONNECT.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProxyProtocolProbe {
    Socks5,
    Http,
    Unreachable { why: Why },
    EntryDown { why: Why },
}

enum StepOutcome {
    Matched,
    NotMatched { timed_out: bool },
}

/// Opens a byte stream to `proxy` strictly through `entry`.
///
/// Strict fail-closed: when `!entry.is_direct()`, routes ONLY via
/// `EntryRuntime::connect_tcp` (never calls direct `TcpStream::connect` or host
/// DNS). Any `ExitError::EntryDown` is preserved verbatim for immediate abort.
async fn open_stream(entry: &EntryRuntime, proxy: &Proxy) -> Result<Box<dyn Stream>, ExitError> {
    if entry.is_direct() {
        let s = proxy.reach().await?;
        let _ = s.set_nodelay(true);
        Ok(Box::new(s))
    } else {
        let up = entry.connect_tcp(&proxy.target()).await?;
        Ok(up.io)
    }
}

fn map_open_error(err: ExitError) -> ProxyProtocolProbe {
    match err {
        ExitError::EntryDown { why, .. } => ProxyProtocolProbe::EntryDown { why },
        other => ProxyProtocolProbe::Unreachable { why: other.why() },
    }
}

/// Step 1: send a SOCKS5 greeting with zero credentials and read the 2-byte server choice.
async fn try_socks5(mut stream: Box<dyn Stream>, has_auth: bool) -> StepOutcome {
    let greeting: &[u8] = if has_auth {
        &[VERSION, 0x02, NO_AUTH, USER_PASSWORD]
    } else {
        &[VERSION, 0x01, NO_AUTH]
    };
    let io_res = tokio::time::timeout(PROBE_HANDSHAKE_TIMEOUT, async {
        stream.write_all(greeting).await?;
        stream.flush().await?;
        let mut reply = [0u8; 2];
        stream.read_exact(&mut reply).await?;
        Ok::<[u8; 2], std::io::Error>(reply)
    })
    .await;
    match io_res {
        Ok(Ok([VERSION, NO_AUTH | USER_PASSWORD | NO_ACCEPTABLE])) => StepOutcome::Matched,
        Ok(_) => StepOutcome::NotMatched { timed_out: false },
        Err(_) => StepOutcome::NotMatched { timed_out: true },
    }
}

/// Returns true iff `line` begins with `HTTP/1.0 ` or `HTTP/1.1 ` followed by a
/// valid 3-digit HTTP status code (`100..=599`).
fn is_http_status_line(line: &[u8]) -> bool {
    let Some(rest) = line
        .strip_prefix(b"HTTP/1.1 ")
        .or_else(|| line.strip_prefix(b"HTTP/1.0 "))
    else {
        return false;
    };
    let Some(digits) = rest.get(..3) else {
        return false;
    };
    if !digits.iter().all(u8::is_ascii_digit) {
        return false;
    }
    if !matches!(rest.get(3).copied(), None | Some(b' ' | b'\r' | b'\n')) {
        return false;
    }
    let code =
        u16::from(digits[0] - b'0') * 100 + u16::from(digits[1] - b'0') * 10 + u16::from(digits[2] - b'0');
    (100..=599).contains(&code)
}

/// Step 2: send a credential-free `CONNECT` request and inspect the first status line.
async fn try_http(mut stream: Box<dyn Stream>) -> StepOutcome {
    let io_res = tokio::time::timeout(PROBE_HANDSHAKE_TIMEOUT, async {
        stream.write_all(HTTP_CONNECT_PROBE).await?;
        stream.flush().await?;
        let mut reader = BufReader::new(stream);
        let mut line = Vec::new();
        let n = (&mut reader)
            .take(HTTP_STATUS_LINE_MAX as u64)
            .read_until(b'\n', &mut line)
            .await?;
        Ok::<(usize, Vec<u8>), std::io::Error>((n, line))
    })
    .await;
    match io_res {
        Ok(Ok((n, line))) if n > 0 && is_http_status_line(&line) => StepOutcome::Matched,
        Ok(_) => StepOutcome::NotMatched { timed_out: false },
        Err(_) => StepOutcome::NotMatched { timed_out: true },
    }
}

/// Probes whether `host:port` speaks SOCKS5 or HTTP CONNECT through `entry`.
///
/// Never sends user credentials during speculative probing and never falls back
/// to a direct connection when `entry` is non-direct.
pub async fn probe_proxy_protocol(
    entry: &Entry,
    host: &str,
    port: u16,
    has_auth: bool,
) -> ProxyProtocolProbe {
    let proxy = match Proxy::new(host, port, None) {
        Ok(p) => p,
        Err(e) => return ProxyProtocolProbe::Unreachable { why: e.why() },
    };
    let entry_rt = EntryRuntime::new(entry);

    // Step 1: SOCKS5 greeting (zero credentials).
    let stream1 = match open_stream(&entry_rt, &proxy).await {
        Ok(s) => s,
        Err(e) => return map_open_error(e),
    };
    let socks_timed_out = match try_socks5(stream1, has_auth).await {
        StepOutcome::Matched => return ProxyProtocolProbe::Socks5,
        StepOutcome::NotMatched { timed_out } => timed_out,
    };

    // Step 2: HTTP CONNECT on a fresh stream through the same entry hop (zero credentials).
    let stream2 = match open_stream(&entry_rt, &proxy).await {
        Ok(s) => s,
        Err(e) => return map_open_error(e),
    };
    match try_http(stream2).await {
        StepOutcome::Matched => ProxyProtocolProbe::Http,
        StepOutcome::NotMatched { timed_out } => ProxyProtocolProbe::Unreachable {
            why: if socks_timed_out && timed_out {
                Why::ProxyTimedOut
            } else {
                Why::ProxyFailed
            },
        },
    }
}

#[cfg(test)]
#[path = "probe_tests.rs"]
mod tests;
