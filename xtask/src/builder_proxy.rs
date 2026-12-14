//! Minimal std-only host HTTP/CONNECT proxy over a Unix domain socket for the
//! image builder VM.
//!
//! `cargo xtask builder-proxy --socket <path> [--pidfile <path>]`

use std::fs::{self, DirBuilder, OpenOptions};
use std::io::{self, ErrorKind, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::os::unix::fs::{DirBuilderExt, FileTypeExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;
use std::time::Duration;

#[path = "builder_proxy_http.rs"]
mod http;
#[path = "builder_proxy_net.rs"]
mod net;
#[cfg(test)]
#[path = "builder_proxy_tests.rs"]
mod tests;

use self::http::{
    BodyFraming, HeadRead, ParseError, ParsedRequest, parse_request_head, read_request_head,
    send_connect_error, send_error,
};
use self::net::{Policy, connect_upstream};

const DIR_MODE: u32 = 0o700;
const SOCKET_MODE: u32 = 0o600;
const IO_TIMEOUT: Duration = Duration::from_secs(300);
const MAX_ACTIVE_CONNECTIONS: usize = 256;

static TMP_SEQ: AtomicUsize = AtomicUsize::new(0);

#[derive(Debug)]
struct SocketGuard {
    socket_path: PathBuf,
    pidfile: Option<PathBuf>,
}

impl Drop for SocketGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.socket_path);
        if let Some(ref pf) = self.pidfile {
            let _ = fs::remove_file(pf);
        }
    }
}

#[derive(Debug)]
struct ConnSlot {
    active: Arc<AtomicUsize>,
}

impl ConnSlot {
    fn try_acquire(active: &Arc<AtomicUsize>) -> Option<Self> {
        let mut cur = active.load(Ordering::Relaxed);
        while cur < MAX_ACTIVE_CONNECTIONS {
            match active.compare_exchange_weak(cur, cur + 1, Ordering::AcqRel, Ordering::Relaxed) {
                Ok(_) => {
                    return Some(Self {
                        active: Arc::clone(active),
                    });
                }
                Err(next) => cur = next,
            }
        }
        None
    }
}

impl Drop for ConnSlot {
    fn drop(&mut self) {
        self.active.fetch_sub(1, Ordering::AcqRel);
    }
}

#[derive(Debug)]
struct ProxyServer {
    listener: UnixListener,
    _guard: SocketGuard,
    policy: Policy,
    stop: Arc<AtomicBool>,
    active: Arc<AtomicUsize>,
}

impl ProxyServer {
    fn bind(socket_path: &Path, pidfile: Option<&Path>, policy: Policy) -> io::Result<Self> {
        remove_stale_socket(socket_path)?;
        ensure_private_parent(socket_path)?;
        let listener = UnixListener::bind(socket_path)?;
        let mut guard = SocketGuard {
            socket_path: socket_path.to_path_buf(),
            pidfile: None,
        };
        fs::set_permissions(socket_path, fs::Permissions::from_mode(SOCKET_MODE))?;
        if let Some(pf) = pidfile {
            write_pidfile_safely(pf)?;
            guard.pidfile = Some(pf.to_path_buf());
        }
        Ok(Self {
            listener,
            _guard: guard,
            policy,
            stop: Arc::new(AtomicBool::new(false)),
            active: Arc::new(AtomicUsize::new(0)),
        })
    }

    #[cfg(test)]
    fn stop_handle(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.stop)
    }

    fn serve(self) -> io::Result<()> {
        for incoming in self.listener.incoming() {
            if self.stop.load(Ordering::Acquire) {
                break;
            }
            match incoming {
                Ok(mut stream) => {
                    let Some(slot) = ConnSlot::try_acquire(&self.active) else {
                        let _ = send_error(&mut stream, 503, "Service Unavailable", "busy\n");
                        continue;
                    };
                    let policy = self.policy;
                    let _ = thread::Builder::new().name("proxy-conn".into()).spawn(move || {
                        let _slot = slot;
                        handle_client(stream, policy);
                    });
                }
                Err(err) if err.kind() == ErrorKind::Interrupted => {}
                Err(err) => return Err(err),
            }
        }
        Ok(())
    }
}

/// Entry point for `cargo xtask builder-proxy --socket <path> [--pidfile <path>]`.
pub fn run_cli(args: &[String]) -> io::Result<()> {
    let (socket, pidfile) = parse_cli_args(args)?;
    ProxyServer::bind(&socket, pidfile.as_deref(), Policy::PublicOnly)?.serve()
}

fn parse_cli_args(args: &[String]) -> io::Result<(PathBuf, Option<PathBuf>)> {
    let mut socket = None;
    let mut pidfile = None;
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        if let Some(v) = arg.strip_prefix("--socket=") {
            socket = Some(PathBuf::from(v));
        } else if arg == "--socket" {
            let v = it
                .next()
                .ok_or_else(|| io::Error::new(ErrorKind::InvalidInput, "--socket requires a path"))?;
            socket = Some(PathBuf::from(v));
        } else if let Some(v) = arg.strip_prefix("--pidfile=") {
            pidfile = Some(PathBuf::from(v));
        } else if arg == "--pidfile" {
            let v = it
                .next()
                .ok_or_else(|| io::Error::new(ErrorKind::InvalidInput, "--pidfile requires a path"))?;
            pidfile = Some(PathBuf::from(v));
        } else {
            return Err(io::Error::new(
                ErrorKind::InvalidInput,
                format!("unknown argument: {arg}"),
            ));
        }
    }
    let socket = socket.ok_or_else(|| {
        io::Error::new(
            ErrorKind::InvalidInput,
            "usage: cargo xtask builder-proxy --socket <path> [--pidfile <path>]",
        )
    })?;
    Ok((socket, pidfile))
}

fn ensure_private_parent(path: &Path) -> io::Result<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        DirBuilder::new().recursive(true).mode(DIR_MODE).create(parent)?;
    }
    Ok(())
}

fn remove_stale_socket(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_socket() => fs::remove_file(path),
        Ok(_) => Err(io::Error::new(
            ErrorKind::AlreadyExists,
            format!("refusing to remove non-socket path: {}", path.display()),
        )),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err),
    }
}

fn write_pidfile_safely(pf: &Path) -> io::Result<()> {
    match fs::symlink_metadata(pf) {
        Ok(meta) if meta.file_type().is_symlink() => {
            return Err(io::Error::new(
                ErrorKind::InvalidInput,
                format!("refusing to write pidfile through symlink: {}", pf.display()),
            ));
        }
        Ok(meta) if !meta.file_type().is_file() => {
            return Err(io::Error::new(
                ErrorKind::InvalidInput,
                format!("pidfile path is not a regular file: {}", pf.display()),
            ));
        }
        Ok(_) => {}
        Err(err) if err.kind() == ErrorKind::NotFound => {}
        Err(err) => return Err(err),
    }
    ensure_private_parent(pf)?;
    let parent = pf
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = parent.join(format!(".builder-proxy-pid.{}.{seq}.tmp", std::process::id()));
    let write_res = (|| -> io::Result<()> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(SOCKET_MODE)
            .open(&tmp)?;
        writeln!(file, "{}", std::process::id())?;
        file.sync_all()?;
        fs::rename(&tmp, pf)
    })();
    if write_res.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    write_res
}

fn handle_client(mut client: UnixStream, policy: Policy) {
    let (head, rest) = match read_request_head(&mut client) {
        Ok(HeadRead::Parsed { head, rest }) => (head, rest),
        Ok(HeadRead::TooLarge) => {
            let _ = send_error(
                &mut client,
                431,
                "Request Header Fields Too Large",
                "headers exceed limit\n",
            );
            return;
        }
        Ok(HeadRead::Eof) | Err(_) => return,
    };
    let parsed = match parse_request_head(&head) {
        Ok(req) => req,
        Err(ParseError::BadRequest(msg)) => {
            let _ = send_error(&mut client, 400, "Bad Request", msg);
            return;
        }
        Err(ParseError::UnsupportedVersion) => {
            let _ = send_error(&mut client, 505, "HTTP Version Not Supported", "http/1 only\n");
            return;
        }
    };
    match parsed {
        ParsedRequest::Connect { host, port } => handle_connect(client, &host, port, &rest, policy),
        ParsedRequest::Forward {
            host,
            port,
            outbound_head,
            framing,
        } => handle_http_forward(client, &host, port, &outbound_head, framing, &rest, policy),
    }
}

fn handle_connect(mut client: UnixStream, host: &str, port: u16, rest: &[u8], policy: Policy) {
    let mut upstream = match connect_upstream(host, port, policy) {
        Ok(s) => s,
        Err(err) => {
            send_connect_error(&mut client, &err);
            return;
        }
    };
    if client
        .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
        .is_err()
    {
        return;
    }
    if !rest.is_empty() && upstream.write_all(rest).is_err() {
        return;
    }
    splice_tunnel(client, upstream);
}

fn handle_http_forward(
    mut client: UnixStream,
    host: &str,
    port: u16,
    outbound_head: &str,
    framing: BodyFraming,
    rest: &[u8],
    policy: Policy,
) {
    let mut upstream = match connect_upstream(host, port, policy) {
        Ok(s) => s,
        Err(err) => {
            send_connect_error(&mut client, &err);
            return;
        }
    };
    if upstream.write_all(outbound_head.as_bytes()).is_err() {
        return;
    }
    let _ = client.set_read_timeout(Some(IO_TIMEOUT));
    let _ = client.set_write_timeout(Some(IO_TIMEOUT));

    match framing {
        BodyFraming::None => {
            // Single-request Connection: close with no body: never forward pipelined
            // bytes and avoid spawning a blocked client-reader thread.
            let _ = io::copy(&mut upstream, &mut client);
            let _ = client.shutdown(Shutdown::Write);
        }
        BodyFraming::ContentLength(len) => {
            let prefix_len = usize::try_from(len).map_or(rest.len(), |n| rest.len().min(n));
            if prefix_len > 0 && upstream.write_all(&rest[..prefix_len]).is_err() {
                return;
            }
            let remaining = len.saturating_sub(prefix_len as u64);
            if remaining == 0 {
                let _ = upstream.shutdown(Shutdown::Write);
                let _ = io::copy(&mut upstream, &mut client);
                let _ = client.shutdown(Shutdown::Write);
            } else {
                splice_http_body(client, upstream, Some(remaining));
            }
        }
        BodyFraming::Chunked => {
            if !rest.is_empty() && upstream.write_all(rest).is_err() {
                return;
            }
            splice_http_body(client, upstream, None);
        }
    }
}

fn splice_tunnel(mut client: UnixStream, mut upstream: TcpStream) {
    let _ = client.set_read_timeout(Some(IO_TIMEOUT));
    let _ = client.set_write_timeout(Some(IO_TIMEOUT));
    let (Ok(mut client_r), Ok(mut upstream_w)) = (client.try_clone(), upstream.try_clone()) else {
        return;
    };
    thread::scope(|scope| {
        scope.spawn(move || {
            let _ = io::copy(&mut client_r, &mut upstream_w);
            let _ = upstream_w.shutdown(Shutdown::Write);
        });
        let _ = io::copy(&mut upstream, &mut client);
        let _ = client.shutdown(Shutdown::Write);
    });
}

fn splice_http_body(mut client: UnixStream, mut upstream: TcpStream, limit: Option<u64>) {
    let (Ok(mut client_r), Ok(mut upstream_w)) = (client.try_clone(), upstream.try_clone()) else {
        return;
    };
    thread::scope(|scope| {
        scope.spawn(move || {
            if let Some(remaining) = limit {
                let mut limited = client_r.take(remaining);
                let _ = io::copy(&mut limited, &mut upstream_w);
            } else {
                let _ = io::copy(&mut client_r, &mut upstream_w);
            }
            let _ = upstream_w.shutdown(Shutdown::Write);
        });
        let _ = io::copy(&mut upstream, &mut client);
        let _ = client.shutdown(Shutdown::Write);
        // Unblock the scoped client_r reader immediately so single-request HTTP
        // connections never linger for IO_TIMEOUT waiting on client EOF.
        let _ = client.shutdown(Shutdown::Read);
    });
}
