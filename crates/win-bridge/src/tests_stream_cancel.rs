#![allow(clippy::expect_used)]

use std::sync::Arc;
use std::time::Duration;

use tokio::sync::{mpsc, watch};

use crate::codec::{read_frame, write_frame};
use crate::mux::{BridgeClient, BridgeError};
use crate::protocol::{
    Capabilities, Frame, HelloAck, HelloReq, PROTOCOL_VERSION, ProjectDirty, RpcError, RpcRequest,
    StreamKind, StreamOpened,
};
use crate::server::{BoxFuture, BridgeHandler, MAX_OPEN_STREAMS, StreamStarter, serve};

struct GatedStreamHandler {
    release_rx: watch::Receiver<bool>,
    entered_tx: mpsc::UnboundedSender<()>,
    closed_tx: mpsc::UnboundedSender<()>,
}

impl BridgeHandler for GatedStreamHandler {
    fn on_hello(&self, _req: HelloReq) -> BoxFuture<'_, Result<HelloAck, BridgeError>> {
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

    fn on_rpc(&self, _req: RpcRequest) -> BoxFuture<'_, Result<serde_json::Value, RpcError>> {
        Box::pin(async { Ok(serde_json::json!({})) })
    }

    fn on_stream(&self, _kind: StreamKind) -> BoxFuture<'_, Result<StreamStarter, String>> {
        let mut release_rx = self.release_rx.clone();
        let entered_tx = self.entered_tx.clone();
        let closed_tx = self.closed_tx.clone();
        Box::pin(async move {
            let _ = entered_tx.send(());
            while !*release_rx.borrow_and_update() {
                if release_rx.changed().await.is_err() {
                    return Err("shutdown".into());
                }
            }
            let starter: StreamStarter = Box::new(move |mut stream| {
                tokio::spawn(async move {
                    while let Some(chunk) = stream.recv().await {
                        if stream.send(chunk).await.is_err() {
                            break;
                        }
                    }
                    drop(stream);
                    let _ = closed_tx.send(());
                });
            });
            Ok(starter)
        })
    }

    fn on_project_dirty(&self, _dirty: ProjectDirty) -> BoxFuture<'_, ()> {
        Box::pin(async {})
    }
}

fn test_hello_req() -> HelloReq {
    HelloReq {
        protocol: PROTOCOL_VERSION,
        host_version: "0.3.9-win".into(),
        vault_key: None,
    }
}

fn test_ack_frame() -> Frame {
    let capabilities = Capabilities {
        kvm_available: true,
        kvm_reason: None,
        fuse_available: true,
        engine_version: "0.3.9".into(),
        arch: "x86_64".into(),
    };
    Frame::HelloAck(HelloAck {
        protocol: PROTOCOL_VERSION,
        capabilities,
        vault_sock_ready: true,
    })
}

#[tokio::test]
async fn cancelled_open_stream_closes_server_stream_and_frees_slots() {
    let (c2s_w, c2s_r) = tokio::io::duplex(256 * 1024);
    let (s2c_w, s2c_r) = tokio::io::duplex(256 * 1024);
    let (_ev_tx, ev_rx) = mpsc::channel(8);
    let (release_tx, release_rx) = watch::channel(false);
    let (entered_tx, mut entered_rx) = mpsc::unbounded_channel();
    let (closed_tx, mut closed_rx) = mpsc::unbounded_channel();

    let handler = Arc::new(GatedStreamHandler {
        release_rx,
        entered_tx,
        closed_tx,
    });
    let server_task = tokio::spawn(serve(c2s_r, s2c_w, handler, ev_rx));
    let (client, _events) = BridgeClient::connect(s2c_r, c2s_w, test_hello_req())
        .await
        .expect("connect");
    let client = Arc::new(client);

    // Fill all MAX_OPEN_STREAMS slots with in-flight open_stream futures.
    let mut pending = Vec::with_capacity(MAX_OPEN_STREAMS);
    for i in 0..MAX_OPEN_STREAMS {
        let c = Arc::clone(&client);
        pending.push(tokio::spawn(async move {
            c.open_stream(StreamKind::View {
                profile_id: format!("p-{i}"),
            })
            .await
        }));
    }
    for _ in 0..MAX_OPEN_STREAMS {
        tokio::time::timeout(Duration::from_secs(2), entered_rx.recv())
            .await
            .expect("server on_stream entered timeout")
            .expect("entered channel open");
    }

    // Cancel/drop every in-flight open_stream future before server on_stream completes.
    for task in pending {
        task.abort();
        let _ = task.await;
    }

    // Now let every server on_stream complete asynchronously.
    let _ = release_tx.send(true);
    for _ in 0..MAX_OPEN_STREAMS {
        tokio::time::timeout(Duration::from_secs(2), closed_rx.recv())
            .await
            .expect("cancelled server stream must close promptly")
            .expect("closed channel open");
    }

    // Every MAX_OPEN_STREAMS slot must now be free for fresh streams.
    let mut fresh = tokio::time::timeout(
        Duration::from_secs(2),
        client.open_stream(StreamKind::View {
            profile_id: "fresh".into(),
        }),
    )
    .await
    .expect("fresh open timeout")
    .expect("MAX_OPEN_STREAMS slots must not leak");
    fresh.send(b"ping".to_vec()).await.expect("send");
    let echoed = tokio::time::timeout(Duration::from_secs(2), fresh.recv())
        .await
        .expect("echo timeout")
        .expect("echo bytes");
    assert_eq!(echoed, b"ping");
    fresh.close(None).await;

    client.close();
    let _ = server_task.await;
}

#[tokio::test]
async fn late_stream_opened_sends_stream_close_only_when_ok() {
    let (c2s_w, mut c2s_r) = tokio::io::duplex(4096);
    let (mut s2c_w, s2c_r) = tokio::io::duplex(4096);
    let (peer_done_tx, peer_done_rx) = tokio::sync::oneshot::channel();
    let (peer_hold_tx, peer_hold_rx) = tokio::sync::oneshot::channel::<()>();

    let peer = tokio::spawn(async move {
        let Some(Frame::Hello(_)) = read_frame(&mut c2s_r).await.expect("hello") else {
            return;
        };
        write_frame(&mut s2c_w, &test_ack_frame())
            .await
            .expect("ack");

        // Late/unmatched ok=true must provoke Frame::StreamClose.
        let late_ok = Frame::StreamOpened(StreamOpened {
            stream_id: 99,
            ok: true,
            error: None,
        });
        write_frame(&mut s2c_w, &late_ok).await.expect("late ok");
        let close = tokio::time::timeout(Duration::from_secs(1), read_frame(&mut c2s_r))
            .await
            .expect("close timeout")
            .expect("read close")
            .expect("close frame");
        assert!(
            matches!(close, Frame::StreamClose { stream_id: 99, .. }),
            "expected StreamClose for 99, got {close:?}"
        );

        // Late/unmatched ok=false must NOT provoke Frame::StreamClose.
        let late_err = Frame::StreamOpened(StreamOpened {
            stream_id: 100,
            ok: false,
            error: Some("already rejected".into()),
        });
        write_frame(&mut s2c_w, &late_err).await.expect("late err");
        // FIFO barrier: once client receives this event, `late_err` was already dispatched.
        let barrier = Frame::Event {
            name: "sync".into(),
            payload: serde_json::Value::Null,
        };
        write_frame(&mut s2c_w, &barrier).await.expect("barrier");
        let next = tokio::time::timeout(Duration::from_secs(1), read_frame(&mut c2s_r))
            .await
            .expect("ping timeout")
            .expect("read ping")
            .expect("ping frame");
        assert!(
            matches!(next, Frame::Ping(_)),
            "expected Ping after ok=false, got {next:?}"
        );
        if let Frame::Ping(nonce) = next {
            write_frame(&mut s2c_w, &Frame::Pong(nonce))
                .await
                .expect("pong");
        }
        let _ = peer_done_tx.send(());
        let _ = peer_hold_rx.await;
    });

    let (client, mut events) = BridgeClient::connect(s2c_r, c2s_w, test_hello_req())
        .await
        .expect("connect");
    let ev = tokio::time::timeout(Duration::from_secs(1), events.recv())
        .await
        .expect("barrier timeout")
        .expect("barrier event");
    assert_eq!(ev.name, "sync");
    tokio::time::timeout(Duration::from_secs(1), client.ping())
        .await
        .expect("client ping timeout")
        .expect("client ping ok");
    tokio::time::timeout(Duration::from_secs(1), peer_done_rx)
        .await
        .expect("peer done timeout")
        .expect("peer ok");
    let _ = peer_hold_tx.send(());
    client.close();
    let _ = peer.await;
}

struct HalfCloseHandler;

impl BridgeHandler for HalfCloseHandler {
    fn on_hello(&self, _req: HelloReq) -> BoxFuture<'_, Result<HelloAck, BridgeError>> {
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

    fn on_rpc(&self, _req: RpcRequest) -> BoxFuture<'_, Result<serde_json::Value, RpcError>> {
        Box::pin(async { Ok(serde_json::json!({})) })
    }

    fn on_stream(&self, _kind: StreamKind) -> BoxFuture<'_, Result<StreamStarter, String>> {
        Box::pin(async {
            Ok(Box::new(|mut s: crate::stream::BridgeStream| {
                tokio::spawn(async move {
                    let mut body = Vec::new();
                    while let Some(chunk) = s.recv().await {
                        body.extend_from_slice(&chunk);
                    }
                    if s.is_half_closed() {
                        let _ = s.send([b"ACK:".as_slice(), &body].concat()).await;
                    }
                    s.close(None).await;
                });
            }) as StreamStarter)
        })
    }

    fn on_project_dirty(&self, _d: ProjectDirty) -> BoxFuture<'_, ()> {
        Box::pin(async {})
    }
}

#[tokio::test]
async fn codec_roundtrip_and_half_close_preserves_reverse_response() {
    let (mut w, mut r) = tokio::io::duplex(256);
    let half = Frame::StreamHalfClose { stream_id: 7 };
    write_frame(&mut w, &half).await.expect("write half_close");
    assert_eq!(read_frame(&mut r).await.expect("read").expect("frame"), half);
    assert!(write_frame(&mut w, &Frame::StreamHalfClose { stream_id: 0 }).await.is_err());

    let (c2s_w, c2s_r) = tokio::io::duplex(4096);
    let (s2c_w, s2c_r) = tokio::io::duplex(4096);
    let (_ev_tx, ev_rx) = mpsc::channel(4);
    let srv = tokio::spawn(serve(c2s_r, s2c_w, Arc::new(HalfCloseHandler), ev_rx));
    let (client, _ev) = BridgeClient::connect(s2c_r, c2s_w, test_hello_req())
        .await
        .expect("connect");
    let kind = StreamKind::PortForward { profile_id: "p1".into(), guest_port: 80 };
    let (mut rx, tx) = client.open_stream(kind).await.expect("open").into_split();
    tx.send(b"REQ".to_vec()).await.expect("send");
    tx.half_close().await.expect("half_close");
    let reply = tokio::time::timeout(Duration::from_secs(1), rx.recv())
        .await
        .expect("reply")
        .expect("bytes");
    assert_eq!(reply, b"ACK:REQ");
    assert!(tokio::time::timeout(Duration::from_secs(1), rx.recv()).await.expect("eof").is_none());
    assert!(!rx.is_half_closed());
    tx.close(None).await;
    client.close();
    let _ = srv.await;
}

#[tokio::test]
async fn send_stream_close_delivers_when_outbound_queue_is_full() {
    let (tx, mut rx) = mpsc::channel::<Frame>(2);
    tx.try_send(Frame::Ping(1)).expect("fill slot 1");
    tx.try_send(Frame::Ping(2)).expect("fill slot 2");

    // Channel is 100% saturated; send_stream_close must deliver via its bounded fallback task.
    let expected = Frame::StreamClose {
        stream_id: 42,
        reason: Some("queue saturated".into()),
    };
    crate::stream::send_stream_close(&tx, expected.clone());
    tokio::task::yield_now().await;

    assert_eq!(rx.recv().await, Some(Frame::Ping(1)));
    assert_eq!(rx.recv().await, Some(Frame::Ping(2)));
    let close = tokio::time::timeout(Duration::from_secs(1), rx.recv())
        .await
        .expect("fallback StreamClose timeout")
        .expect("StreamClose frame");
    assert_eq!(close, expected);
}

#[tokio::test]
async fn cancelled_stream_write_close_still_delivers_stream_close_via_drop() {
    let (tx, mut rx) = mpsc::channel::<Frame>(1);
    tx.try_send(Frame::Ping(7)).expect("saturate outbound");
    let (_in_tx, in_rx) = mpsc::channel(1);
    let streams = Arc::new(std::sync::Mutex::new(std::collections::HashMap::new()));
    let (_rx, write) = crate::stream::BridgeStream::new(55, tx, in_rx, streams).into_split();

    let close_fut = write.close(Some("graceful".into()));
    let timed_out = tokio::time::timeout(Duration::from_millis(20), close_fut).await;
    assert!(timed_out.is_err(), "close() should block while outbound is full");
    tokio::task::yield_now().await;

    assert_eq!(rx.recv().await, Some(Frame::Ping(7)));
    let close = tokio::time::timeout(Duration::from_secs(1), rx.recv())
        .await
        .expect("drop fallback StreamClose timeout")
        .expect("StreamClose frame");
    assert!(matches!(close, Frame::StreamClose { stream_id: 55, .. }));
}
