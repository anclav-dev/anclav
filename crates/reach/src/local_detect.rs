//! Fast parallel discovery of local VPN / proxy listeners on `127.0.0.1`
//! (ADR 0039): probes a curated list of well-known loopback ports concurrently
//! with tight timeouts and zero credentials transmitted.

use std::net::{Ipv4Addr, SocketAddr};
use std::time::{Duration, Instant};

use anclav_app::AdapterError;
use anclav_domain::ProxyKind;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio::task::JoinSet;

/// Maximum time allowed for a loopback TCP connect during local discovery.
const CONNECT_TIMEOUT: Duration = Duration::from_millis(350);

/// Maximum time allowed for a loopback SOCKS5 greeting reply.
const SOCKS5_HANDSHAKE_TIMEOUT: Duration = Duration::from_millis(350);

/// Maximum time allowed for a loopback HTTP `CONNECT` status line (unauthenticated
/// HTTP-only VPN proxies may dial the upstream tunnel before answering `200`).
const HTTP_HANDSHAKE_TIMEOUT: Duration = Duration::from_millis(1500);

/// Maximum bytes read from the first HTTP status line.
const HTTP_STATUS_LINE_MAX: usize = 512;

/// Credential-free `SOCKS5` greeting advertising no-auth (`0x00`) and username/password (`0x02`).
const SOCKS5_GREETING: &[u8] = &[0x05, 0x02, 0x00, 0x02];

/// Credential-free HTTP `CONNECT` probe.
const HTTP_CONNECT_PROBE: &[u8] = b"CONNECT example.com:443 HTTP/1.1\r\nHost: example.com:443\r\n\r\n";

/// Curated well-known local VPN / proxy ports on `127.0.0.1`, ordered by priority.
pub const LOCAL_PROXY_TARGETS: &[(u16, &str)] = &[
    (10808, "v2rayN / Nekoray"),
    (10809, "v2rayN / Nekoray"),
    (7890, "Clash / Mihomo"),
    (7891, "Clash / Mihomo"),
    (7897, "Clash Verge / Mihomo"),
    (2080, "Nekoray / sing-box"),
    (2081, "Nekoray / sing-box"),
    (12334, "Hiddify"),
    (20170, "v2rayA"),
    (20171, "v2rayA"),
    (1080, "Local SOCKS5 / VPN"),
    (1081, "Local proxy"),
    (9050, "Tor"),
    (9150, "Tor Browser"),
    (8080, "Local HTTP proxy"),
    (8118, "Local HTTP proxy"),
    (8888, "Local HTTP proxy"),
];

/// A local loopback proxy detected on `127.0.0.1`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetectedLocalProxy {
    pub port: u16,
    pub kind: ProxyKind,
    pub app_hint: &'static str,
    pub requires_auth: bool,
    pub rtt_ms: u32,
}

/// Scans [`LOCAL_PROXY_TARGETS`] on `127.0.0.1` concurrently on a dedicated
/// current-thread Tokio runtime (matching `probe_proxy_protocol`).
pub fn detect_local_proxies() -> Result<Vec<DetectedLocalProxy>, AdapterError> {
    detect_local_proxies_on(LOCAL_PROXY_TARGETS)
}

/// Scans an explicit list of `(port, app_hint)` targets on `127.0.0.1`
/// concurrently, preserving target priority order in the returned list.
pub fn detect_local_proxies_on(
    targets: &[(u16, &'static str)],
) -> Result<Vec<DetectedLocalProxy>, AdapterError> {
    if targets.is_empty() {
        return Ok(Vec::new());
    }
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    Ok(runtime.block_on(scan_targets(targets)))
}

async fn scan_targets(targets: &[(u16, &'static str)]) -> Vec<DetectedLocalProxy> {
    let mut set = JoinSet::new();
    for (idx, &(port, app_hint)) in targets.iter().enumerate() {
        set.spawn(async move { probe_port(port, app_hint).await.map(|found| (idx, found)) });
    }
    let mut found = Vec::new();
    while let Some(joined) = set.join_next().await {
        if let Ok(Some(item)) = joined {
            found.push(item);
        }
    }
    found.sort_by_key(|(idx, _)| *idx);
    found.into_iter().map(|(_, item)| item).collect()
}

async fn connect_loopback(port: u16) -> Option<(TcpStream, u32)> {
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let started = Instant::now();
    let stream = tokio::time::timeout(CONNECT_TIMEOUT, TcpStream::connect(addr))
        .await
        .ok()?
        .ok()?;
    let rtt_ms = u32::try_from(started.elapsed().as_millis()).unwrap_or(u32::MAX);
    let _ = stream.set_nodelay(true);
    Some((stream, rtt_ms))
}

/// Probes one loopback port for `SOCKS5` first, then HTTP `CONNECT` on a fresh socket.
async fn probe_port(port: u16, app_hint: &'static str) -> Option<DetectedLocalProxy> {
    let (stream, rtt_ms) = connect_loopback(port).await?;
    if let Some(requires_auth) = try_socks5(stream).await {
        return Some(DetectedLocalProxy {
            port,
            kind: ProxyKind::Socks5,
            app_hint,
            requires_auth,
            rtt_ms,
        });
    }

    let (stream2, _) = connect_loopback(port).await?;
    let requires_auth = try_http(stream2).await?;
    Some(DetectedLocalProxy {
        port,
        kind: ProxyKind::Http,
        app_hint,
        requires_auth,
        rtt_ms,
    })
}

/// Sends a credential-free `SOCKS5` greeting and returns `Some(requires_auth)` if valid.
async fn try_socks5(mut stream: TcpStream) -> Option<bool> {
    let reply = tokio::time::timeout(SOCKS5_HANDSHAKE_TIMEOUT, async {
        stream.write_all(SOCKS5_GREETING).await?;
        stream.flush().await?;
        let mut buf = [0u8; 2];
        stream.read_exact(&mut buf).await?;
        Ok::<[u8; 2], std::io::Error>(buf)
    })
    .await
    .ok()?
    .ok()?;

    match reply {
        [0x05, 0x00] => Some(false),
        [0x05, 0x02 | 0xFF] => Some(true),
        _ => None,
    }
}

/// Parses an `HTTP/1.0` or `HTTP/1.1` status line and returns its 3-digit status code (`100..=599`).
fn parse_http_status(line: &[u8]) -> Option<u16> {
    let rest = line
        .strip_prefix(b"HTTP/1.1 ")
        .or_else(|| line.strip_prefix(b"HTTP/1.0 "))?;
    let digits = rest.get(..3)?;
    if !digits.iter().all(u8::is_ascii_digit) {
        return None;
    }
    if !matches!(rest.get(3).copied(), None | Some(b' ' | b'\r' | b'\n')) {
        return None;
    }
    let code =
        u16::from(digits[0] - b'0') * 100 + u16::from(digits[1] - b'0') * 10 + u16::from(digits[2] - b'0');
    (100..=599).contains(&code).then_some(code)
}

/// HTTP status codes emitted by real HTTP `CONNECT` proxies (rejecting `3xx`, `400`, `404`,
/// `405`, `501`, etc. returned by ordinary local web/dev servers on `:8080` or `:8888`).
const fn is_http_proxy_connect_status(status: u16) -> bool {
    matches!(status, 200 | 403 | 407 | 502 | 503 | 504)
}

/// Sends a credential-free HTTP `CONNECT` probe and returns `Some(status == 407)` on proxy status.
async fn try_http(mut stream: TcpStream) -> Option<bool> {
    let (n, line) = tokio::time::timeout(HTTP_HANDSHAKE_TIMEOUT, async {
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
    .await
    .ok()?
    .ok()?;

    if n == 0 {
        return None;
    }
    parse_http_status(&line)
        .filter(|&status| is_http_proxy_connect_status(status))
        .map(|status| status == 407)
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread;

    use super::*;

    fn spawn_socks5_mock(reply: [u8; 2]) -> (u16, thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = thread::spawn(move || {
            let (mut sock, _) = listener.accept().unwrap();
            let mut req = [0u8; 4];
            sock.read_exact(&mut req).unwrap();
            assert_eq!(req, SOCKS5_GREETING);
            sock.write_all(&reply).unwrap();
        });
        (port, handle)
    }

    fn spawn_http_mock(status_line: &'static [u8]) -> (u16, thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = thread::spawn(move || {
            // Connection 1: reject SOCKS5 greeting so detector retries with HTTP CONNECT.
            let (mut sock1, _) = listener.accept().unwrap();
            let mut buf = [0u8; 4];
            let _ = sock1.read(&mut buf);
            let _ = sock1.write_all(b"HTTP/1.1 400 Bad Request\r\n\r\n");
            drop(sock1);

            // Connection 2: receive HTTP CONNECT and answer with status line.
            let (mut sock2, _) = listener.accept().unwrap();
            let mut req = [0u8; 128];
            let n = sock2.read(&mut req).unwrap();
            assert!(req[..n].starts_with(b"CONNECT example.com:443 HTTP/1.1"));
            sock2.write_all(status_line).unwrap();
        });
        (port, handle)
    }

    fn spawn_garbage_mock() -> (u16, thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = thread::spawn(move || {
            for _ in 0..2 {
                let Ok((mut sock, _)) = listener.accept() else {
                    break;
                };
                let mut buf = [0u8; 64];
                let _ = sock.read(&mut buf);
                let _ = sock.write_all(b"SSH-2.0-OpenSSH_9.6\r\n");
            }
        });
        (port, handle)
    }

    #[test]
    fn socks5_no_auth_detected() {
        let (port, handle) = spawn_socks5_mock([0x05, 0x00]);
        let found = detect_local_proxies_on(&[(port, "Clash / Mihomo")]).unwrap();
        handle.join().unwrap();

        assert_eq!(found.len(), 1);
        assert_eq!(found[0].port, port);
        assert_eq!(found[0].kind, ProxyKind::Socks5);
        assert_eq!(found[0].app_hint, "Clash / Mihomo");
        assert!(!found[0].requires_auth);
    }

    #[test]
    fn socks5_auth_required_detected_for_userpass_and_no_acceptable() {
        let (p1, h1) = spawn_socks5_mock([0x05, 0x02]);
        let (p2, h2) = spawn_socks5_mock([0x05, 0xFF]);
        let found = detect_local_proxies_on(&[(p1, "v2rayN / Nekoray"), (p2, "Hiddify")]).unwrap();
        h1.join().unwrap();
        h2.join().unwrap();

        assert_eq!(found.len(), 2);
        assert_eq!(found[0].kind, ProxyKind::Socks5);
        assert!(found[0].requires_auth);
        assert_eq!(found[1].kind, ProxyKind::Socks5);
        assert!(found[1].requires_auth);
    }

    #[test]
    fn http_407_detected_as_auth_required() {
        let (port, handle) = spawn_http_mock(b"HTTP/1.1 407 Proxy Authentication Required\r\n\r\n");
        let found = detect_local_proxies_on(&[(port, "Local HTTP proxy")]).unwrap();
        handle.join().unwrap();

        assert_eq!(found.len(), 1);
        assert_eq!(found[0].port, port);
        assert_eq!(found[0].kind, ProxyKind::Http);
        assert!(found[0].requires_auth);
    }

    #[test]
    fn http_200_and_403_detected_without_auth() {
        let (p1, h1) = spawn_http_mock(b"HTTP/1.1 200 Connection Established\r\n\r\n");
        let (p2, h2) = spawn_http_mock(b"HTTP/1.0 403 Forbidden\r\n\r\n");
        let found = detect_local_proxies_on(&[(p1, "Clash / Mihomo"), (p2, "Local HTTP proxy")]).unwrap();
        h1.join().unwrap();
        h2.join().unwrap();

        assert_eq!(found.len(), 2);
        assert_eq!(found[0].kind, ProxyKind::Http);
        assert!(!found[0].requires_auth);
        assert_eq!(found[1].kind, ProxyKind::Http);
        assert!(!found[1].requires_auth);
    }

    #[test]
    fn non_proxy_garbage_listener_and_closed_port_ignored_and_order_preserved() {
        let closed = TcpListener::bind("127.0.0.1:0").unwrap();
        let closed_port = closed.local_addr().unwrap().port();
        drop(closed);

        let (garbage_port, h_garbage) = spawn_garbage_mock();
        let (http_port, h_http) = spawn_http_mock(b"HTTP/1.1 200 Connection Established\r\n\r\n");
        let (socks_port, h_socks) = spawn_socks5_mock([0x05, 0x00]);

        let targets = [
            (closed_port, "Closed"),
            (garbage_port, "SSH banner"),
            (http_port, "First"),
            (socks_port, "Second"),
        ];
        let found = detect_local_proxies_on(&targets).unwrap();
        h_garbage.join().unwrap();
        h_http.join().unwrap();
        h_socks.join().unwrap();

        assert_eq!(found.len(), 2);
        assert_eq!((found[0].port, found[0].kind, found[0].app_hint), (http_port, ProxyKind::Http, "First"));
        assert_eq!((found[1].port, found[1].kind, found[1].app_hint), (socks_port, ProxyKind::Socks5, "Second"));
    }

    #[test]
    fn ordinary_http_dev_servers_are_not_falsely_detected_as_proxies() {
        let mut handles = Vec::new();
        let mut targets = Vec::new();
        for reply in [
            b"HTTP/1.1 302 Found\r\n\r\n".as_slice(),
            b"HTTP/1.1 400 Bad Request\r\n\r\n".as_slice(),
            b"HTTP/1.1 404 Not Found\r\n\r\n".as_slice(),
            b"HTTP/1.1 405 Method Not Allowed\r\n\r\n".as_slice(),
            b"HTTP/1.1 501 Not Implemented\r\n\r\n".as_slice(),
        ] {
            let (port, handle) = spawn_http_mock(reply);
            handles.push(handle);
            targets.push((port, "Local HTTP proxy"));
        }
        let found = detect_local_proxies_on(&targets).unwrap();
        for handle in handles {
            handle.join().unwrap();
        }
        assert!(found.is_empty(), "expected dev servers to be ignored, got {found:?}");
    }
}
