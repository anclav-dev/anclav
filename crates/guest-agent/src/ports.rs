//! One-way host port bridge on the guest side (ADR 0023):
//!
//! - A lightweight background thread scans `/proc/net/tcp{,6}` every second
//!   and emits [`GuestMessage::Ports`] over the existing control stream only
//!   when the sorted list changes.
//! - A host-initiated `vsock` listener on [`PORT_FORWARD_PORT`] accepts one
//!   stream per host TCP connection, reads the 2-byte big-endian target port,
//!   connects to loopback inside the guest, writes a 1-byte connect ack, and
//!   splices raw TCP bidirectionally with clean half-close propagation.

use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, Ipv6Addr, Shutdown, SocketAddr, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use anclav_domain::is_reserved_port;
use anclav_guest_protocol::{read_target_port, write_connect_ack};

/// Maximum concurrent forwarded streams handled inside the guest.
pub const MAX_FORWARD_CONNS: usize = 64;
/// Read timeout waiting for the host's 2-byte target-port header.
pub const HEADER_TIMEOUT: Duration = Duration::from_secs(3);
/// Timeout when connecting to a local server on loopback (2s x 2 families < host 5s handshake).
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(2);
/// Interval between passive `/proc/net/tcp{,6}` scans.
#[cfg(target_os = "linux")]
const SCAN_INTERVAL: Duration = Duration::from_secs(1);

/// Stream abstraction so the forwarding handshake and splice logic are tested
/// identically on macOS (`UnixStream`) and Linux (`VsockStream`).
pub(crate) trait PeerStream: Read + Write + Send + Sized + 'static {
    fn clone_stream(&self) -> io::Result<Self>;
    fn shutdown_write(&self);
    fn shutdown_both(&self);
    fn set_header_timeout(&self, timeout: Option<Duration>);
}

#[cfg(target_os = "linux")]
impl PeerStream for vsock::VsockStream {
    fn clone_stream(&self) -> io::Result<Self> {
        self.try_clone()
    }

    fn shutdown_write(&self) {
        let _ = self.shutdown(Shutdown::Write);
    }

    fn shutdown_both(&self) {
        let _ = self.shutdown(Shutdown::Both);
    }

    fn set_header_timeout(&self, timeout: Option<Duration>) {
        let _ = self.set_read_timeout(timeout);
        let _ = self.set_write_timeout(timeout);
    }
}

/// RAII concurrency slot released automatically when a forwarded stream ends.
pub(crate) struct ConnGuard {
    counter: Arc<AtomicUsize>,
}

impl ConnGuard {
    pub(crate) fn acquire(counter: &Arc<AtomicUsize>, max: usize) -> Option<Self> {
        counter
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| {
                (n < max).then_some(n + 1)
            })
            .ok()
            .map(|_| Self {
                counter: Arc::clone(counter),
            })
    }
}

impl Drop for ConnGuard {
    fn drop(&mut self) {
        self.counter.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Connects to `127.0.0.1:<port>` first, falling back to `[::1]:<port>` for IPv6-only servers.
pub(crate) fn connect_loopback(port: u16) -> io::Result<TcpStream> {
    let v4 = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    match TcpStream::connect_timeout(&v4, CONNECT_TIMEOUT) {
        Ok(stream) => {
            let _ = stream.set_nodelay(true);
            Ok(stream)
        }
        Err(first_err) => {
            let v6 = SocketAddr::from((Ipv6Addr::LOCALHOST, port));
            match TcpStream::connect_timeout(&v6, CONNECT_TIMEOUT) {
                Ok(stream) => {
                    let _ = stream.set_nodelay(true);
                    Ok(stream)
                }
                Err(_) => Err(first_err),
            }
        }
    }
}

/// Handles one host-initiated port-forward stream end-to-end.
pub(crate) fn serve_one_stream<S: PeerStream>(
    mut peer: S,
    allowed: impl Fn(u16) -> bool,
    connect: impl Fn(u16) -> io::Result<TcpStream>,
) {
    peer.set_header_timeout(Some(HEADER_TIMEOUT));
    let Ok(target_port) = read_target_port(&mut peer) else {
        return;
    };
    if is_reserved_port(target_port) || !allowed(target_port) {
        let _ = write_connect_ack(&mut peer, false);
        return;
    }
    let Ok(target) = connect(target_port) else {
        let _ = write_connect_ack(&mut peer, false);
        return;
    };
    if write_connect_ack(&mut peer, true).is_err() {
        return;
    }
    // Clear timeouts before splicing long-lived HTTP/WebSocket/gRPC connections.
    peer.set_header_timeout(None);
    splice(peer, target);
}

/// Splices `peer` and `target` bidirectionally with clean half-close propagation
/// and full `Shutdown::Both` cleanup on disconnect errors so half-open guest servers
/// cannot leak splice slots.
fn splice<S: PeerStream>(mut peer_read: S, mut target_read: TcpStream) {
    let (Ok(mut peer_write), Ok(mut target_write)) = (peer_read.clone_stream(), target_read.try_clone())
    else {
        let _ = target_read.shutdown(Shutdown::Both);
        peer_read.shutdown_both();
        return;
    };
    let Ok(forward) = std::thread::Builder::new()
        .name("ports-splice".into())
        .spawn(move || {
            let mode = match io::copy(&mut peer_read, &mut target_write) {
                Ok(_) => Shutdown::Write,
                Err(_) => Shutdown::Both,
            };
            let _ = target_write.shutdown(mode);
        })
    else {
        peer_write.shutdown_both();
        let _ = target_read.shutdown(Shutdown::Both);
        return;
    };
    if io::copy(&mut target_read, &mut peer_write).is_ok() {
        peer_write.shutdown_write();
        let _ = target_read.shutdown(Shutdown::Read);
    } else {
        peer_write.shutdown_both();
        let _ = target_read.shutdown(Shutdown::Both);
    }
    let _ = forward.join();
}

/// Starts the `vsock:7004` listener and the 1-second passive listening-port scanner.
#[cfg(target_os = "linux")]
pub fn start(writer: Arc<std::sync::Mutex<vsock::VsockStream>>) -> anyhow::Result<()> {
    use std::collections::BTreeSet;
    use std::path::Path;
    use std::sync::{Mutex, PoisonError};

    use anclav_guest_protocol::{GuestMessage, GuestPort, PORT_FORWARD_PORT, send};
    use anyhow::Context;
    use vsock::{VMADDR_CID_ANY, VsockListener};

    use crate::ports_scan::{PortScanner, ports_now};

    let detected: Arc<Mutex<BTreeSet<u16>>> = Arc::new(Mutex::new(BTreeSet::new()));
    let listener = VsockListener::bind_with_cid_port(VMADDR_CID_ANY, PORT_FORWARD_PORT)
        .context("listen for port forwards")?;

    let scanner_detected = Arc::clone(&detected);
    std::thread::Builder::new()
        .name("ports-scan".into())
        .spawn(move || {
            let proc_root = Path::new("/proc");
            let mut last: Vec<GuestPort> = Vec::new();
            let mut scanner = PortScanner::default();
            loop {
                let current = scanner.scan(proc_root);
                {
                    let mut set = scanner_detected.lock().unwrap_or_else(PoisonError::into_inner);
                    set.clear();
                    set.extend(current.iter().map(|p| p.port));
                }
                if current != last {
                    let mut w = writer.lock().unwrap_or_else(PoisonError::into_inner);
                    if send(
                        &mut *w,
                        &GuestMessage::Ports {
                            ports: current.clone(),
                        },
                    )
                    .is_err()
                    {
                        return;
                    }
                    last = current;
                }
                std::thread::sleep(SCAN_INTERVAL);
            }
        })
        .context("spawn port scanner")?;

    let active = Arc::new(AtomicUsize::new(0));
    std::thread::Builder::new()
        .name("ports-fwd".into())
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                let Some(guard) = ConnGuard::acquire(&active, MAX_FORWARD_CONNS) else {
                    continue;
                };
                let allowed_set = Arc::clone(&detected);
                let _ = std::thread::Builder::new()
                    .name("ports-conn".into())
                    .spawn(move || {
                        let _guard = guard;
                        serve_one_stream(
                            stream,
                            |port| {
                                let known = allowed_set
                                    .lock()
                                    .unwrap_or_else(PoisonError::into_inner)
                                    .contains(&port);
                                if known {
                                    return true;
                                }
                                // Fast rescan on miss so connections right after server start succeed.
                                let fresh = ports_now(Path::new("/proc"));
                                let mut set = allowed_set.lock().unwrap_or_else(PoisonError::into_inner);
                                set.clear();
                                set.extend(fresh.iter().map(|p| p.port));
                                set.contains(&port)
                            },
                            connect_loopback,
                        );
                    });
            }
        })
        .context("spawn port listener")?;

    Ok(())
}

#[cfg(test)]
#[path = "ports_tests.rs"]
mod tests;
