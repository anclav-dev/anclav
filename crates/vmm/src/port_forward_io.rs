//! Non-blocking accept loop, wakeup pipe polling, live connection tracking,
//! and bidirectional TCP/Unix splicing for the host port bridge (ADR 0023).

use std::collections::BTreeMap;
use std::io::{ErrorKind, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;

use anclav_guest_protocol::{read_connect_ack, write_target_port};
use rustix::event::{PollFd, PollFlags, poll};
use rustix::io::Errno;

/// Maximum concurrent forwarded TCP connections per VM.
pub const MAX_FORWARD_CONNS: usize = 64;
/// Timeout for the `ports.sock` target-port handshake.
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(5);
/// Bounded drain window after one direction reaches clean EOF before forcing `Shutdown::Both`.
const HALF_CLOSE_DRAIN_TIMEOUT: Duration = Duration::from_secs(10);
const SPLICE_BUF_SIZE: usize = 8 * 1024;

#[derive(Debug, Default)]
struct LiveConnState {
    closed: bool,
    next_id: u64,
    conns: BTreeMap<u64, (Arc<TcpStream>, Arc<UnixStream>)>,
}

/// Active spliced streams belonging to one [`crate::port_forward::ActiveForward`].
/// Shutting this down terminates in-flight keep-alive / WebSocket connections immediately.
#[derive(Debug)]
pub(crate) struct LiveConns {
    inner: Mutex<LiveConnState>,
    live_bytes: Arc<AtomicU64>,
}

pub(crate) struct LiveConnGuard {
    table: Arc<LiveConns>,
    id: u64,
}

impl Drop for LiveConnGuard {
    fn drop(&mut self) {
        let mut st = self.table.inner.lock().unwrap_or_else(PoisonError::into_inner);
        st.conns.remove(&self.id);
    }
}

impl LiveConns {
    pub(crate) fn new(live_bytes: Arc<AtomicU64>) -> Self {
        Self {
            inner: Mutex::new(LiveConnState::default()),
            live_bytes,
        }
    }

    fn count_bytes(&self, bytes: usize) {
        let count = u64::try_from(bytes).unwrap_or(u64::MAX);
        self.live_bytes.fetch_add(count, Ordering::Relaxed);
    }

    fn register(
        self: &Arc<Self>,
        client: &Arc<TcpStream>,
        upstream: &Arc<UnixStream>,
    ) -> Option<LiveConnGuard> {
        let mut st = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        if st.closed {
            drop(st);
            let _ = client.shutdown(Shutdown::Both);
            let _ = upstream.shutdown(Shutdown::Both);
            return None;
        }
        let id = st.next_id;
        st.next_id = st.next_id.wrapping_add(1);
        st.conns.insert(id, (Arc::clone(client), Arc::clone(upstream)));
        Some(LiveConnGuard {
            table: Arc::clone(self),
            id,
        })
    }

    /// Marks the forward closed and shuts down every live client and upstream socket.
    pub(crate) fn shutdown_all(&self) {
        let active: Vec<(Arc<TcpStream>, Arc<UnixStream>)> = {
            let mut st = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
            st.closed = true;
            std::mem::take(&mut st.conns).into_values().collect()
        };
        for (client, upstream) in active {
            let _ = client.shutdown(Shutdown::Both);
            let _ = upstream.shutdown(Shutdown::Both);
        }
    }
}

struct ConnGuard {
    counter: Arc<AtomicUsize>,
}

impl ConnGuard {
    fn acquire(counter: &Arc<AtomicUsize>) -> Option<Self> {
        counter
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| {
                (n < MAX_FORWARD_CONNS).then_some(n + 1)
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

/// Polls a nonblocking `TcpListener` alongside a wakeup Unix socket until `stop`
/// is signalled, eliminating any blocking loopback self-connect on teardown.
pub(crate) fn accept_loop(
    listener: &TcpListener,
    wake_rx: &UnixStream,
    stop: &AtomicBool,
    ports_socket: &Path,
    guest_port: u16,
    active: &Arc<AtomicUsize>,
    live_conns: &Arc<LiveConns>,
) {
    loop {
        if stop.load(Ordering::Acquire) {
            break;
        }
        let mut fds = [
            PollFd::new(listener, PollFlags::IN),
            PollFd::new(wake_rx, PollFlags::IN),
        ];
        match poll(&mut fds, None) {
            Ok(_) => {}
            Err(Errno::INTR) => continue,
            Err(_) => break,
        }
        if stop.load(Ordering::Acquire) || !fds[1].revents().is_empty() {
            break;
        }
        if !fds[0].revents().contains(PollFlags::IN) {
            continue;
        }
        loop {
            match listener.accept() {
                Ok((client, _)) => {
                    if stop.load(Ordering::Acquire) {
                        return;
                    }
                    let Some(guard) = ConnGuard::acquire(active) else {
                        continue;
                    };
                    let sock_path = ports_socket.to_path_buf();
                    let live = Arc::clone(live_conns);
                    let _ = std::thread::Builder::new()
                        .name(format!("port-fwd-conn-{guest_port}"))
                        .spawn(move || {
                            let _guard = guard;
                            handle_client(client, &sock_path, guest_port, &live);
                        });
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(_) => return,
            }
        }
    }
}

fn handle_client(client: TcpStream, ports_socket: &Path, guest_port: u16, live_conns: &Arc<LiveConns>) {
    let _ = client.set_nonblocking(false);
    let Ok(mut upstream) = UnixStream::connect(ports_socket) else {
        return;
    };
    let _ = upstream.set_read_timeout(Some(HANDSHAKE_TIMEOUT));
    let _ = upstream.set_write_timeout(Some(HANDSHAKE_TIMEOUT));
    if write_target_port(&mut upstream, guest_port).is_err() {
        return;
    }
    let Ok(true) = read_connect_ack(&mut upstream) else {
        return;
    };
    let _ = upstream.set_read_timeout(None);
    let _ = upstream.set_write_timeout(None);
    let _ = client.set_nodelay(true);

    // Share one FD per endpoint via `Arc` (2 FDs/conn instead of 6 via `try_clone`).
    let client = Arc::new(client);
    let upstream = Arc::new(upstream);
    let Some(_live_guard) = live_conns.register(&client, &upstream) else {
        return;
    };
    splice_streams(
        &client,
        &upstream,
        guest_port,
        live_conns,
        HALF_CLOSE_DRAIN_TIMEOUT,
    );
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

fn splice_streams(
    client: &Arc<TcpStream>,
    upstream: &Arc<UnixStream>,
    guest_port: u16,
    live_conns: &Arc<LiveConns>,
    drain: Duration,
) {
    let gate = Arc::new((Mutex::new(0u8), Condvar::new()));
    let client_tx = Arc::clone(client);
    let upstream_tx = Arc::clone(upstream);
    let live_tx = Arc::clone(live_conns);
    let gate_tx = Arc::clone(&gate);
    let Ok(to_guest) = std::thread::Builder::new()
        .name(format!("port-fwd-tx-{guest_port}"))
        .spawn(move || {
            let mut src: &TcpStream = &client_tx;
            let mut dst: &UnixStream = &upstream_tx;
            let clean = copy_counted(&mut src, &mut dst, &live_tx);
            finish_direction(
                &gate_tx,
                clean,
                drain,
                || {
                    let _ = upstream_tx.shutdown(Shutdown::Write);
                },
                || {
                    let _ = client_tx.shutdown(Shutdown::Both);
                    let _ = upstream_tx.shutdown(Shutdown::Both);
                },
            );
        })
    else {
        let _ = client.shutdown(Shutdown::Both);
        let _ = upstream.shutdown(Shutdown::Both);
        return;
    };
    let mut src: &UnixStream = upstream;
    let mut dst: &TcpStream = client;
    let clean = copy_counted(&mut src, &mut dst, live_conns);
    finish_direction(
        &gate,
        clean,
        drain,
        || {
            let _ = client.shutdown(Shutdown::Write);
        },
        || {
            let _ = client.shutdown(Shutdown::Both);
            let _ = upstream.shutdown(Shutdown::Both);
        },
    );
    let _ = to_guest.join();
}

/// Copies until clean EOF (`true`) or any I/O error (`false`).
fn copy_counted(src: &mut impl Read, dst: &mut impl Write, live_conns: &LiveConns) -> bool {
    let mut buf = [0u8; SPLICE_BUF_SIZE];
    loop {
        match src.read(&mut buf) {
            Ok(0) => return true,
            Ok(n) => {
                if dst.write_all(&buf[..n]).is_err() {
                    return false;
                }
                live_conns.count_bytes(n);
            }
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(_) => return false,
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests fail by panicking")]
mod tests {
    use std::net::Ipv4Addr;
    use std::time::Instant;

    use super::*;

    #[test]
    fn half_close_drain_timeout_forces_shutdown_both_without_leaking_slot() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        let peer = TcpStream::connect(addr).unwrap();
        let (server_end, _) = listener.accept().unwrap();
        let (up_a, _up_b) = UnixStream::pair().unwrap();

        let live = Arc::new(LiveConns::new(Arc::new(AtomicU64::new(0))));
        let client = Arc::new(server_end);
        let upstream = Arc::new(up_a);
        let started = Instant::now();
        let relay = std::thread::spawn(move || {
            splice_streams(&client, &upstream, 3000, &live, Duration::from_millis(120));
        });
        // Client half-closes write side while upstream never replies or closes.
        peer.shutdown(Shutdown::Write).unwrap();
        relay.join().unwrap();
        assert!(started.elapsed() < Duration::from_secs(1));
    }
}
