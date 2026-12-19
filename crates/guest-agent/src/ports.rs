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
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;

use anclav_domain::is_reserved_port;
use anclav_guest_protocol::{read_target_port, write_connect_ack};

/// Maximum concurrent forwarded streams handled inside the guest.
pub const MAX_FORWARD_CONNS: usize = 64;
/// Read timeout waiting for the host's 2-byte target-port header.
pub const HEADER_TIMEOUT: Duration = Duration::from_secs(3);
/// Timeout when connecting to a local server on loopback (2s x 2 families < host 5s handshake).
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(2);
/// Bounded drain window after one direction reaches clean EOF before forcing `Shutdown::Both`.
const HALF_CLOSE_DRAIN_TIMEOUT: Duration = Duration::from_secs(10);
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

fn finish_direction(
    gate: &(Mutex<u8>, Condvar),
    clean_eof: bool,
    drain: Duration,
    shutdown_half: impl FnOnce(),
    shutdown_both: impl FnOnce(),
) {
    let (lock, cv) = gate;
    if !clean_eof {
        shutdown_both();
        let mut done = lock.lock().unwrap_or_else(PoisonError::into_inner);
        *done = 2;
        cv.notify_all();
        return;
    }
    shutdown_half();
    let mut done = lock.lock().unwrap_or_else(PoisonError::into_inner);
    *done = done.saturating_add(1);
    if *done >= 2 {
        cv.notify_all();
        return;
    }
    let (done, _) = cv
        .wait_timeout_while(done, drain, |d| *d < 2)
        .unwrap_or_else(PoisonError::into_inner);
    if *done < 2 {
        drop(done);
        shutdown_both();
    }
}

/// Splices `peer` and `target` bidirectionally with clean half-close propagation,
/// immediate `Shutdown::Both` on any I/O error, and a bounded drain timeout after
/// one-direction EOF so half-open peers cannot leak splice slots.
fn splice<S: PeerStream>(peer_read: S, target_read: TcpStream) {
    splice_with_drain(peer_read, target_read, HALF_CLOSE_DRAIN_TIMEOUT);
}

fn splice_with_drain<S: PeerStream>(mut peer_read: S, mut target_read: TcpStream, drain: Duration) {
    let (Ok(mut peer_write), Ok(mut target_write)) = (peer_read.clone_stream(), target_read.try_clone())
    else {
        let _ = target_read.shutdown(Shutdown::Both);
        peer_read.shutdown_both();
        return;
    };
    let gate = Arc::new((Mutex::new(0u8), Condvar::new()));
    let fwd_gate = Arc::clone(&gate);
    let Ok(forward) = std::thread::Builder::new()
        .name("ports-splice".into())
        .spawn(move || {
            let clean = io::copy(&mut peer_read, &mut target_write).is_ok();
            finish_direction(
                &fwd_gate,
                clean,
                drain,
                || {
                    let _ = target_write.shutdown(Shutdown::Write);
                },
                || {
                    peer_read.shutdown_both();
                    let _ = target_write.shutdown(Shutdown::Both);
                },
            );
        })
    else {
        peer_write.shutdown_both();
        let _ = target_read.shutdown(Shutdown::Both);
        return;
    };
    let clean = io::copy(&mut target_read, &mut peer_write).is_ok();
    finish_direction(
        &gate,
        clean,
        drain,
        || {
            peer_write.shutdown_write();
            let _ = target_read.shutdown(Shutdown::Read);
        },
        || {
            peer_write.shutdown_both();
            let _ = target_read.shutdown(Shutdown::Both);
        },
    );
    let _ = forward.join();
}

/// Starts the `vsock:7004` listener and the 1-second passive listening-port scanner.
#[cfg(target_os = "linux")]
pub fn start(writer: Arc<Mutex<vsock::VsockStream>>) -> anyhow::Result<()> {
    use std::collections::BTreeSet;
    use std::path::Path;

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

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests fail by panicking")]
mod drain_tests {
    use std::net::TcpListener;
    use std::os::unix::net::UnixStream;
    use std::time::Instant;

    use super::*;

    #[test]
    fn half_close_drain_timeout_forces_shutdown_both_for_silent_target() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let (done_tx, done_rx) = std::sync::mpsc::channel();
        let server = std::thread::spawn(move || {
            let (_sock, _) = listener.accept().unwrap();
            let _ = done_rx.recv_timeout(Duration::from_secs(2));
        });
        let target = connect_loopback(port).unwrap();
        let (host, guest) = UnixStream::pair().unwrap();
        let started = Instant::now();
        let relay = std::thread::spawn(move || {
            splice_with_drain(guest, target, Duration::from_millis(120));
        });
        host.shutdown(Shutdown::Write).unwrap();
        relay.join().unwrap();
        assert!(
            started.elapsed() < Duration::from_secs(1),
            "splice must not leak on half-close"
        );
        let _ = done_tx.send(());
        drop(host);
        let _ = server.join();
    }
}
