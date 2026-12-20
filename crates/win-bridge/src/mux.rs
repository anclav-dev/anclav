//! Async client multiplexer over a single `AsyncRead + AsyncWrite` stdio pipe.

use std::collections::HashMap;
use std::fmt;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex as StdMutex};

use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::{Semaphore, mpsc, oneshot, watch};
use tokio::task::JoinHandle;

use crate::codec::{read_frame, write_frame};
use crate::host_action::{HostActionHandler, HostActionResp};
use crate::protocol::{
    Frame, HelloAck, HelloReq, ProjectDirty, RpcRequest, RpcResponse, StreamKind, StreamOpen,
    StreamOpened,
};
use crate::stream::{
    BridgeStream, MapGuard, StreamMap, clear_map, deliver_stream_data, deliver_stream_half_close,
    insert_entry, remove_entry, send_stream_close,
};
pub use crate::stream::{BridgeError, BridgeEvent};
pub(crate) use crate::stream::wait_true;

pub(crate) const OUTBOUND_QUEUE: usize = 256;
pub(crate) const STREAM_QUEUE: usize = 128;
const EVENT_QUEUE: usize = 256;
const MAX_INFLIGHT_HOST_ACTIONS: usize = 16;

type RpcMap = Arc<StdMutex<HashMap<u64, oneshot::Sender<RpcResponse>>>>;
type OpenMap = Arc<StdMutex<HashMap<u32, oneshot::Sender<StreamOpened>>>>;
type PingMap = Arc<StdMutex<HashMap<u64, oneshot::Sender<()>>>>;
type ActionHandlerSlot = Arc<StdMutex<Option<Arc<dyn HostActionHandler>>>>;

/// Windows-side client multiplexed over one `wsl.exe` stdio pipe.
pub struct BridgeClient {
    ack: HelloAck,
    outbound: mpsc::Sender<Frame>,
    closed_tx: watch::Sender<bool>,
    closed_rx: watch::Receiver<bool>,
    next_rpc_id: AtomicU64,
    next_stream_id: AtomicU32,
    pending_rpc: RpcMap,
    pending_streams: OpenMap,
    open_streams: StreamMap,
    pending_pings: PingMap,
    host_action_handler: ActionHandlerSlot,
    writer_task: JoinHandle<()>,
    reader_task: JoinHandle<()>,
}

impl fmt::Debug for BridgeClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BridgeClient")
            .field("ack", &self.ack)
            .finish_non_exhaustive()
    }
}

impl Drop for BridgeClient {
    fn drop(&mut self) {
        self.close();
    }
}

impl BridgeClient {
    /// Performs the `Hello` / `HelloAck` handshake and spawns the background I/O loops.
    pub async fn connect<R, W>(
        reader: R,
        writer: W,
        hello: HelloReq,
    ) -> Result<(Self, mpsc::Receiver<BridgeEvent>), BridgeError>
    where
        R: AsyncRead + Unpin + Send + 'static,
        W: AsyncWrite + Unpin + Send + 'static,
    {
        Self::connect_with_handler(reader, writer, hello, None).await
    }

    /// Performs the `Hello` / `HelloAck` handshake, installs `host_actions` before
    /// spawning the reader loop, and spawns the background I/O loops.
    pub async fn connect_with_handler<R, W>(
        mut reader: R,
        mut writer: W,
        hello: HelloReq,
        host_actions: Option<Arc<dyn HostActionHandler>>,
    ) -> Result<(Self, mpsc::Receiver<BridgeEvent>), BridgeError>
    where
        R: AsyncRead + Unpin + Send + 'static,
        W: AsyncWrite + Unpin + Send + 'static,
    {
        let expected_proto = hello.protocol;
        write_frame(&mut writer, &Frame::Hello(hello)).await?;
        let Some(first) = read_frame(&mut reader).await? else {
            return Err(BridgeError::Disconnected);
        };
        let Frame::HelloAck(ack) = first else {
            return Err(BridgeError::UnexpectedHandshake);
        };
        if ack.protocol != expected_proto {
            return Err(BridgeError::ProtocolMismatch {
                host: expected_proto,
                engine: ack.protocol,
            });
        }

        let (out_tx, mut out_rx) = mpsc::channel::<Frame>(OUTBOUND_QUEUE);
        let (ev_tx, ev_rx) = mpsc::channel::<BridgeEvent>(EVENT_QUEUE);
        let pending_rpc: RpcMap = Arc::new(StdMutex::new(HashMap::new()));
        let pending_streams: OpenMap = Arc::new(StdMutex::new(HashMap::new()));
        let open_streams: StreamMap = Arc::new(StdMutex::new(HashMap::new()));
        let pending_pings: PingMap = Arc::new(StdMutex::new(HashMap::new()));
        let host_action_handler: ActionHandlerSlot = Arc::new(StdMutex::new(host_actions));
        let (closed_tx, closed_rx) = watch::channel(false);
        let (mut closed_wr, closed_tx_wr) = (closed_rx.clone(), closed_tx.clone());
        let (rpc_wr, open_wr, streams_wr, pings_wr) = (
            Arc::clone(&pending_rpc), Arc::clone(&pending_streams),
            Arc::clone(&open_streams), Arc::clone(&pending_pings),
        );
        let writer_task = tokio::spawn(async move {
            loop {
                tokio::select! {
                    biased;
                    () = wait_true(&mut closed_wr) => break,
                    next = out_rx.recv() => match next {
                        Some(frame) => tokio::select! {
                            biased;
                            () = wait_true(&mut closed_wr) => break,
                            res = write_frame(&mut writer, &frame) => if res.is_err() { break; },
                        },
                        None => break,
                    }
                }
            }
            let _ = closed_tx_wr.send(true);
            clear_all_maps(&rpc_wr, &open_wr, &streams_wr, &pings_wr);
        });

        let (rpc_map, open_map, streams_map, pings_map) = (
            Arc::clone(&pending_rpc), Arc::clone(&pending_streams),
            Arc::clone(&open_streams), Arc::clone(&pending_pings),
        );
        let action_handler = Arc::clone(&host_action_handler);
        let action_slots = Arc::new(Semaphore::new(MAX_INFLIGHT_HOST_ACTIONS));
        let (out_for_reader, mut reader_closed, closed_tx_rd) =
            (out_tx.clone(), closed_rx.clone(), closed_tx.clone());
        let reader_task = tokio::spawn(async move {
            loop {
                tokio::select! {
                    biased;
                    () = wait_true(&mut reader_closed) => break,
                    next = read_frame(&mut reader) => match next {
                        Ok(Some(frame)) => dispatch_client_frame(
                            frame, &rpc_map, &open_map, &streams_map,
                            &pings_map, &action_handler, &action_slots, &ev_tx, &out_for_reader,
                        ),
                        Ok(None) | Err(_) => break,
                    }
                }
            }
            let _ = closed_tx_rd.send(true);
            clear_all_maps(&rpc_map, &open_map, &streams_map, &pings_map);
        });

        Ok((
            Self {
                ack, outbound: out_tx, closed_tx, closed_rx,
                next_rpc_id: AtomicU64::new(1), next_stream_id: AtomicU32::new(1),
                pending_rpc, pending_streams, open_streams, pending_pings,
                host_action_handler, writer_task, reader_task,
            },
            ev_rx,
        ))
    }

    /// Immediately closes the bridge transport, aborts I/O tasks (dropping the
    /// underlying stdio handles), and wakes all in-flight RPCs and open streams,
    /// even when other `Arc<BridgeClient>` clones are still held.
    pub fn close(&self) {
        let _ = self.closed_tx.send(true);
        self.reader_task.abort();
        self.writer_task.abort();
        clear_all_maps(&self.pending_rpc, &self.pending_streams, &self.open_streams, &self.pending_pings);
        *self.host_action_handler.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
    }

    /// Engine capabilities reported during handshake.
    pub fn ack(&self) -> &HelloAck {
        &self.ack
    }

    /// Installs the handler invoked when `anclav-daemon` sends [`Frame::HostAction`].
    pub fn set_host_action_handler(&self, handler: Arc<dyn HostActionHandler>) {
        *self.host_action_handler.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(handler);
    }

    /// Invokes a remote Tauri command on `anclav-daemon`.
    pub async fn call(
        &self,
        command: impl Into<String>,
        args: serde_json::Value,
        headers: Vec<(String, String)>,
    ) -> Result<serde_json::Value, BridgeError> {
        let id = self.next_rpc_id.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        insert_entry(&self.pending_rpc, id, tx);
        let _guard = MapGuard::new(&self.pending_rpc, id);
        let req = RpcRequest { id, command: command.into(), args, headers };
        self.send_frame(Frame::RpcRequest(req)).await?;
        let resp = self.await_reply(rx).await?;
        resp.result.map_err(BridgeError::from)
    }

    /// Opens a bidirectional binary stream (`view.sock`, `ssh.sock`, `port_forward`).
    pub async fn open_stream(&self, kind: StreamKind) -> Result<BridgeStream, BridgeError> {
        let stream_id = self.alloc_stream_id();
        let (data_tx, data_rx) = mpsc::channel(STREAM_QUEUE);
        let (open_tx, open_rx) = oneshot::channel();
        insert_entry(&self.open_streams, stream_id, data_tx);
        insert_entry(&self.pending_streams, stream_id, open_tx);
        let mut close_guard = StreamCloseGuard::disarmed(&self.outbound, stream_id);
        let _open_guard = MapGuard::new(&self.pending_streams, stream_id);
        let mut stream_guard = MapGuard::new(&self.open_streams, stream_id);

        self.send_frame(Frame::StreamOpen(StreamOpen { stream_id, kind })).await?;
        close_guard.arm();
        let opened = self.await_reply(open_rx).await?;
        if !opened.ok {
            close_guard.disarm();
            return Err(BridgeError::StreamRejected(
                opened.error.unwrap_or_else(|| "rejected by daemon".into()),
            ));
        }
        if *self.closed_rx.borrow() {
            return Err(BridgeError::Disconnected);
        }
        close_guard.disarm();
        stream_guard.disarm();
        Ok(BridgeStream::new(stream_id, self.outbound.clone(), data_rx, Arc::clone(&self.open_streams)))
    }

    /// Notifies `anclav-daemon` that a Windows-side 9p project directory changed.
    pub async fn notify_project_dirty(
        &self,
        profile_id: impl Into<String>,
        project: impl Into<String>,
    ) -> Result<(), BridgeError> {
        self.send_frame(Frame::ProjectDirty(ProjectDirty {
            profile_id: profile_id.into(),
            project: project.into(),
        }))
        .await
    }

    /// Sends a heartbeat ping and waits for the matching pong.
    pub async fn ping(&self) -> Result<(), BridgeError> {
        let nonce = self.next_rpc_id.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        insert_entry(&self.pending_pings, nonce, tx);
        let _guard = MapGuard::new(&self.pending_pings, nonce);
        self.send_frame(Frame::Ping(nonce)).await?;
        self.await_reply(rx).await
    }

    async fn send_frame(&self, frame: Frame) -> Result<(), BridgeError> {
        let mut closed = self.closed_rx.clone();
        tokio::select! {
            biased;
            () = wait_true(&mut closed) => Err(BridgeError::Disconnected),
            res = self.outbound.send(frame) => res.map_err(|_| BridgeError::Disconnected),
        }
    }

    async fn await_reply<T>(&self, rx: oneshot::Receiver<T>) -> Result<T, BridgeError> {
        let mut closed = self.closed_rx.clone();
        tokio::select! {
            biased;
            () = wait_true(&mut closed) => Err(BridgeError::Disconnected),
            res = rx => res.map_err(|_| BridgeError::Disconnected),
        }
    }

    fn alloc_stream_id(&self) -> u32 {
        loop {
            let id = self.next_stream_id.fetch_add(1, Ordering::Relaxed);
            if id != 0 {
                return id;
            }
        }
    }
}

struct StreamCloseGuard<'a> {
    outbound: &'a mpsc::Sender<Frame>,
    stream_id: u32,
    armed: bool,
}

impl<'a> StreamCloseGuard<'a> {
    fn disarmed(outbound: &'a mpsc::Sender<Frame>, stream_id: u32) -> Self {
        Self { outbound, stream_id, armed: false }
    }
    fn arm(&mut self) { self.armed = true; }
    fn disarm(&mut self) { self.armed = false; }
}

impl Drop for StreamCloseGuard<'_> {
    fn drop(&mut self) {
        if self.armed {
            send_stream_close(
                self.outbound,
                Frame::StreamClose { stream_id: self.stream_id, reason: None },
            );
        }
    }
}

fn clear_all_maps(rpc: &RpcMap, open: &OpenMap, streams: &StreamMap, pings: &PingMap) {
    clear_map(rpc);
    clear_map(open);
    clear_map(streams);
    clear_map(pings);
}

#[allow(clippy::too_many_arguments)]
fn dispatch_client_frame(
    frame: Frame,
    rpc_map: &RpcMap,
    open_map: &OpenMap,
    streams_map: &StreamMap,
    pings_map: &PingMap,
    action_handler: &ActionHandlerSlot,
    action_slots: &Arc<Semaphore>,
    ev_tx: &mpsc::Sender<BridgeEvent>,
    out_tx: &mpsc::Sender<Frame>,
) {
    match frame {
        Frame::RpcResponse(resp) => {
            if let Some(tx) = remove_entry(rpc_map, &resp.id) {
                let _ = tx.send(resp);
            }
        }
        Frame::Event { name, payload } => {
            let _ = ev_tx.try_send(BridgeEvent { name, payload });
        }
        Frame::StreamOpened(opened) => {
            let stream_id = opened.stream_id;
            let ok = opened.ok;
            let delivered =
                remove_entry(open_map, &stream_id).is_some_and(|tx| tx.send(opened).is_ok());
            if ok && !delivered {
                remove_entry(streams_map, &stream_id);
                send_stream_close(
                    out_tx,
                    Frame::StreamClose { stream_id, reason: Some("open cancelled".into()) },
                );
            }
        }
        Frame::StreamData { stream_id, bytes } => {
            deliver_stream_data(streams_map, out_tx, stream_id, bytes);
        }
        Frame::StreamClose { stream_id, .. } => {
            remove_entry(streams_map, &stream_id);
        }
        Frame::StreamHalfClose { stream_id } => {
            deliver_stream_half_close(streams_map, out_tx, stream_id);
        }
        Frame::HostAction(req) => {
            let Ok(permit) = Arc::clone(action_slots).try_acquire_owned() else {
                send_stream_close(
                    out_tx,
                    Frame::HostActionResult(HostActionResp {
                        id: req.id, ok: false, output: None, error: Some("too many host actions".into()),
                    }),
                );
                return;
            };
            let handler = action_handler.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
            let tx = out_tx.clone();
            tokio::spawn(async move {
                let _permit = permit;
                let resp = match handler {
                    Some(h) => match h.handle(req.action).await {
                        Ok(output) => HostActionResp { id: req.id, ok: true, output: Some(output), error: None },
                        Err(err) => HostActionResp { id: req.id, ok: false, output: None, error: Some(err) },
                    },
                    None => HostActionResp { id: req.id, ok: false, output: None, error: Some("no host action handler".into()) },
                };
                let _ = tx.send(Frame::HostActionResult(resp)).await;
            });
        }
        Frame::Pong(nonce) => {
            if let Some(tx) = remove_entry(pings_map, &nonce) {
                let _ = tx.send(());
            }
        }
        _ => {}
    }
}
