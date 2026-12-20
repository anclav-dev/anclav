#![allow(clippy::expect_used)]

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use serde_json::json;
use tokio::sync::{Notify, Semaphore, mpsc};
use zeroize::Zeroizing;

use crate::host_action::{
    HostAction, HostActionHandler, HostActionOutput, HostActionReq, HostActionSender,
};
use crate::mux::{BridgeClient, BridgeError};
use crate::protocol::{
    Capabilities, Frame, HelloAck, HelloReq, PROTOCOL_VERSION, ProjectDirty, RpcError, RpcRequest,
    RpcResponse, StreamKind,
};
use crate::server::{
    BoxFuture, BridgeHandler, MAX_INFLIGHT_CONTROL_REPLIES, MAX_INFLIGHT_DIRTY, MAX_INFLIGHT_RPCS,
    StreamStarter, send_control_reply, serve,
};

struct LimitHandler {
    release_rpc: Arc<Notify>,
    rpc_entered: Arc<AtomicUsize>,
    rpc_ready: Arc<Notify>,
    dirty_active: Arc<AtomicUsize>,
    dirty_peak: Arc<AtomicUsize>,
    dirty_done: Arc<AtomicUsize>,
    release_dirty: Arc<Notify>,
    action_sender: std::sync::Mutex<Option<HostActionSender>>,
}

impl LimitHandler {
    fn new() -> Self {
        Self {
            release_rpc: Arc::new(Notify::new()),
            rpc_entered: Arc::new(AtomicUsize::new(0)),
            rpc_ready: Arc::new(Notify::new()),
            dirty_active: Arc::new(AtomicUsize::new(0)),
            dirty_peak: Arc::new(AtomicUsize::new(0)),
            dirty_done: Arc::new(AtomicUsize::new(0)),
            release_dirty: Arc::new(Notify::new()),
            action_sender: std::sync::Mutex::new(None),
        }
    }

    fn sender(&self) -> Option<HostActionSender> {
        self.action_sender
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }
}

impl BridgeHandler for LimitHandler {
    fn on_host_action_sender(&self, sender: HostActionSender) {
        *self
            .action_sender
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(sender);
    }

    fn on_hello(&self, _req: HelloReq) -> BoxFuture<'_, Result<HelloAck, BridgeError>> {
        Box::pin(async {
            Ok(HelloAck {
                protocol: PROTOCOL_VERSION,
                capabilities: Capabilities {
                    kvm_available: true,
                    kvm_reason: None,
                    fuse_available: true,
                    engine_version: "0.3.9".into(),
                    arch: "x86_64".into(),
                },
                vault_sock_ready: true,
            })
        })
    }

    fn on_rpc(&self, _req: RpcRequest) -> BoxFuture<'_, Result<serde_json::Value, RpcError>> {
        let entered = Arc::clone(&self.rpc_entered);
        let ready = Arc::clone(&self.rpc_ready);
        let release = Arc::clone(&self.release_rpc);
        Box::pin(async move {
            let n = entered.fetch_add(1, Ordering::SeqCst) + 1;
            if n == MAX_INFLIGHT_RPCS {
                ready.notify_one();
            }
            release.notified().await;
            Ok(json!({ "ok": true }))
        })
    }

    fn on_stream(&self, _kind: StreamKind) -> BoxFuture<'_, Result<StreamStarter, String>> {
        Box::pin(async { Err("unused".into()) })
    }

    fn on_project_dirty(&self, _dirty: ProjectDirty) -> BoxFuture<'_, ()> {
        let active = Arc::clone(&self.dirty_active);
        let peak = Arc::clone(&self.dirty_peak);
        let done = Arc::clone(&self.dirty_done);
        let release = Arc::clone(&self.release_dirty);
        Box::pin(async move {
            let cur = active.fetch_add(1, Ordering::SeqCst) + 1;
            peak.fetch_max(cur, Ordering::SeqCst);
            release.notified().await;
            active.fetch_sub(1, Ordering::SeqCst);
            done.fetch_add(1, Ordering::SeqCst);
        })
    }
}

struct AckHostActions;

impl HostActionHandler for AckHostActions {
    fn handle(&self, _action: HostAction) -> BoxFuture<'_, Result<HostActionOutput, String>> {
        Box::pin(async { Ok(HostActionOutput::Ack) })
    }
}

#[test]
fn clipboard_write_zeroizing_serde_roundtrip() {
    let action = HostAction::ClipboardWrite {
        text: Zeroizing::new("secret-clip-payload".into()),
        ephemeral_ttl_ms: Some(15_000),
    };
    let encoded = serde_json::to_string(&action).expect("serialize");
    let decoded: HostAction = serde_json::from_str(&encoded).expect("deserialize");
    assert_eq!(decoded, action);
}

#[tokio::test]
async fn server_bounds_rpc_and_dirty_while_keeping_ping_and_host_actions_non_blocking() {
    let (c2s_w, c2s_r) = tokio::io::duplex(256 * 1024);
    let (s2c_w, s2c_r) = tokio::io::duplex(256 * 1024);
    let (_ev_tx, ev_rx) = mpsc::channel(8);
    let handler = Arc::new(LimitHandler::new());

    let srv_h = Arc::clone(&handler);
    let server_task = tokio::spawn(async move { serve(c2s_r, s2c_w, srv_h, ev_rx).await });

    let (client, _events) = BridgeClient::connect(s2c_r, c2s_w, test_hello_req()).await.expect("handshake");
    let client = Arc::new(client);
    client.set_host_action_handler(Arc::new(AckHostActions));
    client.ping().await.expect("initial ping");

    // 1. Saturate all MAX_INFLIGHT_RPCS slots.
    let mut rpc_tasks = Vec::with_capacity(MAX_INFLIGHT_RPCS);
    for i in 0..MAX_INFLIGHT_RPCS {
        let c = Arc::clone(&client);
        rpc_tasks.push(tokio::spawn(async move { c.call("slow", json!({ "i": i }), vec![]).await }));
    }
    tokio::time::timeout(Duration::from_secs(3), handler.rpc_ready.notified()).await.expect("rpc slots");

    // 2. Excess RPC immediately returns `busy / too_many_requests` without spawning/blocking.
    let excess = tokio::time::timeout(Duration::from_secs(2), client.call("slow", json!({ "i": 999 }), vec![]))
        .await
        .expect("excess rpc must not hang");
    assert!(matches!(excess, Err(BridgeError::Rpc { ref kind, ref code, .. }) if kind == "busy" && code == "too_many_requests"));

    // 3. Ping and HostActionResult remain non-blocking while RPC slots are saturated.
    tokio::time::timeout(Duration::from_secs(2), client.ping()).await.expect("ping timeout").expect("ping ok");
    let sender = handler.sender().expect("action sender");
    let act = tokio::time::timeout(Duration::from_secs(2), sender.request(HostAction::ClipboardClearEphemeral))
        .await
        .expect("host action timeout")
        .expect("host action ok");
    assert_eq!(act, HostActionOutput::Ack);

    handler.release_rpc.notify_waiters();
    for t in rpc_tasks {
        assert!(t.await.expect("join").is_ok());
    }

    // 4. Burst of 160 ProjectDirty frames stays strictly bounded to MAX_INFLIGHT_DIRTY tasks.
    for i in 0..160 {
        client.notify_project_dirty("p1", format!("proj-{i}")).await.expect("notify dirty");
    }
    tokio::time::timeout(Duration::from_secs(2), client.ping()).await.expect("ping").expect("ok");
    let peak = handler.dirty_peak.load(Ordering::SeqCst);
    assert!(peak <= MAX_INFLIGHT_DIRTY, "peak dirty concurrency {peak} exceeded {MAX_INFLIGHT_DIRTY}");

    // Release active and queued dirty tasks.
    for _ in 0..4 {
        handler.release_dirty.notify_waiters();
        tokio::task::yield_now().await;
    }

    drop(client);
    let _ = server_task.await;
}

#[tokio::test]
async fn send_control_reply_bounds_spawns_drops_excess_pong_and_errors_on_control_saturation() {
    let (out_tx, mut out_rx) = mpsc::channel::<Frame>(1);
    let sem = Arc::new(Semaphore::new(MAX_INFLIGHT_CONTROL_REPLIES));

    // First frame fills the 1-slot outbound channel without consuming any semaphore permit.
    send_control_reply(&out_tx, Frame::Pong(0), &sem).expect("fills channel");
    assert_eq!(sem.available_permits(), MAX_INFLIGHT_CONTROL_REPLIES);

    // Next MAX_INFLIGHT_CONTROL_REPLIES frames spawn bounded tasks holding permits.
    for i in 1..=MAX_INFLIGHT_CONTROL_REPLIES {
        let nonce = u64::try_from(i).expect("u64");
        send_control_reply(&out_tx, Frame::Pong(nonce), &sem).expect("bounded spawn");
    }
    assert_eq!(sem.available_permits(), 0);

    // Saturated Pong is silently dropped without spawning.
    send_control_reply(&out_tx, Frame::Pong(999_999), &sem).expect("excess pong dropped");
    assert_eq!(sem.available_permits(), 0);

    // Saturated non-Pong control reply returns Err so the server closes the bridge.
    let busy_rpc = Frame::RpcResponse(RpcResponse {
        id: 42,
        result: Err(RpcError {
            kind: "busy".into(),
            code: "too_many_requests".into(),
            params: serde_json::Value::Null,
        }),
    });
    assert!(matches!(
        send_control_reply(&out_tx, busy_rpc, &sem),
        Err(BridgeError::Disconnected)
    ));

    // Drain the channel and verify all accepted frames arrive and all permits are released.
    let max_nonce = u64::try_from(MAX_INFLIGHT_CONTROL_REPLIES).expect("u64");
    let mut received = 0usize;
    for _ in 0..=MAX_INFLIGHT_CONTROL_REPLIES {
        let frame = tokio::time::timeout(Duration::from_secs(2), out_rx.recv())
            .await
            .expect("recv timeout")
            .expect("frame");
        assert!(matches!(frame, Frame::Pong(n) if n <= max_nonce));
        received += 1;
    }
    assert_eq!(received, MAX_INFLIGHT_CONTROL_REPLIES + 1);
    assert!(out_rx.try_recv().is_err(), "dropped/rejected frames must not appear");

    // Yield briefly so spawned tasks drop their permits after send completes.
    for _ in 0..10 {
        if sem.available_permits() == MAX_INFLIGHT_CONTROL_REPLIES {
            break;
        }
        tokio::task::yield_now().await;
    }
    assert_eq!(sem.available_permits(), MAX_INFLIGHT_CONTROL_REPLIES);
}

#[test]
fn hello_ack_defaults_vault_sock_ready_true_for_older_peers() {
    let caps = json!({
        "kvm_available": true, "kvm_reason": null, "fuse_available": true,
        "engine_version": "0.3.9", "arch": "x86_64"
    });
    let ack: HelloAck = serde_json::from_value(json!({ "protocol": PROTOCOL_VERSION, "capabilities": caps })).expect("legacy");
    assert!(ack.vault_sock_ready);
    let ack_false: HelloAck = serde_json::from_value(json!({
        "protocol": PROTOCOL_VERSION, "capabilities": caps, "vault_sock_ready": false
    }))
    .expect("explicit false");
    assert!(!ack_false.vault_sock_ready);
}

#[tokio::test]
async fn server_shutdown_does_not_hang_when_outbound_pipe_is_stalled() {
    let (mut c2s_w, c2s_r) = tokio::io::duplex(4096);
    let (s2c_w, mut s2c_r) = tokio::io::duplex(128);
    let (ev_tx, ev_rx) = mpsc::channel(64);
    let server_task = tokio::spawn(serve(c2s_r, s2c_w, Arc::new(LimitHandler::new()), ev_rx));

    let hello = Frame::Hello(HelloReq { protocol: PROTOCOL_VERSION, host_version: "0.3.9-win".into(), vault_key: None });
    crate::codec::write_frame(&mut c2s_w, &hello).await.expect("write hello");
    assert!(matches!(crate::codec::read_frame(&mut s2c_r).await.expect("read ack"), Some(Frame::HelloAck(_))));

    for i in 0..32 {
        let _ = ev_tx.send(crate::mux::BridgeEvent { name: "flood".into(), payload: json!({ "i": i, "pad": "x".repeat(256) }) }).await;
    }
    tokio::time::sleep(Duration::from_millis(20)).await;
    tokio::io::AsyncWriteExt::write_all(&mut c2s_w, &[0xFF; 9]).await.expect("write invalid frame");
    let res = tokio::time::timeout(Duration::from_secs(1), server_task).await.expect("serve() must not hang").expect("join");
    assert!(res.is_err());
    drop(s2c_r);
}

fn test_ack_frame() -> Frame {
    let caps = Capabilities {
        kvm_available: true, kvm_reason: None, fuse_available: true,
        engine_version: "0.3.9".into(), arch: "x86_64".into(),
    };
    Frame::HelloAck(HelloAck { protocol: PROTOCOL_VERSION, capabilities: caps, vault_sock_ready: true })
}

fn test_hello_req() -> HelloReq {
    HelloReq { protocol: PROTOCOL_VERSION, host_version: "0.3.9-win".into(), vault_key: None }
}

#[tokio::test]
async fn dropping_client_unblocks_held_bridge_stream_recv() {
    let (c2s_w, mut c2s_r) = tokio::io::duplex(4096);
    let (mut s2c_w, s2c_r) = tokio::io::duplex(4096);
    let peer = tokio::spawn(async move {
        let Some(Frame::Hello(_)) = crate::codec::read_frame(&mut c2s_r).await.expect("hello") else { return; };
        crate::codec::write_frame(&mut s2c_w, &test_ack_frame()).await.expect("ack");
        let Some(Frame::StreamOpen(open)) = crate::codec::read_frame(&mut c2s_r).await.expect("open") else { return; };
        let opened = Frame::StreamOpened(crate::protocol::StreamOpened { stream_id: open.stream_id, ok: true, error: None });
        crate::codec::write_frame(&mut s2c_w, &opened).await.expect("opened");
        std::future::pending::<()>().await;
    });
    let (client, _ev) = BridgeClient::connect(s2c_r, c2s_w, test_hello_req()).await.expect("connect");
    let stream = client.open_stream(StreamKind::View { profile_id: "p1".into() }).await.expect("stream");
    let (mut stream_rx, _stream_tx) = stream.into_split();
    drop(client);
    assert!(tokio::time::timeout(Duration::from_secs(1), stream_rx.recv()).await.expect("unblocked").is_none());
    peer.abort();
}

#[tokio::test]
async fn calls_fail_fast_when_peer_closes_stdout_with_stdin_open() {
    let (c2s_w, mut c2s_r) = tokio::io::duplex(4096);
    let (mut s2c_w, s2c_r) = tokio::io::duplex(4096);
    let peer = tokio::spawn(async move {
        let Some(Frame::Hello(_)) = crate::codec::read_frame(&mut c2s_r).await.expect("hello") else { return; };
        crate::codec::write_frame(&mut s2c_w, &test_ack_frame()).await.expect("ack");
        drop(s2c_w);
        std::future::pending::<()>().await;
    });
    let (client, mut ev) = BridgeClient::connect(s2c_r, c2s_w, test_hello_req()).await.expect("connect");
    let client = Arc::new(client);
    assert!(tokio::time::timeout(Duration::from_secs(1), ev.recv()).await.expect("eof").is_none());
    assert!(matches!(tokio::time::timeout(Duration::from_secs(1), client.call("ping", json!({}), vec![])).await.expect("call"), Err(BridgeError::Disconnected)));
    assert!(matches!(tokio::time::timeout(Duration::from_secs(1), client.open_stream(StreamKind::View { profile_id: "p1".into() })).await.expect("stream"), Err(BridgeError::Disconnected)));
    assert!(matches!(tokio::time::timeout(Duration::from_secs(1), client.ping()).await.expect("ping"), Err(BridgeError::Disconnected)));
    peer.abort();
}

#[tokio::test]
async fn client_close_wakes_inflight_rpc_and_stream_while_clone_held() {
    let (c2s_w, mut c2s_r) = tokio::io::duplex(4096);
    let (mut s2c_w, s2c_r) = tokio::io::duplex(4096);
    let (rpc_seen_tx, rpc_seen_rx) = tokio::sync::oneshot::channel();
    let (eof_tx, eof_rx) = tokio::sync::oneshot::channel();
    let peer = tokio::spawn(async move {
        let Some(Frame::Hello(_)) = crate::codec::read_frame(&mut c2s_r).await.expect("hello") else { return; };
        crate::codec::write_frame(&mut s2c_w, &test_ack_frame()).await.expect("ack");
        let Some(Frame::StreamOpen(open)) = crate::codec::read_frame(&mut c2s_r).await.expect("open") else { return; };
        let opened = Frame::StreamOpened(crate::protocol::StreamOpened { stream_id: open.stream_id, ok: true, error: None });
        crate::codec::write_frame(&mut s2c_w, &opened).await.expect("opened");
        let Some(Frame::RpcRequest(_)) = crate::codec::read_frame(&mut c2s_r).await.expect("rpc") else { return; };
        let _ = rpc_seen_tx.send(());
        let eof = crate::codec::read_frame(&mut c2s_r).await.expect("eof read").is_none();
        let _ = eof_tx.send(eof);
    });
    let (client, _ev) = BridgeClient::connect(s2c_r, c2s_w, test_hello_req()).await.expect("connect");
    let client = Arc::new(client);
    let held_clone = Arc::clone(&client);
    let (mut stream_rx, _stream_tx) = client.open_stream(StreamKind::View { profile_id: "p1".into() }).await.expect("stream").into_split();
    let c_rpc = Arc::clone(&client);
    let rpc_task = tokio::spawn(async move { c_rpc.call("hang", json!({}), vec![]).await });
    tokio::time::timeout(Duration::from_secs(1), rpc_seen_rx).await.expect("rpc seen").expect("ok");

    client.close();
    assert!(matches!(tokio::time::timeout(Duration::from_secs(1), rpc_task).await.expect("rpc woke").expect("join"), Err(BridgeError::Disconnected)));
    assert!(tokio::time::timeout(Duration::from_secs(1), stream_rx.recv()).await.expect("stream woke").is_none());
    assert!(tokio::time::timeout(Duration::from_secs(1), eof_rx).await.expect("peer eof").expect("ok"));
    drop(held_clone);
    let _ = peer.await;
}

#[tokio::test]
async fn connect_with_handler_handles_immediate_host_action_after_hello_ack() {
    let (c2s_w, mut c2s_r) = tokio::io::duplex(4096);
    let (mut s2c_w, s2c_r) = tokio::io::duplex(4096);
    let (resp_tx, resp_rx) = tokio::sync::oneshot::channel();
    let peer = tokio::spawn(async move {
        let Some(Frame::Hello(_)) = crate::codec::read_frame(&mut c2s_r).await.expect("hello") else { return; };
        crate::codec::write_frame(&mut s2c_w, &test_ack_frame()).await.expect("ack");
        let immediate = Frame::HostAction(HostActionReq { id: 7, action: HostAction::ClipboardClearEphemeral });
        crate::codec::write_frame(&mut s2c_w, &immediate).await.expect("immediate host action");
        if let Some(Frame::HostActionResult(resp)) = crate::codec::read_frame(&mut c2s_r).await.expect("result") {
            let _ = resp_tx.send(resp);
        }
    });
    let (client, _ev) = BridgeClient::connect_with_handler(
        s2c_r, c2s_w, test_hello_req(), Some(Arc::new(AckHostActions)),
    )
    .await
    .expect("connect_with_handler");
    let resp = tokio::time::timeout(Duration::from_secs(2), resp_rx).await.expect("resp timeout").expect("resp");
    assert_eq!(resp.id, 7);
    assert!(resp.ok);
    assert_eq!(resp.output, Some(HostActionOutput::Ack));
    assert!(resp.error.is_none());
    drop(client);
    let _ = peer.await;
}
