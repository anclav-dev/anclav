//! Single-use 256-bit tokenized RFC 6455 loopback WebSocket bridge (`127.0.0.1:0`)
//! connecting `WebView2`'s `@novnc/novnc` directly to a multiplexed [`BridgeStream`].
//!
//! Security & reliability properties:
//! - Concurrent handshakes (bounded to [`MAX_PENDING_HANDSHAKES`], [`HANDSHAKE_TIMEOUT`]
//!   each) prevent a slowloris loopback prober from blocking `WebView2`.
//! - Rejects requests missing `\r\n\r\n`, `Upgrade: websocket`, or valid 256-bit token.
//! - Separate read and write tasks (100% cancel-safe, no partial WS frame corruption).

use std::io;
use std::sync::Arc;
use std::time::Duration;

use anclav_win_bridge::{BridgeStream, BridgeStreamRead};
use rand::RngCore;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::tcp::OwnedWriteHalf;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Semaphore, mpsc, watch};
use tokio::task::JoinHandle;

use crate::ws_frame::{compute_accept_key, read_ws_frame, validate_handshake, write_ws_frame};

const ACCEPT_TIMEOUT: Duration = Duration::from_secs(10);
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(2);
const WS_CLOSE_FLUSH_TIMEOUT: Duration = Duration::from_millis(150);
const MAX_PENDING_HANDSHAKES: usize = 16;
const MAX_HTTP_BYTES: usize = 8 * 1024;

struct AbortOnDrop(JoinHandle<()>);
impl AbortOnDrop {
    fn abort(&self) {
        self.0.abort();
    }
}
impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

async fn wait_true(rx: &mut watch::Receiver<bool>) {
    while !*rx.borrow_and_update() {
        if rx.changed().await.is_err() {
            break;
        }
    }
}

/// Cancellation handle for an active or waiting loopback VNC WebSocket bridge.
#[derive(Debug)]
pub struct ViewWsHandle {
    cancel_tx: watch::Sender<bool>,
    task: JoinHandle<()>,
}

impl ViewWsHandle {
    pub fn is_finished(&self) -> bool {
        self.task.is_finished()
    }

    pub fn close(self) {
        let _ = self.cancel_tx.send(true);
        self.task.abort();
    }
}

impl Drop for ViewWsHandle {
    fn drop(&mut self) {
        let _ = self.cancel_tx.send(true);
        self.task.abort();
    }
}

/// Starts a single-use `ws://127.0.0.1:<port>/<token>` bridge backed by `stream`.
pub async fn start_view_ws(stream: BridgeStream) -> io::Result<(String, ViewWsHandle)> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let port = listener.local_addr()?.port();
    let mut raw = [0u8; 32];
    rand::rng().fill_bytes(&mut raw);
    let token = hex::encode(raw);
    let url = format!("ws://127.0.0.1:{port}/{token}");

    let (cancel_tx, mut cancel_rx) = watch::channel(false);
    let task = tokio::spawn(async move {
        let accepted = accept_authorized(listener, token, &mut cancel_rx).await;
        let Some(tcp) = accepted else {
            stream
                .close(Some("view ws cancelled or timed out".into()))
                .await;
            return;
        };
        let _ = tcp.set_nodelay(true);
        pump_ws_and_bridge(tcp, stream, cancel_rx).await;
    });

    Ok((url, ViewWsHandle { cancel_tx, task }))
}

async fn accept_authorized(
    listener: TcpListener,
    token: String,
    cancel: &mut watch::Receiver<bool>,
) -> Option<TcpStream> {
    let deadline = tokio::time::Instant::now() + ACCEPT_TIMEOUT;
    let token = Arc::new(token);
    let sem = Arc::new(Semaphore::new(MAX_PENDING_HANDSHAKES));
    let (win_tx, mut win_rx) = mpsc::channel::<TcpStream>(1);

    loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            return None;
        }
        tokio::select! {
            () = wait_true(cancel) => return None,
            won = win_rx.recv() => return won,
            accepted = tokio::time::timeout(remaining, listener.accept()) => {
                let Ok(Ok((mut tcp, _))) = accepted else {
                    return None;
                };
                let Ok(permit) = Arc::clone(&sem).try_acquire_owned() else {
                    drop(tcp);
                    continue;
                };
                let tok = Arc::clone(&token);
                let tx = win_tx.clone();
                tokio::spawn(async move {
                    let _permit = permit;
                    let handshake = tokio::time::timeout(
                        HANDSHAKE_TIMEOUT,
                        read_and_validate_ws(&mut tcp, &tok),
                    )
                    .await;
                    if let Ok(Ok(Some((ws_key, subproto)))) = handshake {
                        let accept = compute_accept_key(&ws_key);
                        let mut resp = format!(
                            "HTTP/1.1 101 Switching Protocols\r\n\
                             Upgrade: websocket\r\n\
                             Connection: Upgrade\r\n\
                             Sec-WebSocket-Accept: {accept}\r\n"
                        );
                        if let Some(proto) = subproto {
                            resp.push_str("Sec-WebSocket-Protocol: ");
                            resp.push_str(proto);
                            resp.push_str("\r\n");
                        }
                        resp.push_str("\r\n");
                        if tcp.write_all(resp.as_bytes()).await.is_ok()
                            && tcp.flush().await.is_ok()
                        {
                            let _ = tx.try_send(tcp);
                        }
                    } else {
                        let _ = tcp
                            .write_all(b"HTTP/1.1 403 Forbidden\r\nConnection: close\r\nContent-Length: 0\r\n\r\n")
                            .await;
                    }
                });
            }
        }
    }
}

async fn read_and_validate_ws(
    tcp: &mut TcpStream,
    expected_token: &str,
) -> io::Result<Option<(String, Option<&'static str>)>> {
    let mut buf = Vec::with_capacity(1024);
    let mut tmp = [0u8; 512];
    let mut header_end = None;
    while buf.len() < MAX_HTTP_BYTES {
        let n = tcp.read(&mut tmp).await?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            header_end = Some(pos + 4);
            break;
        }
    }
    let Some(end) = header_end else {
        return Ok(None);
    };
    if buf.len() != end {
        return Ok(None);
    }
    let Ok(req) = std::str::from_utf8(&buf[..end]) else {
        return Ok(None);
    };
    Ok(validate_handshake(req, expected_token))
}

fn spawn_ws_writer(
    mut wr: OwnedWriteHalf,
    mut ws_out_rx: mpsc::Receiver<(u8, Vec<u8>)>,
    mut cancel_wr: watch::Receiver<bool>,
    mut stop_wr: watch::Receiver<bool>,
    stop_wr_tx: watch::Sender<bool>,
) -> AbortOnDrop {
    AbortOnDrop(tokio::spawn(async move {
        loop {
            tokio::select! {
                () = wait_true(&mut cancel_wr) => break,
                () = wait_true(&mut stop_wr) => break,
                frame = ws_out_rx.recv() => match frame {
                    Some((opcode, data)) => {
                        let wrote = tokio::select! {
                            () = wait_true(&mut cancel_wr) => break,
                            () = wait_true(&mut stop_wr) => break,
                            res = write_ws_frame(&mut wr, opcode, &data) => res,
                        };
                        if wrote.is_err() || opcode == 0x8 {
                            break;
                        }
                    }
                    None => break,
                }
            }
        }
        let _ = stop_wr_tx.send(true);
        tokio::select! {
            () = wait_true(&mut cancel_wr) => {}
            _ = wr.shutdown() => {}
        }
    }))
}

fn spawn_daemon_to_ws(
    mut bridge_rx: BridgeStreamRead,
    ws_tx_daemon: mpsc::Sender<(u8, Vec<u8>)>,
    mut cancel_daemon: watch::Receiver<bool>,
    mut stop_daemon_rx: watch::Receiver<bool>,
) -> AbortOnDrop {
    AbortOnDrop(tokio::spawn(async move {
        loop {
            tokio::select! {
                () = wait_true(&mut cancel_daemon) => break,
                () = wait_true(&mut stop_daemon_rx) => break,
                next = bridge_rx.recv() => if let Some(bytes) = next {
                    let sent = tokio::select! {
                        () = wait_true(&mut cancel_daemon) => break,
                        () = wait_true(&mut stop_daemon_rx) => break,
                        res = ws_tx_daemon.send((0x2, bytes)) => res,
                    };
                    if sent.is_err() {
                        break;
                    }
                } else {
                    tokio::select! {
                        () = wait_true(&mut cancel_daemon) => {}
                        () = wait_true(&mut stop_daemon_rx) => {}
                        _ = tokio::time::timeout(
                            WS_CLOSE_FLUSH_TIMEOUT,
                            ws_tx_daemon.send((0x8, Vec::new())),
                        ) => {}
                    }
                    break;
                }
            }
        }
        drop(ws_tx_daemon);
    }))
}

/// Separate read and write tasks ensure `read_ws_frame` is never cancelled mid-frame.
async fn pump_ws_and_bridge(
    tcp: TcpStream,
    stream: BridgeStream,
    mut cancel: watch::Receiver<bool>,
) {
    let (mut rd, wr) = tcp.into_split();
    let (bridge_rx, bridge_tx) = stream.into_split();
    let (ws_out_tx, ws_out_rx) = mpsc::channel::<(u8, Vec<u8>)>(128);
    let (stop_tx, mut stop_rx) = watch::channel(false);

    let mut writer_task = spawn_ws_writer(wr, ws_out_rx, cancel.clone(), stop_rx.clone(), stop_tx.clone());
    let mut daemon_to_ws = spawn_daemon_to_ws(bridge_rx, ws_out_tx.clone(), cancel.clone(), stop_rx.clone());

    let mut frame_buf = Vec::new();
    loop {
        let next = tokio::select! {
            () = wait_true(&mut cancel) => break,
            () = wait_true(&mut stop_rx) => break,
            _ = &mut daemon_to_ws.0 => break,
            res = read_ws_frame(&mut rd, &mut frame_buf) => res,
        };
        match next {
            Ok(Some((opcode, len))) => {
                let payload = &frame_buf[..len];
                match opcode {
                    0x0..=0x2 => {
                        let sent = tokio::select! {
                            () = wait_true(&mut cancel) => break,
                            () = wait_true(&mut stop_rx) => break,
                            _ = &mut daemon_to_ws.0 => break,
                            res = bridge_tx.send(payload.to_vec()) => res,
                        };
                        if sent.is_err() { break; }
                    }
                    0x9 => {
                        let sent = tokio::select! {
                            () = wait_true(&mut cancel) => break,
                            () = wait_true(&mut stop_rx) => break,
                            _ = &mut daemon_to_ws.0 => break,
                            res = ws_out_tx.send((0xA, payload.to_vec())) => res,
                        };
                        if sent.is_err() { break; }
                    }
                    0x8 => {
                        let _ = ws_out_tx.try_send((0x8, Vec::new()));
                        break;
                    }
                    _ => {}
                }
            }
            Ok(None) | Err(_) => break,
        }
    }

    drop(ws_out_tx);
    drop(daemon_to_ws);
    let flushed = tokio::select! {
        biased;
        () = wait_true(&mut cancel) => false,
        res = tokio::time::timeout(WS_CLOSE_FLUSH_TIMEOUT, &mut writer_task.0) => res.is_ok(),
    };
    if !flushed {
        let _ = stop_tx.send(true);
        writer_task.abort();
    }
    let _ = stop_tx.send(true);
    tokio::select! {
        biased;
        () = wait_true(&mut cancel) => {}
        () = bridge_tx.close(None) => {}
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use anclav_win_bridge::{
        BridgeClient, BridgeError, BridgeHandler, Capabilities, HelloAck, HelloReq,
        PROTOCOL_VERSION, ProjectDirty, RpcError, RpcRequest, StreamKind, StreamStarter, serve,
    };
    use super::*;

    struct BurstThenCloseHandler;
    impl BridgeHandler for BurstThenCloseHandler {
        fn on_hello(&self, _req: HelloReq) -> anclav_win_bridge::BoxFuture<'_, Result<HelloAck, BridgeError>> {
            Box::pin(async {
                let capabilities = Capabilities { kvm_available: true, kvm_reason: None, fuse_available: true, engine_version: "0.3.9".into(), arch: "x86_64".into() };
                Ok(HelloAck { protocol: PROTOCOL_VERSION, capabilities, vault_sock_ready: true })
            })
        }
        fn on_rpc(&self, _req: RpcRequest) -> anclav_win_bridge::BoxFuture<'_, Result<serde_json::Value, RpcError>> { Box::pin(async { Ok(serde_json::json!({})) }) }
        fn on_stream(&self, _kind: StreamKind) -> anclav_win_bridge::BoxFuture<'_, Result<StreamStarter, String>> {
            Box::pin(async {
                Ok(Box::new(|s: BridgeStream| {
                    tokio::spawn(async move { let _ = s.send(b"RFB!".to_vec()).await; s.close(None).await; });
                }) as StreamStarter)
            })
        }
        fn on_project_dirty(&self, _d: ProjectDirty) -> anclav_win_bridge::BoxFuture<'_, ()> { Box::pin(async {}) }
    }

    #[tokio::test]
    async fn daemon_close_flushes_buffered_rfb_and_ws_close_frame() {
        let (c2s_w, c2s_r) = tokio::io::duplex(64 * 1024);
        let (s2c_w, s2c_r) = tokio::io::duplex(64 * 1024);
        let (_ev_tx, ev_rx) = mpsc::channel(4);
        let srv = tokio::spawn(serve(c2s_r, s2c_w, Arc::new(BurstThenCloseHandler), ev_rx));
        let hello = HelloReq { protocol: PROTOCOL_VERSION, host_version: "0.3.9".into(), vault_key: None };
        let (client, _ev) = BridgeClient::connect(s2c_r, c2s_w, hello).await.expect("connect");
        let stream = client.open_stream(StreamKind::View { profile_id: "p1".into() }).await.expect("open");
        let (url, _handle) = start_view_ws(stream).await.expect("ws");
        let (port_str, token) = url.strip_prefix("ws://127.0.0.1:").expect("url").split_once('/').expect("parts");
        let mut tcp = TcpStream::connect(("127.0.0.1", port_str.parse::<u16>().expect("port"))).await.expect("tcp");
        let req = format!("GET /{token} HTTP/1.1\r\nHost: 127.0.0.1\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n");
        tcp.write_all(req.as_bytes()).await.expect("handshake write");
        let mut raw = Vec::new();
        tokio::time::timeout(Duration::from_secs(2), tcp.read_to_end(&mut raw)).await.expect("flush").expect("read");
        let end = raw.windows(4).position(|w| w == b"\r\n\r\n").expect("http end") + 4;
        assert_eq!(&raw[end..], &[0x82, 4, b'R', b'F', b'B', b'!', 0x88, 0]);
        client.close();
        let _ = srv.await;
    }
}
