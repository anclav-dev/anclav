//! Bidirectional binary stream handle and shared map helpers for the stdio multiplexer.

use std::collections::HashMap;
use std::fmt;
use std::hash::Hash;
use std::sync::{Arc, LazyLock, Mutex as StdMutex};
use std::time::Duration;

use thiserror::Error;
use tokio::sync::{Semaphore, mpsc, watch};

use crate::MAX_FRAME_BYTES;
use crate::codec::CodecError;
use crate::protocol::{Frame, RpcError};

#[derive(Debug, Error)]
pub enum BridgeError {
    #[error("codec error: {0}")]
    Codec(#[from] CodecError),
    #[error("bridge disconnected")]
    Disconnected,
    #[error("protocol mismatch: host={host}, engine={engine}")]
    ProtocolMismatch { host: u32, engine: u32 },
    #[error("unexpected frame during handshake")]
    UnexpectedHandshake,
    #[error("rpc error ({kind}/{code})")]
    Rpc {
        kind: String,
        code: String,
        params: serde_json::Value,
    },
    #[error("stream rejected: {0}")]
    StreamRejected(String),
    #[error("payload {len} bytes exceeds frame limit {max}")]
    PayloadTooLarge { len: usize, max: usize },
}

impl From<RpcError> for BridgeError {
    fn from(e: RpcError) -> Self {
        Self::Rpc {
            kind: e.kind,
            code: e.code,
            params: e.params,
        }
    }
}

/// Push event emitted by the WSL2 daemon toward the Windows UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BridgeEvent {
    pub name: String,
    pub payload: serde_json::Value,
}

const CLOSE_FALLBACK_PERMIT_COUNT: usize = 128;
const CLOSE_FALLBACK_TIMEOUT: Duration = Duration::from_secs(5);
static CLOSE_FALLBACK_PERMITS: LazyLock<Arc<Semaphore>> =
    LazyLock::new(|| Arc::new(Semaphore::new(CLOSE_FALLBACK_PERMIT_COUNT)));

/// Sends [`Frame::StreamClose`] immediately when outbound capacity is available,
/// falling back to a bounded async task if `OUTBOUND_QUEUE` is momentarily saturated.
pub(crate) fn send_stream_close(out_tx: &mpsc::Sender<Frame>, frame: Frame) {
    let Err(mpsc::error::TrySendError::Full(frame)) = out_tx.try_send(frame) else {
        return;
    };
    let Ok(handle) = tokio::runtime::Handle::try_current() else {
        return;
    };
    if let Ok(permit) = Arc::clone(&CLOSE_FALLBACK_PERMITS).try_acquire_owned() {
        let tx = out_tx.clone();
        handle.spawn(async move {
            let _permit = permit;
            let _ = tokio::time::timeout(CLOSE_FALLBACK_TIMEOUT, tx.send(frame)).await;
        });
    }
}

pub(crate) async fn wait_true(rx: &mut watch::Receiver<bool>) {
    while !*rx.borrow_and_update() {
        if rx.changed().await.is_err() {
            break;
        }
    }
}

/// Stream channel item: `Some(bytes)` carries payload data; `None` signals
/// peer write-side EOF (`StreamHalfClose`), while closing the channel signals
/// full teardown (`StreamClose` or bridge disconnect).
pub(crate) type StreamMap = Arc<StdMutex<HashMap<u32, mpsc::Sender<Option<Vec<u8>>>>>>;

/// Read half of a split [`BridgeStream`].
pub struct BridgeStreamRead {
    stream_id: u32,
    rx: mpsc::Receiver<Option<Vec<u8>>>,
    half_closed: bool,
}

impl fmt::Debug for BridgeStreamRead {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BridgeStreamRead")
            .field("stream_id", &self.stream_id)
            .finish_non_exhaustive()
    }
}

impl BridgeStreamRead {
    pub async fn recv(&mut self) -> Option<Vec<u8>> {
        if self.half_closed {
            return None;
        }
        match self.rx.recv().await {
            Some(Some(bytes)) => Some(bytes),
            Some(None) => {
                self.half_closed = true;
                None
            }
            None => None,
        }
    }

    /// Returns `true` when `recv()` ended because the peer sent [`Frame::StreamHalfClose`]
    /// rather than a full [`Frame::StreamClose`] or bridge disconnect.
    pub fn is_half_closed(&self) -> bool {
        self.half_closed
    }

    /// Waits until the underlying stream entry is closed/removed (`StreamClose` or disconnect).
    pub async fn wait_closed(&mut self) {
        while self.rx.recv().await.is_some() {}
    }
}

/// Write/lifecycle half of a split [`BridgeStream`].
pub struct BridgeStreamWrite {
    stream_id: u32,
    tx: mpsc::Sender<Frame>,
    streams: StreamMap,
    closed: bool,
}

impl fmt::Debug for BridgeStreamWrite {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BridgeStreamWrite")
            .field("stream_id", &self.stream_id)
            .finish_non_exhaustive()
    }
}

impl BridgeStreamWrite {
    pub async fn send(&self, bytes: Vec<u8>) -> Result<(), BridgeError> {
        if bytes.len() > MAX_FRAME_BYTES {
            return Err(BridgeError::PayloadTooLarge {
                len: bytes.len(),
                max: MAX_FRAME_BYTES,
            });
        }
        self.tx
            .send(Frame::StreamData {
                stream_id: self.stream_id,
                bytes,
            })
            .await
            .map_err(|_| BridgeError::Disconnected)
    }

    /// Signals write-side EOF (`StreamHalfClose`) without removing `stream_id`
    /// from the local demux table so the reverse read direction can finish draining.
    pub async fn half_close(&self) -> Result<(), BridgeError> {
        self.tx
            .send(Frame::StreamHalfClose {
                stream_id: self.stream_id,
            })
            .await
            .map_err(|_| BridgeError::Disconnected)
    }

    pub async fn close(mut self, reason: Option<String>) {
        remove_entry(&self.streams, &self.stream_id);
        match self.tx.reserve().await {
            Ok(permit) => {
                self.closed = true;
                permit.send(Frame::StreamClose {
                    stream_id: self.stream_id,
                    reason,
                });
            }
            Err(_) => {
                self.closed = true;
            }
        }
    }
}

impl Drop for BridgeStreamWrite {
    fn drop(&mut self) {
        if !self.closed {
            remove_entry(&self.streams, &self.stream_id);
            send_stream_close(
                &self.tx,
                Frame::StreamClose {
                    stream_id: self.stream_id,
                    reason: None,
                },
            );
        }
    }
}

/// Bidirectional binary stream tunneled over the stdio pipe (`view.sock`, `ssh.sock`, etc.).
/// Dropping the stream automatically removes it from the demux table and sends `StreamClose`.
pub struct BridgeStream {
    read: BridgeStreamRead,
    write: BridgeStreamWrite,
}

impl fmt::Debug for BridgeStream {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BridgeStream")
            .field("stream_id", &self.read.stream_id)
            .finish_non_exhaustive()
    }
}

impl BridgeStream {
    pub(crate) fn new(
        stream_id: u32,
        tx: mpsc::Sender<Frame>,
        rx: mpsc::Receiver<Option<Vec<u8>>>,
        streams: StreamMap,
    ) -> Self {
        Self {
            read: BridgeStreamRead {
                stream_id,
                rx,
                half_closed: false,
            },
            write: BridgeStreamWrite {
                stream_id,
                tx,
                streams,
                closed: false,
            },
        }
    }

    /// Splits into independent read and write halves for concurrent full-duplex pumping.
    pub fn into_split(self) -> (BridgeStreamRead, BridgeStreamWrite) {
        (self.read, self.write)
    }

    /// Sends a chunk of raw bytes to the peer (rejecting payloads above [`MAX_FRAME_BYTES`]).
    pub async fn send(&self, bytes: Vec<u8>) -> Result<(), BridgeError> {
        self.write.send(bytes).await
    }

    /// Receives the next chunk of raw bytes, or `None` when the stream half-closed or closed.
    pub async fn recv(&mut self) -> Option<Vec<u8>> {
        self.read.recv().await
    }

    /// Returns `true` when `recv()` ended on peer [`Frame::StreamHalfClose`].
    pub fn is_half_closed(&self) -> bool {
        self.read.is_half_closed()
    }

    /// Signals write-side EOF to the peer while keeping the read half open.
    pub async fn half_close(&self) -> Result<(), BridgeError> {
        self.write.half_close().await
    }

    /// Gracefully removes the stream and notifies the peer.
    pub async fn close(self, reason: Option<String>) {
        self.write.close(reason).await;
    }
}

/// Non-blocking demux delivery: never `.await`s on a single stream's channel, so one
/// slow consumer cannot head-of-line block RPCs, pings, or other streams.
pub(crate) fn deliver_stream_data(
    streams: &StreamMap,
    out_tx: &mpsc::Sender<Frame>,
    stream_id: u32,
    bytes: Vec<u8>,
) {
    deliver_stream_item(streams, out_tx, stream_id, Some(bytes));
}

/// Delivers a write-side EOF signal (`StreamHalfClose`) without removing the stream entry.
pub(crate) fn deliver_stream_half_close(
    streams: &StreamMap,
    out_tx: &mpsc::Sender<Frame>,
    stream_id: u32,
) {
    deliver_stream_item(streams, out_tx, stream_id, None);
}

fn deliver_stream_item(
    streams: &StreamMap,
    out_tx: &mpsc::Sender<Frame>,
    stream_id: u32,
    item: Option<Vec<u8>>,
) {
    let tx = streams
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(&stream_id)
        .cloned();
    if let Some(tx) = tx
        && let Err(err) = tx.try_send(item)
    {
        remove_entry(streams, &stream_id);
        let reason = match err {
            mpsc::error::TrySendError::Full(_) => Some("stream queue overflow".into()),
            mpsc::error::TrySendError::Closed(_) => None,
        };
        send_stream_close(out_tx, Frame::StreamClose { stream_id, reason });
    }
}

pub(crate) fn insert_entry<K: Eq + Hash, V>(map: &StdMutex<HashMap<K, V>>, key: K, val: V) {
    map.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(key, val);
}

pub(crate) fn remove_entry<K: Eq + Hash, V>(map: &StdMutex<HashMap<K, V>>, key: &K) -> Option<V> {
    map.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .remove(key)
}

pub(crate) fn clear_map<K, V>(map: &StdMutex<HashMap<K, V>>) {
    map.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clear();
}

pub(crate) struct MapGuard<'a, K: Eq + Hash + Copy, V> {
    map: &'a StdMutex<HashMap<K, V>>,
    key: K,
    armed: bool,
}

impl<'a, K: Eq + Hash + Copy, V> MapGuard<'a, K, V> {
    pub(crate) fn new(map: &'a StdMutex<HashMap<K, V>>, key: K) -> Self {
        Self {
            map,
            key,
            armed: true,
        }
    }

    pub(crate) fn disarm(&mut self) {
        self.armed = false;
    }
}

impl<K: Eq + Hash + Copy, V> Drop for MapGuard<'_, K, V> {
    fn drop(&mut self) {
        if self.armed { remove_entry(self.map, &self.key); }
    }
}
