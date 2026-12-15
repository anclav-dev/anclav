//! Non-blocking accept loop, wakeup pipe polling, live connection tracking,
//! and bidirectional TCP/Unix splicing for the host port bridge (ADR 0023).

use std::collections::BTreeMap;
use std::io::{ErrorKind, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use anclav_guest_protocol::{read_connect_ack, write_target_port};
use rustix::event::{PollFd, PollFlags, poll};
use rustix::io::Errno;

/// Maximum concurrent forwarded TCP connections per VM.
pub const MAX_FORWARD_CONNS: usize = 64;
/// Timeout for the `ports.sock` target-port handshake.
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(5);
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
    let client_tx = Arc::clone(&client);
    let upstream_tx = Arc::clone(&upstream);
    let live_tx = Arc::clone(live_conns);
    let Ok(to_guest) = std::thread::Builder::new()
        .name(format!("port-fwd-tx-{guest_port}"))
        .spawn(move || {
            let mut src: &TcpStream = &client_tx;
            let mut dst: &UnixStream = &upstream_tx;
            copy_counted(&mut src, &mut dst, &live_tx);
            let _ = upstream_tx.shutdown(Shutdown::Write);
        })
    else {
        let _ = client.shutdown(Shutdown::Both);
        let _ = upstream.shutdown(Shutdown::Both);
        return;
    };
    let mut src: &UnixStream = &upstream;
    let mut dst: &TcpStream = &client;
    copy_counted(&mut src, &mut dst, live_conns);
    let _ = client.shutdown(Shutdown::Write);
    let _ = to_guest.join();
}

fn copy_counted(src: &mut impl Read, dst: &mut impl Write, live_conns: &LiveConns) {
    let mut buf = [0u8; SPLICE_BUF_SIZE];
    loop {
        match src.read(&mut buf) {
            Ok(0) => return,
            Ok(n) => {
                if dst.write_all(&buf[..n]).is_err() {
                    return;
                }
                live_conns.count_bytes(n);
            }
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(_) => return,
        }
    }
}
