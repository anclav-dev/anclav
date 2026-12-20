//! Unit tests for `tcp_forward` half-close symmetry and zero-stall mutual half-close.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anclav_win_bridge::{
    BridgeError, BridgeHandler, Capabilities, HelloAck, HelloReq, PROTOCOL_VERSION, ProjectDirty,
    RpcError, RpcRequest, StreamStarter, serve,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::{mpsc, oneshot};

use super::*;

type StreamCb = Arc<dyn Fn(BridgeStream) + Send + Sync>;

struct TestHandler {
    on_stream: StreamCb,
}

impl BridgeHandler for TestHandler {
    fn on_hello(&self, _req: HelloReq) -> anclav_win_bridge::BoxFuture<'_, Result<HelloAck, BridgeError>> {
        Box::pin(async {
            let capabilities = Capabilities {
                kvm_available: true,
                kvm_reason: None,
                fuse_available: true,
                engine_version: "0.3.9".into(),
                arch: "x86_64".into(),
            };
            Ok(HelloAck {
                protocol: PROTOCOL_VERSION,
                capabilities,
                vault_sock_ready: true,
            })
        })
    }

    fn on_rpc(&self, _req: RpcRequest) -> anclav_win_bridge::BoxFuture<'_, Result<serde_json::Value, RpcError>> {
        Box::pin(async { Ok(serde_json::json!({})) })
    }

    fn on_stream(&self, _kind: StreamKind) -> anclav_win_bridge::BoxFuture<'_, Result<StreamStarter, String>> {
        let cb = Arc::clone(&self.on_stream);
        Box::pin(async move { Ok(Box::new(move |s: BridgeStream| cb(s)) as StreamStarter) })
    }

    fn on_project_dirty(&self, _d: ProjectDirty) -> anclav_win_bridge::BoxFuture<'_, ()> {
        Box::pin(async {})
    }
}

async fn start_test_forward(
    on_stream: impl Fn(BridgeStream) + Send + Sync + 'static,
) -> (LoopbackForwardHandle, Arc<BridgeClient>, JoinHandle<Result<(), BridgeError>>) {
    let (c2s_w, c2s_r) = tokio::io::duplex(64 * 1024);
    let (s2c_w, s2c_r) = tokio::io::duplex(64 * 1024);
    let (_ev_tx, ev_rx) = mpsc::channel(4);
    let handler = Arc::new(TestHandler { on_stream: Arc::new(on_stream) });
    let srv = tokio::spawn(serve(c2s_r, s2c_w, handler, ev_rx));
    let hello = HelloReq { protocol: PROTOCOL_VERSION, host_version: "0.3.9".into(), vault_key: None };
    let (client, _ev) = BridgeClient::connect(s2c_r, c2s_w, hello).await.expect("connect");
    let client = Arc::new(client);
    let fwd = start_loopback_forward(
        Arc::clone(&client),
        StreamKind::PortForward { profile_id: "p1".into(), guest_port: 8080 },
    )
    .await
    .expect("forward");
    (fwd, client, srv)
}

#[tokio::test]
async fn tcp_half_close_delivers_full_response_after_client_shutdown() {
    let (fwd, client, srv) = start_test_forward(|mut s| {
        tokio::spawn(async move {
            let mut req = Vec::new();
            while let Some(chunk) = s.recv().await {
                req.extend_from_slice(&chunk);
            }
            if s.is_half_closed() {
                let _ = s.send([b"HTTP/1.0 200 OK\r\n\r\n".as_slice(), &req].concat()).await;
            }
            s.close(None).await;
        });
    })
    .await;

    assert!(!fwd.is_finished());
    let mut tcp = TcpStream::connect(("127.0.0.1", fwd.port())).await.expect("tcp");
    tcp.write_all(b"GET /").await.expect("write");
    tcp.shutdown().await.expect("half-close");
    let mut resp = Vec::new();
    tokio::time::timeout(Duration::from_secs(2), tcp.read_to_end(&mut resp))
        .await
        .expect("read timeout")
        .expect("read ok");
    assert_eq!(resp, b"HTTP/1.0 200 OK\r\n\r\nGET /");
    assert!(!fwd.is_finished());

    fwd.close();
    client.close();
    let _ = srv.await;
}

#[tokio::test]
async fn tcp_server_half_close_preserves_client_upload() {
    let (upload_tx, upload_rx) = oneshot::channel::<Vec<u8>>();
    let upload_slot = Arc::new(Mutex::new(Some(upload_tx)));

    let (fwd, client, srv) = start_test_forward(move |mut s| {
        let slot = Arc::clone(&upload_slot);
        tokio::spawn(async move {
            let _ = s.send(b"READY\n".to_vec()).await;
            let _ = s.half_close().await;
            let mut body = Vec::new();
            while let Some(chunk) = s.recv().await {
                body.extend_from_slice(&chunk);
            }
            if let Some(tx) = slot.lock().expect("lock").take() {
                let _ = tx.send(body);
            }
            s.close(None).await;
        });
    })
    .await;

    let tcp = TcpStream::connect(("127.0.0.1", fwd.port())).await.expect("tcp");
    let (mut rd, mut wr) = tcp.into_split();

    let mut banner = Vec::new();
    tokio::time::timeout(Duration::from_secs(2), rd.read_to_end(&mut banner))
        .await
        .expect("banner timeout")
        .expect("banner read");
    assert_eq!(banner, b"READY\n");

    wr.write_all(b"UPLOAD-AFTER-SERVER-HALF-CLOSE").await.expect("upload write");
    wr.shutdown().await.expect("upload shutdown");

    let uploaded = tokio::time::timeout(Duration::from_secs(2), upload_rx)
        .await
        .expect("upload timeout")
        .expect("upload recv");
    assert_eq!(uploaded, b"UPLOAD-AFTER-SERVER-HALF-CLOSE");

    fwd.close();
    client.close();
    let _ = srv.await;
}

#[tokio::test]
async fn tcp_mutual_half_close_finishes_without_drain_stall() {
    let (closed_tx, closed_rx) = oneshot::channel::<()>();
    let closed_slot = Arc::new(Mutex::new(Some(closed_tx)));

    let (fwd, client, srv) = start_test_forward(move |s| {
        let slot = Arc::clone(&closed_slot);
        tokio::spawn(async move {
            let (mut rx, tx) = s.into_split();
            let mut req = Vec::new();
            while let Some(chunk) = rx.recv().await {
                req.extend_from_slice(&chunk);
            }
            if rx.is_half_closed() {
                let _ = tx.send([b"ECHO:".as_slice(), &req].concat()).await;
                let _ = tx.half_close().await;
                // Wait for peer's StreamClose; would deadlock for 3s if tcp_forward stalled.
                rx.wait_closed().await;
            }
            tx.close(None).await;
            if let Some(done) = slot.lock().expect("lock").take() {
                let _ = done.send(());
            }
        });
    })
    .await;

    let mut tcp = TcpStream::connect(("127.0.0.1", fwd.port())).await.expect("tcp");
    tcp.write_all(b"PING").await.expect("write");
    let started = Instant::now();
    tcp.shutdown().await.expect("client half-close");

    let mut resp = Vec::new();
    tokio::time::timeout(Duration::from_millis(500), tcp.read_to_end(&mut resp))
        .await
        .expect("read stalled")
        .expect("read ok");
    assert_eq!(resp, b"ECHO:PING");

    tokio::time::timeout(Duration::from_millis(500), closed_rx)
        .await
        .expect("mutual half-close stalled on server wait_closed")
        .expect("closed signal");
    assert!(
        started.elapsed() < Duration::from_millis(500),
        "mutual half-close took {:?} (expected < 500ms)",
        started.elapsed()
    );

    fwd.close();
    client.close();
    let _ = srv.await;
}

async fn start_pump_pair(
    idle_timeout: Duration,
    on_stream: impl Fn(BridgeStream) + Send + Sync + 'static,
) -> (TcpStream, JoinHandle<()>, Arc<BridgeClient>, JoinHandle<Result<(), BridgeError>>) {
    let (c2s_w, c2s_r) = tokio::io::duplex(64 * 1024);
    let (s2c_w, s2c_r) = tokio::io::duplex(64 * 1024);
    let (_ev_tx, ev_rx) = mpsc::channel(4);
    let handler = Arc::new(TestHandler { on_stream: Arc::new(on_stream) });
    let srv = tokio::spawn(serve(c2s_r, s2c_w, handler, ev_rx));
    let hello = HelloReq { protocol: PROTOCOL_VERSION, host_version: "0.3.9".into(), vault_key: None };
    let (client, _ev) = BridgeClient::connect(s2c_r, c2s_w, hello).await.expect("connect");
    let client = Arc::new(client);

    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    let connect_fut = TcpStream::connect(addr);
    let (client_tcp, accepted) = tokio::join!(connect_fut, listener.accept());
    let client_tcp = client_tcp.expect("connect tcp");
    let (server_tcp, _) = accepted.expect("accept tcp");

    let stream = client
        .open_stream(StreamKind::PortForward { profile_id: "p1".into(), guest_port: 8080 })
        .await
        .expect("open stream");
    let (cancel_tx, cancel_rx) = watch::channel(false);
    let pump = tokio::spawn(async move {
        let _keep_cancel = cancel_tx;
        pump_tcp_and_bridge(server_tcp, stream, cancel_rx, idle_timeout).await;
    });
    (client_tcp, pump, client, srv)
}

#[tokio::test]
async fn tcp_half_close_resets_idle_timeout_across_slow_chunks() {
    let idle = Duration::from_millis(120);
    let (mut tcp, pump, client, srv) = start_pump_pair(idle, |mut s| {
        tokio::spawn(async move {
            while s.recv().await.is_some() {}
            if s.is_half_closed() {
                // Stream 4 chunks spaced 60ms apart (240ms total > 120ms idle timeout).
                for i in 0..4u8 {
                    tokio::time::sleep(Duration::from_millis(60)).await;
                    let _ = s.send(vec![b'A' + i]).await;
                }
            }
            s.close(None).await;
        });
    })
    .await;

    tcp.write_all(b"REQ").await.expect("write");
    tcp.shutdown().await.expect("half-close");

    let mut resp = Vec::new();
    tokio::time::timeout(Duration::from_secs(2), tcp.read_to_end(&mut resp))
        .await
        .expect("read timeout")
        .expect("read ok");
    assert_eq!(resp, b"ABCD");
    tokio::time::timeout(Duration::from_secs(1), pump)
        .await
        .expect("pump join timeout")
        .expect("pump ok");
    client.close();
    let _ = srv.await;
}

#[tokio::test]
async fn tcp_half_close_stalled_peer_exits_on_idle_timeout() {
    let idle = Duration::from_millis(100);
    let (hold_tx, hold_rx) = oneshot::channel::<()>();
    let hold_slot = Arc::new(Mutex::new(Some(hold_rx)));

    let (mut tcp, pump, client, srv) = start_pump_pair(idle, move |mut s| {
        let slot = Arc::clone(&hold_slot);
        tokio::spawn(async move {
            while s.recv().await.is_some() {}
            // Stall silently after client half-close until released.
            let rx = slot.lock().expect("lock").take();
            if let Some(rx) = rx {
                let _ = rx.await;
            }
            s.close(None).await;
        });
    })
    .await;

    tcp.write_all(b"REQ").await.expect("write");
    let started = Instant::now();
    tcp.shutdown().await.expect("half-close");

    let mut resp = Vec::new();
    tokio::time::timeout(Duration::from_secs(1), tcp.read_to_end(&mut resp))
        .await
        .expect("stalled peer must time out via idle timeout")
        .expect("read ok");
    assert!(resp.is_empty());
    tokio::time::timeout(Duration::from_secs(1), pump)
        .await
        .expect("pump must exit on idle timeout")
        .expect("pump ok");
    assert!(
        started.elapsed() >= Duration::from_millis(80),
        "exited before idle timeout: {:?}",
        started.elapsed()
    );

    let _ = hold_tx.send(());
    client.close();
    let _ = srv.await;
}
