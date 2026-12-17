//! One guest connection carried through the exit: a task that owns the exit's stream,
//! and the stack's half, which moves bytes between that task and the guest's socket.
//! Bounded channels in both directions pass back-pressure along: a slow exit fills
//! the guest's TCP window, a slow guest stops reads from the exit.
//!
//! The stack's half owns the task: when the connection ends the task is cancelled,
//! and when the guest reset it (or it died) the exit's socket is reset too, so no
//! connection lives on upstream after the guest is done with it.
//!
//! With a block list, the guest's first bytes are held until they say which name
//! they ask for (a TLS server name, an HTTP `Host`, see `sniff`): a blocked one ends
//! the connection before any of them leaves.

use std::os::fd::OwnedFd;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use smoltcp::socket::tcp;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::{Notify, mpsc};
use tokio::task::AbortHandle;

use crate::block::Blocklist;
use crate::entry::EntryRuntime;
use crate::exit::{Exit, Target, Upstream};
use crate::local;
use crate::sniff::{self, PEEK_MAX, Peek};
use crate::why::{Hop, Why};

/// Largest piece moved at once, and how many may wait in each direction: with the
/// socket buffers, about 0.5 MiB per connection at most.
const CHUNK: usize = 32 * 1024;
const QUEUED_CHUNKS: usize = 4;
/// Opening a connection through a slow proxy may take a while; past this the guest
/// gets a reset rather than waiting for its own timeout.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
/// After the exit connected, the guest has this long to finish its handshake.
pub const HANDSHAKE_DEADLINE: Duration = Duration::from_secs(10);
/// A connection that moved no byte either way for this long is closed: RFC 5382's
/// least for a NAT (2 h 4 min), so a quiet SSH session or database link survives.
pub const IDLE_TIMEOUT: Duration = Duration::from_secs(2 * 60 * 60 + 4 * 60);
/// After an orderly close the task may still be writing the guest's last bytes to
/// a slow exit; past this it is cancelled.
const DRAIN_DEADLINE: Duration = Duration::from_secs(60);

/// What the exit task tells the stack once the connection is (not) made.
#[derive(Debug)]
pub enum Opened {
    /// With a handle of the exit's TCP socket, to reset it later if need be.
    Connected(Option<OwnedFd>),
    /// `exit_down`: the exit itself failed, not only this destination.
    /// `reason`: the log's English, with the system's words.
    Failed {
        why: Why,
        reason: String,
        exit_down: bool,
        hop: Option<Hop>,
    },
}

/// How a connection stands after a pump.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fate {
    Alive,
    /// Both sides closed in order.
    Closed,
    /// Reset by the guest, abandoned in its handshake, idle too long, or failed.
    Reset,
}

/// The stack's half of a connection.
#[derive(Debug)]
pub struct Conn {
    pub id: u64,
    task: AbortHandle,
    socket: Option<OwnedFd>,
    to_exit: Option<mpsc::Sender<Vec<u8>>>,
    from_exit: mpsc::Receiver<Vec<u8>>,
    /// A chunk from the exit the guest's socket had no room for yet.
    pending: Vec<u8>,
    pending_at: usize,
    exit_done: bool,
    failed: Arc<AtomicBool>,
    connected_at: Instant,
    active_at: Instant,
    pub sent: u64,
    pub received: u64,
    /// While the first bytes are looked at: the list, and what the guest sent so far.
    peek: Option<(Arc<Blocklist>, Vec<u8>)>,
    /// The first bytes once looked at, still to go to the exit.
    held: Vec<u8>,
    /// The blocked name the first bytes asked for, and why.
    pub refused: Option<(String, Why)>,
}

/// Where a connection is opened: through the exit, or to a local route's server.
#[derive(Debug, Clone)]
pub enum Via {
    Exit(Arc<Exit>, Arc<EntryRuntime>, crate::guard::Guard),
    Local(std::net::SocketAddr),
}

/// Starts connecting to `target` by `via`; `opened` hears the outcome, `wake` is notified
/// whenever the stack has data or room to act on.
pub fn open(
    id: u64,
    via: Via,
    target: Target,
    opened: impl FnOnce(Opened) + Send + 'static,
    wake: Arc<Notify>,
    blocked: Option<Arc<Blocklist>>,
    watch: Option<crate::intercept::Watch>,
) -> Conn {
    let (to_exit, guest_rx) = mpsc::channel(QUEUED_CHUNKS);
    let (exit_tx, from_exit) = mpsc::channel(QUEUED_CHUNKS);
    let failed = Arc::new(AtomicBool::new(false));
    let task_failed = Arc::clone(&failed);
    let task = tokio::spawn(async move {
        let connect_timeout = match &via {
            Via::Exit(exit, ..) if matches!(exit.as_ref(), Exit::Tor(_)) => {
                crate::tor::TOR_BOOTSTRAP_TIMEOUT + crate::tor::TOR_CONNECT_TIMEOUT
            }
            _ => CONNECT_TIMEOUT,
        };
        let connecting = async {
            match &via {
                Via::Exit(exit, entry, guard) => exit.connect_guarded(entry, guard, &target).await,
                Via::Local(to) => local::connect(*to).await,
            }
        };
        let up = match tokio::time::timeout(connect_timeout, connecting).await {
            Ok(Ok(up)) => up,
            Ok(Err(e)) => {
                return opened(Opened::Failed {
                    why: e.why(),
                    reason: e.to_string(),
                    exit_down: e.exit_down(),
                    hop: e.hop(),
                });
            }
            Err(_) => {
                return opened(Opened::Failed {
                    why: Why::TimedOut,
                    reason: Why::TimedOut.to_string(),
                    exit_down: false,
                    hop: None,
                });
            }
        };
        let Upstream { io, socket } = up;
        opened(Opened::Connected(socket));
        match watch {
            Some(w) => crate::intercept::carry(io, guest_rx, exit_tx, &wake, &task_failed, w).await,
            None => relay(io, guest_rx, exit_tx, &wake, &task_failed).await,
        }
        wake.notify_one();
    });
    let now = Instant::now();
    Conn {
        id,
        task: task.abort_handle(),
        socket: None,
        to_exit: Some(to_exit),
        from_exit,
        pending: Vec::new(),
        pending_at: 0,
        exit_done: false,
        failed,
        connected_at: now,
        active_at: now,
        sent: 0,
        received: 0,
        peek: blocked.map(|b| (b, Vec::new())),
        held: Vec::new(),
        refused: None,
    }
}

/// Copies both ways until both sides are done. A failure on either side is marked
/// in `failed` before the channels close, so the stack resets the guest's connection
/// instead of closing it as if all had arrived.
async fn relay(
    up: Box<dyn crate::exit::Stream>,
    mut from_guest: mpsc::Receiver<Vec<u8>>,
    to_guest: mpsc::Sender<Vec<u8>>,
    wake: &Notify,
    failed: &AtomicBool,
) {
    let (mut rd, mut wr) = tokio::io::split(up);
    let mark = |r: std::io::Result<()>| {
        if r.is_err() {
            failed.store(true, Ordering::Release);
        }
        r
    };
    let upload = async {
        let r = async {
            while let Some(chunk) = from_guest.recv().await {
                wr.write_all(&chunk).await?;
                // Buffered exits (e.g. Arti's Tor DataStream) hold written bytes
                // in cell buffers until explicitly flushed.
                wr.flush().await?;
                wake.notify_one();
            }
            // The guest closed its side: pass the half-close on.
            wr.shutdown().await
        };
        mark(r.await)
    };
    let download = async move {
        let mut buf = vec![0u8; CHUNK];
        let r = async {
            loop {
                let n = rd.read(&mut buf).await?;
                if n == 0 || to_guest.send(buf[..n].to_vec()).await.is_err() {
                    return Ok(());
                }
                wake.notify_one();
            }
        };
        // `to_guest` drops after this, which the stack reads as the exit's end.
        mark(r.await)
    };
    let _ = tokio::try_join!(upload, download);
}

impl Conn {
    /// The exit connected: from now on the guest's handshake has a deadline.
    pub fn connected(&mut self, socket: Option<OwnedFd>, now: Instant) {
        self.socket = socket;
        self.connected_at = now;
        self.active_at = now;
    }

    /// Moves what can move, and says whether the connection is over.
    pub fn pump(&mut self, sock: &mut tcp::Socket<'_>, now: Instant) -> Fate {
        use tcp::State;
        match sock.state() {
            // The SYN was handed to this socket at once, so `Listen` means the guest
            // reset the connection during its handshake.
            State::Listen => return Fate::Reset,
            State::SynReceived | State::SynSent => {
                let late = now.duration_since(self.connected_at) > HANDSHAKE_DEADLINE;
                return if late { Fate::Reset } else { Fate::Alive };
            }
            _ => {}
        }
        if !self.look(sock) {
            sock.abort();
            return Fate::Reset;
        }
        // Also after the guest's FIN: what came with it still goes to the exit.
        let moved = self.sent + self.received;
        self.guest_to_exit(sock);
        self.exit_to_guest(sock);
        if self.sent + self.received != moved {
            self.active_at = now;
        } else if now.duration_since(self.active_at) > IDLE_TIMEOUT {
            sock.abort();
            return Fate::Reset;
        }
        match sock.state() {
            // TIME-WAIT follows only an orderly close of both sides; it is over once
            // everything the guest sent is on its way.
            State::TimeWait if sock.recv_queue() == 0 => Fate::Closed,
            State::Closed => self.ended(),
            _ => Fate::Alive,
        }
    }

    /// An orderly end has both halves closed; anything else was a reset.
    fn ended(&self) -> Fate {
        if self.to_exit.is_none() && self.exit_done && !self.failed.load(Ordering::Acquire) {
            Fate::Closed
        } else {
            Fate::Reset
        }
    }

    /// Lets go of the exit's side. After an orderly close the task gets a minute to
    /// finish writing the guest's last bytes; after a reset it is cancelled and the
    /// exit's socket sends a reset rather than an orderly close.
    pub fn end(self, fate: Fate) {
        if fate == Fate::Reset {
            if let Some(fd) = &self.socket {
                let _ = socket2::SockRef::from(fd).set_linger(Some(Duration::ZERO));
            }
            self.task.abort();
            return;
        }
        let task = self.task;
        tokio::spawn(async move {
            tokio::time::sleep(DRAIN_DEADLINE).await;
            task.abort();
        });
    }

    /// Takes the guest's first bytes until they name a host or cannot; false when
    /// that host is blocked (the reason is kept in `refused`).
    fn look(&mut self, sock: &mut tcp::Socket<'_>) -> bool {
        let Some((list, buf)) = &mut self.peek else {
            return true;
        };
        while sock.can_recv() && buf.len() < PEEK_MAX {
            let room = PEEK_MAX - buf.len();
            let _ = sock.recv(|b| {
                let n = b.len().min(room);
                buf.extend_from_slice(&b[..n]);
                (n, ())
            });
        }
        let name = match sniff::first_name(buf) {
            Peek::More if buf.len() < PEEK_MAX && sock.may_recv() => return true,
            Peek::Name(name) => Some(name),
            Peek::More | Peek::None => None,
        };
        if let Some(name) = name
            && let Some(why) = list.check(&name)
        {
            self.refused = Some((name, why.clone()));
            return false;
        }
        if let Some((_, buf)) = self.peek.take() {
            self.held = buf;
        }
        true
    }

    fn guest_to_exit(&mut self, sock: &mut tcp::Socket<'_>) {
        if self.peek.is_some() {
            return;
        }
        if !self.held.is_empty() {
            let Some(Ok(permit)) = self.to_exit.as_ref().map(mpsc::Sender::try_reserve) else {
                return;
            };
            let first = std::mem::take(&mut self.held);
            self.sent += first.len() as u64;
            permit.send(first);
        }
        while sock.can_recv() {
            let Some(tx) = &self.to_exit else { break };
            let Ok(permit) = tx.try_reserve() else {
                // Full (the exit is slower) or gone (it failed): either way, wait.
                break;
            };
            let chunk = sock.recv(|b| {
                let n = b.len().min(CHUNK);
                (n, b[..n].to_vec())
            });
            match chunk {
                Ok(c) => {
                    self.sent += c.len() as u64;
                    permit.send(c);
                }
                Err(_) => break,
            }
        }
        if !sock.may_recv() && sock.recv_queue() == 0 {
            self.to_exit = None;
        }
    }

    fn exit_to_guest(&mut self, sock: &mut tcp::Socket<'_>) {
        while !self.exit_done {
            if self.pending_at < self.pending.len() {
                let Ok(n) = sock.send_slice(&self.pending[self.pending_at..]) else {
                    break;
                };
                self.pending_at += n;
                self.received += n as u64;
                if self.pending_at < self.pending.len() {
                    break;
                }
            }
            match self.from_exit.try_recv() {
                Ok(chunk) => {
                    self.pending = chunk;
                    self.pending_at = 0;
                }
                Err(mpsc::error::TryRecvError::Empty) => break,
                Err(mpsc::error::TryRecvError::Disconnected) => {
                    self.exit_done = true;
                    if self.failed.load(Ordering::Acquire) {
                        sock.abort();
                    } else {
                        sock.close();
                    }
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "conn_tests.rs"]
mod tests;
