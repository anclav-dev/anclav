//! Server-side stdio multiplexer loop run by `anclav-daemon --stdio` inside WSL2.

use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex as StdMutex, PoisonError};

use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::{Semaphore, mpsc, watch};
use tokio::task::JoinHandle;

use crate::codec::{read_frame, write_frame};
use crate::host_action::{HostActionMap, HostActionSender};
use crate::mux::{BridgeError, BridgeEvent, OUTBOUND_QUEUE, STREAM_QUEUE, wait_true};
use crate::protocol::{
    Frame, HelloAck, HelloReq, PROTOCOL_VERSION, ProjectDirty, RpcError, RpcRequest, RpcResponse,
    StreamKind, StreamOpened,
};
use crate::stream::{
    BridgeStream, StreamMap, clear_map, deliver_stream_data, deliver_stream_half_close,
    remove_entry,
};

pub(crate) const MAX_INFLIGHT_RPCS: usize = 64;
pub(crate) const MAX_INFLIGHT_DIRTY: usize = 64;
pub(crate) const MAX_INFLIGHT_CONTROL_REPLIES: usize = 128;
pub(crate) const MAX_OPEN_STREAMS: usize = 64;

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;
/// Callback invoked strictly *after* `StreamOpened(ok: true)` is queued, eliminating
/// any `StreamData`-before-`StreamOpened` ordering race.
pub type StreamStarter = Box<dyn FnOnce(BridgeStream) + Send>;

/// Server-side handler implemented by `anclav-daemon --stdio`.
pub trait BridgeHandler: Send + Sync + 'static {
    /// Called once after the handshake succeeds so the server can initiate
    /// reverse [`crate::HostAction`] requests toward the Windows host.
    fn on_host_action_sender(&self, _sender: HostActionSender) {}
    fn on_hello(&self, req: HelloReq) -> BoxFuture<'_, Result<HelloAck, BridgeError>>;
    fn on_rpc(&self, req: RpcRequest) -> BoxFuture<'_, Result<serde_json::Value, RpcError>>;
    /// Validates/connects the target socket and returns a starter closure that receives
    /// the [`BridgeStream`] once `StreamOpened(ok: true)` has been queued.
    fn on_stream(&self, kind: StreamKind) -> BoxFuture<'_, Result<StreamStarter, String>>;
    fn on_project_dirty(&self, dirty: ProjectDirty) -> BoxFuture<'_, ()>;
}

struct AbortOnDrop(JoinHandle<()>);
impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

struct DirtyQueue {
    active: usize,
    pending: VecDeque<ProjectDirty>,
}

struct DirtyActiveGuard {
    queue: Arc<StdMutex<DirtyQueue>>,
    released: bool,
}

impl Drop for DirtyActiveGuard {
    fn drop(&mut self) {
        if !self.released {
            let mut q = self.queue.lock().unwrap_or_else(PoisonError::into_inner);
            q.active = q.active.saturating_sub(1);
        }
    }
}

struct ServerLimits {
    rpc: Arc<Semaphore>,
    dirty: Arc<StdMutex<DirtyQueue>>,
    stream_opens: Arc<Semaphore>,
    control_replies: Arc<Semaphore>,
}

/// Runs the daemon side of the stdio bridge until EOF or a fatal I/O error.
pub async fn serve<R, W, H>(
    mut reader: R,
    mut writer: W,
    handler: Arc<H>,
    mut events: mpsc::Receiver<BridgeEvent>,
) -> Result<(), BridgeError>
where
    R: AsyncRead + Unpin + Send + 'static,
    W: AsyncWrite + Unpin + Send + 'static,
    H: BridgeHandler,
{
    let Some(first) = read_frame(&mut reader).await? else {
        return Ok(());
    };
    let Frame::Hello(req) = first else {
        return Err(BridgeError::UnexpectedHandshake);
    };
    if req.protocol != PROTOCOL_VERSION {
        return Err(BridgeError::ProtocolMismatch {
            host: req.protocol,
            engine: PROTOCOL_VERSION,
        });
    }
    let ack = handler.on_hello(req).await?;
    write_frame(&mut writer, &Frame::HelloAck(ack)).await?;

    let (out_tx, mut out_rx) = mpsc::channel::<Frame>(OUTBOUND_QUEUE);
    let (dead_tx, mut dead_rx) = watch::channel(false);
    let (done_tx, mut done_rx) = watch::channel(false);
    let mut writer_task = AbortOnDrop(tokio::spawn(async move {
        loop {
            tokio::select! {
                biased;
                () = wait_true(&mut done_rx) => break,
                frame = out_rx.recv() => match frame {
                    Some(frame) => tokio::select! {
                        biased;
                        () = wait_true(&mut done_rx) => break,
                        res = write_frame(&mut writer, &frame) => if res.is_err() { break; },
                    },
                    None => break,
                },
            }
        }
        let _ = dead_tx.send(true);
    }));

    let pending_actions: HostActionMap = Arc::new(StdMutex::new(HashMap::new()));
    handler.on_host_action_sender(HostActionSender::new(
        out_tx.clone(),
        Arc::clone(&pending_actions),
    ));

    let ev_out = out_tx.clone();
    let event_guard = AbortOnDrop(tokio::spawn(async move {
        while let Some(ev) = events.recv().await {
            if ev_out.send(Frame::Event { name: ev.name, payload: ev.payload }).await.is_err() {
                break;
            }
        }
    }));

    let streams: StreamMap = Arc::new(StdMutex::new(HashMap::new()));
    let limits = ServerLimits {
        rpc: Arc::new(Semaphore::new(MAX_INFLIGHT_RPCS)),
        dirty: Arc::new(StdMutex::new(DirtyQueue { active: 0, pending: VecDeque::new() })),
        stream_opens: Arc::new(Semaphore::new(MAX_OPEN_STREAMS)),
        control_replies: Arc::new(Semaphore::new(MAX_INFLIGHT_CONTROL_REPLIES)),
    };

    let read_res: Result<(), BridgeError> = loop {
        tokio::select! {
            () = wait_true(&mut dead_rx) => break Ok(()),
            next = read_frame(&mut reader) => match next {
                Ok(Some(frame)) => {
                    if let Err(e) = dispatch_server_frame(frame, &handler, &out_tx, &streams, &pending_actions, &limits) {
                        break Err(e);
                    }
                }
                Ok(None) => break Ok(()),
                Err(e) => break Err(BridgeError::Codec(e)),
            }
        }
    };

    // Wake writer before awaiting; abort immediately on read error or after 50ms
    // so a stalled/full outbound pipe or held `HostActionSender` never hangs shutdown.
    drop(event_guard);
    let _ = done_tx.send(true);
    drop(out_tx);
    if read_res.is_err()
        || tokio::time::timeout(std::time::Duration::from_millis(50), &mut writer_task.0)
            .await
            .is_err()
    {
        writer_task.0.abort();
        let _ = (&mut writer_task.0).await;
    }
    clear_map(&streams);
    clear_map(&pending_actions);
    read_res
}

pub(crate) fn send_control_reply(
    out_tx: &mpsc::Sender<Frame>,
    frame: Frame,
    control_replies: &Arc<Semaphore>,
) -> Result<(), BridgeError> {
    match out_tx.try_send(frame) {
        Ok(()) => Ok(()),
        Err(mpsc::error::TrySendError::Closed(_)) => Err(BridgeError::Disconnected),
        Err(mpsc::error::TrySendError::Full(frame)) => {
            if let Ok(permit) = Arc::clone(control_replies).try_acquire_owned() {
                let tx = out_tx.clone();
                tokio::spawn(async move {
                    let _permit = permit;
                    let _ = tx.send(frame).await;
                });
                Ok(())
            } else if matches!(frame, Frame::Pong(_)) {
                Ok(())
            } else {
                Err(BridgeError::Disconnected)
            }
        }
    }
}

fn enqueue_project_dirty<H: BridgeHandler>(
    dirty: ProjectDirty,
    handler: &Arc<H>,
    queue: &Arc<StdMutex<DirtyQueue>>,
) {
    {
        let mut q = queue.lock().unwrap_or_else(PoisonError::into_inner);
        if q.active >= MAX_INFLIGHT_DIRTY {
            if q.pending.len() < MAX_INFLIGHT_DIRTY && !q.pending.iter().any(|p| p == &dirty) {
                q.pending.push_back(dirty);
            }
            return;
        }
        q.active += 1;
    }

    let h = Arc::clone(handler);
    let q_ref = Arc::clone(queue);
    tokio::spawn(async move {
        let mut guard = DirtyActiveGuard {
            queue: Arc::clone(&q_ref),
            released: false,
        };
        let mut current = dirty;
        loop {
            h.on_project_dirty(current).await;
            let next = {
                let mut q = q_ref.lock().unwrap_or_else(PoisonError::into_inner);
                if let Some(item) = q.pending.pop_front() {
                    Some(item)
                } else {
                    q.active = q.active.saturating_sub(1);
                    guard.released = true;
                    None
                }
            };
            match next {
                Some(item) => current = item,
                None => break,
            }
        }
    });
}

fn dispatch_server_frame<H: BridgeHandler>(
    frame: Frame,
    handler: &Arc<H>,
    out_tx: &mpsc::Sender<Frame>,
    streams: &StreamMap,
    pending_actions: &HostActionMap,
    limits: &ServerLimits,
) -> Result<(), BridgeError> {
    match frame {
        Frame::RpcRequest(req) => {
            let id = req.id;
            if let Ok(permit) = Arc::clone(&limits.rpc).try_acquire_owned() {
                let h = Arc::clone(handler);
                let tx = out_tx.clone();
                tokio::spawn(async move {
                    let _permit = permit;
                    let result = h.on_rpc(req).await;
                    let _ = tx.send(Frame::RpcResponse(RpcResponse { id, result })).await;
                });
            } else {
            let reply = Frame::RpcResponse(RpcResponse {
                id,
                result: Err(RpcError { kind: "busy".into(), code: "too_many_requests".into(), params: serde_json::Value::Null }),
            });
            send_control_reply(out_tx, reply, &limits.control_replies)?;
            }
        }
        Frame::StreamOpen(open) => {
            handle_stream_open(open.stream_id, open.kind, handler, out_tx, streams, limits)?;
        }
        Frame::StreamData { stream_id, bytes } => {
            deliver_stream_data(streams, out_tx, stream_id, bytes);
        }
        Frame::StreamClose { stream_id, .. } => {
            remove_entry(streams, &stream_id);
        }
        Frame::StreamHalfClose { stream_id } => {
            deliver_stream_half_close(streams, out_tx, stream_id);
        }
        Frame::ProjectDirty(dirty) => {
            enqueue_project_dirty(dirty, handler, &limits.dirty);
        }
        Frame::HostActionResult(resp) => {
            if let Some(tx) = remove_entry(pending_actions, &resp.id) {
                let _ = tx.send(resp);
            }
        }
        Frame::Ping(nonce) => {
            send_control_reply(out_tx, Frame::Pong(nonce), &limits.control_replies)?;
        }
        _ => {}
    }
    Ok(())
}

fn handle_stream_open<H: BridgeHandler>(
    stream_id: u32,
    kind: StreamKind,
    handler: &Arc<H>,
    out_tx: &mpsc::Sender<Frame>,
    streams: &StreamMap,
    limits: &ServerLimits,
) -> Result<(), BridgeError> {
    let Ok(permit) = Arc::clone(&limits.stream_opens).try_acquire_owned() else {
        return send_control_reply(
            out_tx,
            Frame::StreamOpened(StreamOpened {
                stream_id,
                ok: false,
                error: Some("too many open streams".into()),
            }),
            &limits.control_replies,
        );
    };

    let (data_tx, data_rx) = mpsc::channel(STREAM_QUEUE);
    let rejection = {
        let mut guard = streams.lock().unwrap_or_else(PoisonError::into_inner);
        if guard.len() >= MAX_OPEN_STREAMS {
            Some("too many open streams")
        } else if let std::collections::hash_map::Entry::Vacant(e) = guard.entry(stream_id) {
            e.insert(data_tx);
            None
        } else {
            Some("duplicate stream_id")
        }
    };
    if let Some(reason) = rejection {
        drop(permit);
        return send_control_reply(
            out_tx,
            Frame::StreamOpened(StreamOpened {
                stream_id,
                ok: false,
                error: Some(reason.into()),
            }),
            &limits.control_replies,
        );
    }

    let h = Arc::clone(handler);
    let tx = out_tx.clone();
    let streams_ref = Arc::clone(streams);
    tokio::spawn(async move {
        let _permit = permit;
        match h.on_stream(kind).await {
            Ok(start) => {
            if let Err(err) = tx.send(Frame::StreamOpened(StreamOpened { stream_id, ok: true, error: None })).await {
                let _ = err;
                remove_entry(&streams_ref, &stream_id);
            } else {
                let bs = BridgeStream::new(stream_id, tx, data_rx, streams_ref);
                start(bs);
            }
            }
            Err(err) => {
                remove_entry(&streams_ref, &stream_id);
                let _ = tx
                    .send(Frame::StreamOpened(StreamOpened {
                        stream_id,
                        ok: false,
                        error: Some(err),
                    }))
                    .await;
            }
        }
    });
    Ok(())
}
