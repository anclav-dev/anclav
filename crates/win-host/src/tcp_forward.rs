//! Bounded `127.0.0.1:0` TCP loopback forwarder over [`anclav_win_bridge::BridgeClient`].
//!
//! - Caps concurrent active sessions with [`MAX_FORWARD_CONNS`].
//! - Broadcasts level-triggered shutdown via [`watch`] so `close()` / `Drop` immediately
//!   terminates both the listener and every active forwarded TCP session.
//! - Uses split read/write tasks with `shutdown()` on half-close so responses are
//!   never truncated and slow writes never deadlock draining the bridge stream.

use std::future::Future;
use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use anclav_win_bridge::{
    BridgeClient, BridgeStream, BridgeStreamRead, BridgeStreamWrite, StreamKind,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::tcp::OwnedWriteHalf;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Semaphore, watch};
use tokio::task::JoinHandle;

const MAX_FORWARD_CONNS: usize = 64;
const TCP_READ_CHUNK: usize = 64 * 1024;
const DRAIN_TIMEOUT: Duration = Duration::from_secs(3);
const HALF_CLOSE_IDLE_TIMEOUT: Duration = Duration::from_secs(60);
const ACCEPT_ERR_BACKOFF: Duration = Duration::from_millis(50);

struct AbortOnDrop<T>(JoinHandle<T>);
impl<T> AbortOnDrop<T> {
    fn abort(&self) { self.0.abort(); }
}
impl<T> Drop for AbortOnDrop<T> {
    fn drop(&mut self) { self.0.abort(); }
}

/// Cancellation handle for a forwarded `127.0.0.1:<port>` TCP listener and all its active sessions.
#[derive(Debug)]
pub struct LoopbackForwardHandle {
    port: u16,
    cancel_tx: watch::Sender<bool>,
    task: JoinHandle<()>,
}

impl LoopbackForwardHandle {
    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn is_finished(&self) -> bool {
        self.task.is_finished()
    }

    pub fn close(self) {
        let _ = self.cancel_tx.send(true);
        self.task.abort();
    }
}

impl Drop for LoopbackForwardHandle {
    fn drop(&mut self) {
        let _ = self.cancel_tx.send(true);
        self.task.abort();
    }
}

async fn wait_cancelled(rx: &mut watch::Receiver<bool>) {
    while !*rx.borrow_and_update() && rx.changed().await.is_ok() {}
}

/// Binds `127.0.0.1:0` and forwards each accepted TCP connection to a fresh
/// multiplexed [`BridgeStream`] of `kind`.
pub async fn start_loopback_forward(
    client: Arc<BridgeClient>,
    kind: StreamKind,
) -> io::Result<LoopbackForwardHandle> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let port = listener.local_addr()?.port();
    let (cancel_tx, mut cancel_accept) = watch::channel(false);
    let sem = Arc::new(Semaphore::new(MAX_FORWARD_CONNS));

    let task = tokio::spawn(async move {
        loop {
            let next = tokio::select! {
                biased;
                () = wait_cancelled(&mut cancel_accept) => break,
                res = listener.accept() => res,
            };
            let Ok((tcp, _)) = next else {
                tokio::select! {
                    biased;
                    () = wait_cancelled(&mut cancel_accept) => break,
                    () = tokio::time::sleep(ACCEPT_ERR_BACKOFF) => continue,
                }
            };
            let Ok(permit) = Arc::clone(&sem).try_acquire_owned() else {
                drop(tcp);
                continue;
            };
            let _ = tcp.set_nodelay(true);
            let client_ref = Arc::clone(&client);
            let kind_clone = kind.clone();
            let mut cancel_conn = cancel_accept.clone();
            tokio::spawn(async move {
                let _permit = permit;
                let opened = tokio::select! {
                    () = wait_cancelled(&mut cancel_conn) => return,
                    res = client_ref.open_stream(kind_clone) => res,
                };
                let Ok(stream) = opened else {
                    return;
                };
                drop(client_ref);
                pump_tcp_and_bridge(tcp, stream, cancel_conn, HALF_CLOSE_IDLE_TIMEOUT).await;
            });
        }
    });

    Ok(LoopbackForwardHandle { port, cancel_tx, task })
}

#[derive(Clone, Copy)]
struct WriteDone {
    peer_closed: bool,
    wrote_any: bool,
}

#[cfg(target_os = "windows")]
async fn afd_grace_wait(cancel: &mut watch::Receiver<bool>) {
    // On Windows loopback (`afd.sys`), calling `closesocket()` (dropping `rd`)
    // immediately after `send()` + `shutdown(SD_SEND)` when the client already
    // half-closed can discard the unread tail before the client's `recv()` runs.
    tokio::select! {
        biased;
        () = wait_cancelled(cancel) => {}
        () = tokio::time::sleep(Duration::from_millis(25)) => {}
    }
}

#[cfg(not(target_os = "windows"))]
fn afd_grace_wait(_cancel: &mut watch::Receiver<bool>) -> std::future::Ready<()> {
    std::future::ready(())
}

enum IdleOutcome<T> {
    Ready(T),
    Cancelled,
    TimedOut,
}

async fn await_with_half_close_idle<F: Future>(
    fut: F,
    cancel: &mut watch::Receiver<bool>,
    stop: &mut watch::Receiver<bool>,
    local_eof: &mut watch::Receiver<bool>,
    idle_timeout: Duration,
) -> IdleOutcome<F::Output> {
    tokio::pin!(fut);
    if !*local_eof.borrow_and_update() {
        tokio::select! {
            biased;
            () = wait_cancelled(cancel) => return IdleOutcome::Cancelled,
            () = wait_cancelled(stop) => return IdleOutcome::Cancelled,
            res = &mut fut => return IdleOutcome::Ready(res),
            () = wait_cancelled(local_eof) => {}
        }
    }
    tokio::select! {
        biased;
        () = wait_cancelled(cancel) => IdleOutcome::Cancelled,
        () = wait_cancelled(stop) => IdleOutcome::Cancelled,
        res = &mut fut => IdleOutcome::Ready(res),
        () = tokio::time::sleep(idle_timeout) => IdleOutcome::TimedOut,
    }
}

fn spawn_bridge_to_tcp(
    mut bridge_rx: BridgeStreamRead,
    mut wr: OwnedWriteHalf,
    mut cancel_wr: watch::Receiver<bool>,
    mut stop_wr: watch::Receiver<bool>,
    mut local_eof_rx: watch::Receiver<bool>,
    peer_half_closed: Arc<AtomicBool>,
    idle_timeout: Duration,
) -> AbortOnDrop<WriteDone> {
    AbortOnDrop(tokio::spawn(async move {
        let mut wrote_any = false;
        let peer_closed = loop {
            let next = await_with_half_close_idle(
                bridge_rx.recv(), &mut cancel_wr, &mut stop_wr, &mut local_eof_rx, idle_timeout,
            ).await;
            match next {
                IdleOutcome::Cancelled => break true,
                IdleOutcome::TimedOut => break false,
                IdleOutcome::Ready(Some(bytes)) => {
                    let wrote = await_with_half_close_idle(
                        wr.write_all(&bytes), &mut cancel_wr, &mut stop_wr, &mut local_eof_rx, idle_timeout,
                    ).await;
                    match wrote {
                        IdleOutcome::Ready(Ok(())) => if !bytes.is_empty() { wrote_any = true; },
                        IdleOutcome::Ready(Err(_)) | IdleOutcome::TimedOut => break false,
                        IdleOutcome::Cancelled => break true,
                    }
                }
                IdleOutcome::Ready(None) => {
                    if bridge_rx.is_half_closed() {
                        tokio::select! {
                            () = wait_cancelled(&mut cancel_wr) => {}
                            () = wait_cancelled(&mut stop_wr) => {}
                            _ = wr.shutdown() => {}
                        }
                        peer_half_closed.store(true, Ordering::Release);
                        if !*local_eof_rx.borrow_and_update() {
                            tokio::select! {
                                () = wait_cancelled(&mut cancel_wr) => {}
                                () = wait_cancelled(&mut stop_wr) => {}
                                () = wait_cancelled(&mut local_eof_rx) => {}
                                () = bridge_rx.wait_closed() => {}
                            }
                        }
                        return WriteDone { peer_closed: true, wrote_any };
                    }
                    break true;
                }
            }
        };
        tokio::select! {
            () = wait_cancelled(&mut cancel_wr) => {}
            () = wait_cancelled(&mut stop_wr) => {}
            _ = wr.shutdown() => {}
        }
        WriteDone { peer_closed, wrote_any }
    }))
}

enum WriterState {
    Running { peer_half_closed: bool },
    Finished { wrote_any: bool },
}

async fn drain_and_close(
    mut bridge_tx: Option<BridgeStreamWrite>,
    to_tcp: &mut AbortOnDrop<WriteDone>,
    stop_tx: &watch::Sender<bool>,
    cancel: &mut watch::Receiver<bool>,
    local_eof: bool,
    writer: WriterState,
) {
    let keep_open =
        local_eof && matches!(writer, WriterState::Running { peer_half_closed: false });
    if keep_open {
        if let Some(tx) = bridge_tx.as_ref() {
            tokio::select! {
                biased;
                () = wait_cancelled(cancel) => {}
                _ = tx.half_close() => {}
            }
        }
    } else if let Some(tx) = bridge_tx.take() {
        tokio::select! {
            biased;
            () = wait_cancelled(cancel) => {}
            () = tx.close(None) => {}
        }
    }

    let wrote_any = match writer {
        WriterState::Finished { wrote_any } => wrote_any,
        WriterState::Running { .. } => {
            let drained = if keep_open {
                tokio::select! {
                    biased;
                    () = wait_cancelled(cancel) => None,
                    res = &mut to_tcp.0 => res.ok(),
                }
            } else {
                tokio::select! {
                    biased;
                    () = wait_cancelled(cancel) => None,
                    res = tokio::time::timeout(DRAIN_TIMEOUT, &mut to_tcp.0) => res.ok().and_then(Result::ok),
                }
            };
            if let Some(done) = drained {
                done.wrote_any
            } else {
                let _ = stop_tx.send(true);
                to_tcp.abort();
                false
            }
        }
    };

    if let Some(tx) = bridge_tx.take() {
        tokio::select! {
            biased;
            () = wait_cancelled(cancel) => {}
            () = tx.close(None) => {}
        }
    }

    if local_eof && wrote_any {
        afd_grace_wait(cancel).await;
    }
}

async fn pump_tcp_and_bridge(
    tcp: TcpStream,
    stream: BridgeStream,
    mut cancel: watch::Receiver<bool>,
    idle_timeout: Duration,
) {
    let (mut rd, wr) = tcp.into_split();
    let (bridge_rx, bridge_tx) = stream.into_split();
    let (stop_tx, stop_rx) = watch::channel(false);
    let (local_eof_tx, local_eof_rx) = watch::channel(false);
    let peer_half_closed = Arc::new(AtomicBool::new(false));
    let mut to_tcp = spawn_bridge_to_tcp(
        bridge_rx, wr, cancel.clone(), stop_rx, local_eof_rx,
        Arc::clone(&peer_half_closed), idle_timeout,
    );

    let mut buf = vec![0u8; TCP_READ_CHUNK];
    let mut to_tcp_done = false;
    let mut local_eof = false;
    let mut wrote_any = false;
    loop {
        let next = tokio::select! {
            () = wait_cancelled(&mut cancel) => break,
            res = &mut to_tcp.0, if !to_tcp_done => {
                to_tcp_done = true;
                match res {
                    Ok(done) => {
                        wrote_any = done.wrote_any;
                        if done.peer_closed { break; }
                        continue;
                    }
                    Err(_) => break,
                }
            }
            res = rd.read(&mut buf) => res,
        };
        match next {
            Ok(0) => {
                local_eof = true;
                break;
            }
            Err(_) => break,
            Ok(n) => {
                let send_ok = loop {
                    tokio::select! {
                        () = wait_cancelled(&mut cancel) => break false,
                        res = &mut to_tcp.0, if !to_tcp_done => {
                            to_tcp_done = true;
                            match res {
                                Ok(done) => {
                                    wrote_any = done.wrote_any;
                                    if done.peer_closed { break false; }
                                }
                                Err(_) => break false,
                            }
                        }
                        res = bridge_tx.send(buf[..n].to_vec()) => break res.is_ok(),
                    }
                };
                if !send_ok { break; }
            }
        }
    }

    if local_eof {
        let _ = local_eof_tx.send(true);
    }
    let writer = if to_tcp_done {
        WriterState::Finished { wrote_any }
    } else {
        WriterState::Running {
            peer_half_closed: peer_half_closed.load(Ordering::Acquire),
        }
    };
    drain_and_close(Some(bridge_tx), &mut to_tcp, &stop_tx, &mut cancel, local_eof, writer).await;
    drop(rd);
}

#[cfg(test)]
#[allow(clippy::expect_used)]
#[path = "tcp_forward_tests.rs"]
mod tests;
