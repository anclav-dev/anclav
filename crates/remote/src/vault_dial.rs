//! Upstream dialer and connection-concurrency guard for host-side
//! `vault_proxy` (ADR 0032): every upstream API connection is opened from the
//! `DirectHost` server itself ([`UpstreamDialer`]), never from this computer.

use std::io::{self, BufRead, Read, Write};
#[cfg(test)]
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::Duration;

use ring::rand::{SecureRandom, SystemRandom};
use rustls::{ClientConfig, RootCertStore};
use zeroize::Zeroizing;

use crate::command::Call;

#[cfg(test)]
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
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

/// Blocking upstream byte stream: a TCP connection opened from the server
/// (`ssh -W`), or, in tests, straight from here.
pub(crate) enum UpstreamIo {
    #[cfg(test)]
    Tcp(TcpStream),
    Server(UnixStream),
}

impl Read for UpstreamIo {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            #[cfg(test)]
            Self::Tcp(s) => s.read(buf),
            Self::Server(s) => s.read(buf),
        }
    }
}

impl Write for UpstreamIo {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match self {
            #[cfg(test)]
            Self::Tcp(s) => s.write(buf),
            Self::Server(s) => s.write(buf),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self {
            #[cfg(test)]
            Self::Tcp(s) => s.flush(),
            Self::Server(s) => s.flush(),
        }
    }
}

/// The ssh call that opens a TCP connection to `host:port` from the server
/// (`-W`, over the server's own connection and route).
pub(crate) type ServerCall = Arc<dyn Fn(&str, u16) -> Call + Send + Sync>;

/// Where the model APIs are dialed from: the server a `DirectHost` profile runs
/// on (ADR 0032 §3), so its requests leave from the VPS like the rest of its
/// traffic, never from this computer's address or resolver. TLS still ends here,
/// where the real key is added: the server carries only ciphertext. No fallback:
/// when the server cannot open the connection (`AllowTcpForwarding no`, the
/// server unreachable), the request fails.
#[derive(Clone)]
pub(crate) enum UpstreamDialer {
    /// Straight from here, for tests against a local upstream only.
    #[cfg(test)]
    Direct,
    Server(ServerCall),
}

impl UpstreamDialer {
    pub(crate) fn connect(&self, host: &str, port: u16) -> io::Result<UpstreamIo> {
        match self {
            #[cfg(test)]
            Self::Direct => connect_direct(host, port),
            Self::Server(call) => connect_from_server(&call(plain_host(host)?, port)),
        }
    }
}

/// `host` when it is a plain DNS name (it goes on ssh's command line).
fn plain_host(host: &str) -> io::Result<&str> {
    let plain = !host.is_empty()
        && !host.starts_with(['-', '.'])
        && host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-'));
    if plain {
        Ok(host)
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "not a plain upstream host",
        ))
    }
}

/// Runs `call` (`ssh … -W host:port …`) with one end of a socket pair as its
/// input and output; the other end is the stream. ssh ends when the stream is
/// dropped; a thread waits for it so it never stays a zombie.
fn connect_from_server(call: &Call) -> io::Result<UpstreamIo> {
    let (local, relay) = UnixStream::pair()?;
    let output = OwnedFd::from(relay.try_clone()?);
    let keep_key = call.keep_staged_key();
    let mut child = call
        .command()
        .stdin(Stdio::from(OwnedFd::from(relay)))
        .stdout(Stdio::from(output))
        .stderr(Stdio::null())
        .spawn()?;
    thread::Builder::new()
        .name("vault-proxy-upstream".into())
        .spawn(move || {
            let _keep = keep_key;
            child.wait()
        })?;
    local.set_read_timeout(Some(STREAM_IO_TIMEOUT))?;
    local.set_write_timeout(Some(STREAM_IO_TIMEOUT))?;
    Ok(UpstreamIo::Server(local))
}

#[cfg(test)]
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

pub(crate) fn generate_token() -> io::Result<Zeroizing<String>> {
    let mut raw = [0u8; 32];
    SystemRandom::new()
        .fill(&mut raw)
        .map_err(|_| io::Error::other("CSPRNG failure"))?;
    Ok(Zeroizing::new(anclav_domain::hex_encode(&raw)))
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
