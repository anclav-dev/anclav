//! Debug-only read-only guest console stream over `<run_dir>/console.sock`.
//!
//! Strictly compiled only when `cfg(debug_assertions)` is enabled (gated at
//! `mod debug_console` in `main.rs`). In release builds this module does not
//! exist, no socket is bound, and zero extra threads or code paths exist.

#[path = "debug_console_io.rs"]
mod io;

use std::collections::VecDeque;
use std::io::{ErrorKind, Read, Write};
use std::net::Shutdown;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TrySendError};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use anclav_vmm_protocol::{CONSOLE_LOG, DEBUG_CONSOLE_ENV, DEBUG_CONSOLE_SOCKET, cleanup_debug_console};
use anyhow::{Context, Result};
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::io::Errno;

/// Owner-only read/write permissions for `console.sock`.
pub(crate) const PRIVATE_SOCKET_MODE: u32 = 0o600;
/// Bounded in-memory ring buffer retained for late-attaching debug clients.
pub(crate) const RING_CAPACITY_BYTES: usize = 64 * 1024;
/// Maximum simultaneous local debug console subscribers.
pub(crate) const MAX_CLIENTS: usize = 8;
/// Bounded chunk queue per client so a stalled reader can never stall the VMM.
const CLIENT_QUEUE_CHUNKS: usize = 64;
/// Write timeout per client chunk; stalled clients disconnect cleanly.
const CLIENT_WRITE_TIMEOUT: Duration = Duration::from_secs(2);
/// Idle wakeup interval in `serve_client` to detect peer hangup during quiet console periods.
const CLIENT_IDLE_POLL: Duration = Duration::from_millis(200);
/// Immediate (non-blocking) timeout for checking peer disconnect status.
const ZERO_POLL: Timespec = Timespec {
    tv_sec: 0,
    tv_nsec: 0,
};
/// Scratch buffer size for discarding unwanted input sent by a read-only debug client.
const DISCARD_BUF_BYTES: usize = 256;

/// Returns whether the debug console socket should be exposed in this debug build.
/// Enabled by default under `debug_assertions`; set `ANCLAV_DEBUG_CONSOLE=0` to disable.
pub(crate) fn is_enabled() -> bool {
    match std::env::var(DEBUG_CONSOLE_ENV) {
        Ok(v) => !matches!(
            v.trim().to_ascii_lowercase().as_str(),
            "0" | "false" | "off" | "no"
        ),
        Err(_) => true,
    }
}

#[derive(Debug, Default)]
struct HubState {
    ring: VecDeque<u8>,
    clients: Vec<(u64, SyncSender<Vec<u8>>)>,
    next_id: u64,
    closed: bool,
}

/// Non-blocking bounded ring buffer and broadcast fan-out for debug console output.
#[derive(Debug, Default)]
pub(crate) struct ConsoleHub {
    state: Mutex<HubState>,
}

impl ConsoleHub {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Appends `chunk` to the bounded ring buffer and broadcasts it non-blockingly
    /// to every connected client. Slow clients drop chunks rather than blocking.
    pub(crate) fn publish(&self, chunk: &[u8]) {
        if chunk.is_empty() {
            return;
        }
        let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if st.closed {
            return;
        }
        push_ring(&mut st.ring, chunk);
        st.clients.retain(|(_, tx)| match tx.try_send(chunk.to_vec()) {
            Ok(()) | Err(TrySendError::Full(_)) => true,
            Err(TrySendError::Disconnected(_)) => false,
        });
    }

    /// Registers a new client, returning its id, a snapshot of the ring buffer,
    /// and its live chunk receiver; returns `None` when full or closed.
    fn subscribe(&self) -> Option<(u64, Vec<u8>, Receiver<Vec<u8>>)> {
        let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if st.closed || st.clients.len() >= MAX_CLIENTS {
            return None;
        }
        let id = st.next_id;
        st.next_id = st.next_id.wrapping_add(1);
        let (tx, rx) = mpsc::sync_channel(CLIENT_QUEUE_CHUNKS);
        st.clients.push((id, tx));
        let snapshot: Vec<u8> = st.ring.iter().copied().collect();
        Some((id, snapshot, rx))
    }

    fn unsubscribe(&self, id: u64) {
        let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        st.clients.retain(|(cid, _)| *cid != id);
    }

    fn close_all(&self) {
        let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        st.closed = true;
        st.clients.clear();
    }
}

fn push_ring(ring: &mut VecDeque<u8>, chunk: &[u8]) {
    if chunk.len() >= RING_CAPACITY_BYTES {
        ring.clear();
        ring.extend(&chunk[chunk.len() - RING_CAPACITY_BYTES..]);
        return;
    }
    let overflow = ring
        .len()
        .saturating_add(chunk.len())
        .saturating_sub(RING_CAPACITY_BYTES);
    if overflow > 0 {
        ring.drain(..overflow);
    }
    ring.extend(chunk);
}

/// Tees all bytes from `reader` into both `log` (flushed) and `hub` (non-blocking).
#[cfg(test)]
pub(crate) fn tee_to_log_and_hub<R: Read, W: Write>(
    reader: &mut R,
    log: &mut W,
    hub: &ConsoleHub,
) -> std::io::Result<()> {
    let mut buf = [0_u8; io::READ_BUF_BYTES];
    loop {
        match reader.read(&mut buf) {
            Ok(0) => return Ok(()),
            Ok(n) => {
                let chunk = &buf[..n];
                log.write_all(chunk)?;
                log.flush()?;
                hub.publish(chunk);
            }
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
}

/// Active debug console listener and `console.log` tailer. Removes `console.sock` on drop.
#[derive(Debug)]
pub(crate) struct DebugConsole {
    run_dir: PathBuf,
    #[cfg(test)]
    socket_path: PathBuf,
    hub: Arc<ConsoleHub>,
    stop: Arc<AtomicBool>,
    wake_tx: Option<UnixStream>,
    accept_thread: Option<JoinHandle<()>>,
    tail_thread: Option<JoinHandle<()>>,
}

impl DebugConsole {
    /// Atomically binds `<run_dir>/console.sock` with mode `0o600` (via a `0o700`
    /// staging directory, refusing symlinks) and spawns the accept loop and
    /// `<run_dir>/console.log` tailer. Any post-bind error triggers cleanup via `Drop`.
    pub(crate) fn start(run_dir: &Path) -> Result<Self> {
        let socket_path = run_dir.join(DEBUG_CONSOLE_SOCKET);
        let listener = io::bind_private_socket(run_dir, &socket_path, PRIVATE_SOCKET_MODE)?;

        // Arm the Drop guard immediately so any error below stops already-started
        // threads and removes `console.sock`.
        let mut console = Self {
            run_dir: run_dir.to_owned(),
            #[cfg(test)]
            socket_path: socket_path.clone(),
            hub: Arc::new(ConsoleHub::new()),
            stop: Arc::new(AtomicBool::new(false)),
            wake_tx: None,
            accept_thread: None,
            tail_thread: None,
        };

        listener
            .set_nonblocking(true)
            .with_context(|| format!("set nonblocking on {}", socket_path.display()))?;
        let (wake_tx, wake_rx) = UnixStream::pair().context("create debug console wakeup pair")?;
        console.wake_tx = Some(wake_tx);

        let (accept_hub, accept_stop) = (Arc::clone(&console.hub), Arc::clone(&console.stop));
        console.accept_thread = Some(
            thread::Builder::new()
                .name("debug-console-accept".into())
                .spawn(move || accept_loop(&listener, &wake_rx, &accept_hub, &accept_stop))
                .context("spawn debug console accept thread")?,
        );

        let (tail_hub, tail_stop) = (Arc::clone(&console.hub), Arc::clone(&console.stop));
        let log_path = run_dir.join(CONSOLE_LOG);
        console.tail_thread = Some(
            thread::Builder::new()
                .name("debug-console-tail".into())
                .spawn(move || io::tail_console_log(&log_path, &tail_hub, &tail_stop))
                .context("spawn debug console tail thread")?,
        );

        Ok(console)
    }

    #[cfg(test)]
    pub(crate) fn hub(&self) -> &Arc<ConsoleHub> {
        &self.hub
    }

    #[cfg(test)]
    pub(crate) fn socket_path(&self) -> &Path {
        &self.socket_path
    }
}

impl Drop for DebugConsole {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        self.hub.close_all();
        // Dropping the write end triggers POLLHUP on wake_rx so accept_loop exits immediately.
        drop(self.wake_tx.take());
        if let Some(handle) = self.accept_thread.take() {
            let _ = handle.join();
        }
        if let Some(handle) = self.tail_thread.take() {
            let _ = handle.join();
        }
        cleanup_debug_console(&self.run_dir);
    }
}

fn accept_loop(listener: &UnixListener, wake_rx: &UnixStream, hub: &Arc<ConsoleHub>, stop: &Arc<AtomicBool>) {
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
                Ok((stream, _)) => {
                    if stop.load(Ordering::Acquire) {
                        return;
                    }
                    let Some((id, snapshot, rx)) = hub.subscribe() else {
                        let _ = stream.shutdown(Shutdown::Both);
                        continue;
                    };
                    let client_hub = Arc::clone(hub);
                    let client_stop = Arc::clone(stop);
                    if thread::Builder::new()
                        .name(format!("debug-console-client-{id}"))
                        .spawn(move || serve_client(stream, id, &snapshot, &rx, &client_hub, &client_stop))
                        .is_err()
                    {
                        hub.unsubscribe(id);
                    }
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(_) => return,
            }
        }
    }
}

fn serve_client(
    mut stream: UnixStream,
    id: u64,
    snapshot: &[u8],
    rx: &Receiver<Vec<u8>>,
    hub: &ConsoleHub,
    stop: &AtomicBool,
) {
    let _ = stream.set_write_timeout(Some(CLIENT_WRITE_TIMEOUT));

    if !snapshot.is_empty() && stream.write_all(snapshot).is_err() {
        let _ = stream.shutdown(Shutdown::Both);
        hub.unsubscribe(id);
        return;
    }
    loop {
        if stop.load(Ordering::Acquire) {
            break;
        }
        match rx.recv_timeout(CLIENT_IDLE_POLL) {
            Ok(chunk) => {
                if stop.load(Ordering::Acquire) || stream.write_all(&chunk).is_err() {
                    break;
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                if peer_disconnected(&mut stream) {
                    break;
                }
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    let _ = stream.shutdown(Shutdown::Both);
    hub.unsubscribe(id);
}

/// Non-blockingly checks whether the peer closed its end of the read-only stream,
/// discarding any bytes a debug client attempts to send.
fn peer_disconnected(stream: &mut UnixStream) -> bool {
    let mut fds = [PollFd::new(&*stream, PollFlags::IN)];
    match poll(&mut fds, Some(&ZERO_POLL)) {
        Ok(0) | Err(Errno::INTR) => return false,
        Ok(_) => {}
        Err(_) => return true,
    }
    let revents = fds[0].revents();
    if revents.intersects(PollFlags::HUP | PollFlags::ERR | PollFlags::NVAL) {
        return true;
    }
    if revents.contains(PollFlags::IN) {
        if stream.set_nonblocking(true).is_err() {
            return true;
        }
        let mut discard = [0_u8; DISCARD_BUF_BYTES];
        let disconnected = match stream.read(&mut discard) {
            Ok(0) => true,
            Ok(_) => false,
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => false,
            Err(_) => true,
        };
        let _ = stream.set_nonblocking(false);
        return disconnected;
    }
    false
}

#[cfg(test)]
#[path = "debug_console_tests.rs"]
mod tests;
