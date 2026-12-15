//! Upstream TCP / routed dialer and connection-concurrency guard for
//! host-side `vault_proxy` (ADR 0032).
//!
//! When a `DirectHost` server has a configured proxy or WireGuard route
//! (`!matches!(server.route, PublicExit::System)`), every upstream API request
//! dials strictly through [`RouteDialer`] with zero host DNS resolution and
//! zero fallback to direct host TCP.

use std::fmt::Write as _;
use std::io::{self, BufRead, Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use anclav_domain::Exit;
use anclav_net::{Host, Target};
use ring::rand::{SecureRandom, SystemRandom};
use rustls::{ClientConfig, RootCertStore};
use tokio::sync::oneshot;
use zeroize::Zeroizing;

use crate::route::RouteDialer;

pub(crate) const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
pub(crate) const STREAM_IO_TIMEOUT: Duration = Duration::from_secs(120);
pub(crate) const MAX_CONCURRENT_CONNS: usize = 64;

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

/// RAII concurrency guard capping active `vault_proxy` worker threads.
pub(crate) struct ConnGuard(Arc<AtomicUsize>);

impl ConnGuard {
    pub(crate) fn try_acquire(counter: &Arc<AtomicUsize>) -> Option<Self> {
        let mut cur = counter.load(Ordering::Acquire);
        loop {
            if cur >= MAX_CONCURRENT_CONNS {
                return None;
            }
            match counter.compare_exchange_weak(cur, cur + 1, Ordering::AcqRel, Ordering::Acquire) {
                Ok(_) => return Some(Self(Arc::clone(counter))),
                Err(next) => cur = next,
            }
        }
    }
}

impl Drop for ConnGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Blocking upstream byte stream (either direct TCP or bridged through [`RouteDialer`]).
pub(crate) enum UpstreamIo {
    Tcp(TcpStream),
    Routed(UnixStream),
}

impl Read for UpstreamIo {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            Self::Tcp(s) => s.read(buf),
            Self::Routed(s) => s.read(buf),
        }
    }
}

impl Write for UpstreamIo {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match self {
            Self::Tcp(s) => s.write(buf),
            Self::Routed(s) => s.write(buf),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self {
            Self::Tcp(s) => s.flush(),
            Self::Routed(s) => s.flush(),
        }
    }
}

pub(crate) struct RoutedRuntime {
    dialer: Arc<RouteDialer>,
    rt_handle: tokio::runtime::Handle,
    stop: Option<oneshot::Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for RoutedRuntime {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

/// Dials upstream LLM hosts either directly (with timeout) or strictly through
/// the server's configured route (fail-closed, zero host DNS/direct fallback).
#[derive(Clone)]
pub(crate) enum UpstreamDialer {
    Direct,
    Routed(Arc<RoutedRuntime>),
}

impl UpstreamDialer {
    pub(crate) fn new(route: Option<&Exit>) -> io::Result<Self> {
        let Some(exit) = route else {
            return Ok(Self::Direct);
        };
        if matches!(exit, Exit::System) {
            return Ok(Self::Direct);
        }
        let dialer = Arc::new(RouteDialer::from_route(exit)?);
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_io()
            .enable_time()
            .build()?;
        let rt_handle = runtime.handle().clone();
        let (stop_tx, stop_rx) = oneshot::channel::<()>();
        let thread = thread::Builder::new()
            .name("vault-proxy-route".into())
            .spawn(move || {
                runtime.block_on(async move {
                    let _ = stop_rx.await;
                });
            })?;
        Ok(Self::Routed(Arc::new(RoutedRuntime {
            dialer,
            rt_handle,
            stop: Some(stop_tx),
            thread: Some(thread),
        })))
    }

    pub(crate) fn connect(&self, host: &str, port: u16) -> io::Result<UpstreamIo> {
        match self {
            Self::Direct => connect_direct(host, port),
            Self::Routed(rt) => connect_routed(rt, host, port),
        }
    }
}

fn connect_direct(host: &str, port: u16) -> io::Result<UpstreamIo> {
    let addrs: Vec<SocketAddr> = (host, port).to_socket_addrs()?.collect();
    if addrs.is_empty() {
        return Err(io::Error::new(io::ErrorKind::NotFound, "no upstream address"));
    }
    let mut last_err = None;
    for addr in addrs {
        match TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT) {
            Ok(tcp) => {
                let _ = tcp.set_nodelay(true);
                let _ = tcp.set_read_timeout(Some(STREAM_IO_TIMEOUT));
                let _ = tcp.set_write_timeout(Some(STREAM_IO_TIMEOUT));
                return Ok(UpstreamIo::Tcp(tcp));
            }
            Err(e) => last_err = Some(e),
        }
    }
    Err(last_err.unwrap_or_else(|| io::Error::other("upstream connect failed")))
}

fn connect_routed(rt: &RoutedRuntime, host: &str, port: u16) -> io::Result<UpstreamIo> {
    let target = Target {
        host: host
            .parse()
            .map_or_else(|_| Host::Name(host.to_owned()), Host::Ip),
        port,
    };
    let (local, relay) = UnixStream::pair()?;
    local.set_nonblocking(false)?;
    local.set_read_timeout(Some(STREAM_IO_TIMEOUT))?;
    local.set_write_timeout(Some(STREAM_IO_TIMEOUT))?;
    relay.set_nonblocking(true)?;

    let (tx, rx) = std::sync::mpsc::sync_channel::<io::Result<()>>(1);
    let dialer = Arc::clone(&rt.dialer);
    rt.rt_handle.spawn(async move {
        let connected = tokio::time::timeout(CONNECT_TIMEOUT, dialer.connect(&target)).await;
        match connected {
            Ok(Ok(mut up)) => {
                let Ok(mut unix) = tokio::net::UnixStream::from_std(relay) else {
                    let _ = tx.send(Err(io::Error::other("routed relay stream failed")));
                    return;
                };
                let _ = tx.send(Ok(()));
                let _ = tokio::io::copy_bidirectional(&mut unix, &mut up.io).await;
            }
            Ok(Err(e)) => {
                let _ = tx.send(Err(io::Error::other(format!("routed connect failed: {e}"))));
            }
            Err(_) => {
                let _ = tx.send(Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "routed upstream connect timed out",
                )));
            }
        }
    });
    rx.recv()
        .map_err(|_| io::Error::other("routed dialer closed"))??;
    Ok(UpstreamIo::Routed(local))
}

pub(crate) fn generate_token() -> io::Result<Zeroizing<String>> {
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
pub(crate) fn build_tls_config() -> io::Result<ClientConfig> {
    let mut roots = RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    Ok(ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| io::Error::other(e.to_string()))?
        .with_root_certificates(roots)
        .with_no_client_auth())
}

pub(crate) enum LineRead {
    Eof,
    TooLong,
    Line(String),
}

pub(crate) fn read_bounded_line(reader: &mut impl BufRead, max_bytes: usize) -> io::Result<LineRead> {
    let mut line = String::new();
    let limit = (max_bytes as u64).saturating_add(1);
    let n = Read::take(reader, limit).read_line(&mut line)?;
    if n == 0 {
        return Ok(LineRead::Eof);
    }
    if n > max_bytes {
        return Ok(LineRead::TooLong);
    }
    Ok(LineRead::Line(line))
}

pub(crate) fn strip_line_ending(raw: &str) -> Result<&str, (u16, &'static str)> {
    let trimmed = raw
        .strip_suffix("\r\n")
        .or_else(|| raw.strip_suffix('\n'))
        .ok_or((400, "malformed line ending"))?;
    if trimmed.contains('\r') || trimmed.contains('\n') {
        return Err((400, "bare CR or LF in header"));
    }
    Ok(trimmed)
}

pub(crate) fn parse_request_line(raw: &str) -> Result<(&str, &str), (u16, &'static str)> {
    let line = strip_line_ending(raw)?;
    if line.bytes().any(|b| b < 0x20 || b == 0x7f) {
        return Err((400, "control character in request line"));
    }
    let mut parts = line.split(' ');
    let (Some(method), Some(path), Some(version), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err((400, "malformed request line"));
    };
    let valid_method = !method.is_empty() && method.bytes().all(is_tchar);
    let valid_version = version == "HTTP/1.1" || version == "HTTP/1.0";
    if !valid_method || !path.starts_with('/') || !valid_version {
        return Err((400, "malformed request line"));
    }
    Ok((method, path))
}

pub(crate) fn parse_header_line(raw: &str) -> Result<Option<(String, String)>, (u16, &'static str)> {
    let line = strip_line_ending(raw)?;
    if line.is_empty() {
        return Ok(None);
    }
    let (name, value) = line.split_once(':').ok_or((400, "malformed header"))?;
    if name.is_empty() || !name.bytes().all(is_tchar) {
        return Err((400, "invalid header name"));
    }
    let val = value.trim_matches([' ', '\t']);
    if val.bytes().any(|b| (b < 0x20 && b != b'\t') || b == 0x7f) {
        return Err((400, "control character in header value"));
    }
    Ok(Some((name.to_owned(), val.to_owned())))
}

const fn is_tchar(b: u8) -> bool {
    b.is_ascii_alphanumeric()
        || matches!(
            b,
            b'!' | b'#'
                | b'$'
                | b'%'
                | b'&'
                | b'\''
                | b'*'
                | b'+'
                | b'-'
                | b'.'
                | b'^'
                | b'_'
                | b'`'
                | b'|'
                | b'~'
        )
}
