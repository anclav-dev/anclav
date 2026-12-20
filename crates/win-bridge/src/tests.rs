use std::sync::Arc;

use serde_json::json;
use tokio::sync::{Mutex, mpsc};
use zeroize::Zeroizing;

use crate::codec::{CodecError, read_frame, write_frame};
use crate::host_action::{
    FileDialogKind, HostAction, HostActionHandler, HostActionOutput, HostActionSender,
};
use crate::mux::{BridgeClient, BridgeError, BridgeEvent};
use crate::protocol::{
    Capabilities, Frame, HelloAck, HelloReq, PROTOCOL_VERSION, ProjectDirty, RpcError, RpcRequest,
    StreamKind, VaultKeyMaterial,
};
use crate::server::{BoxFuture, BridgeHandler, StreamStarter, serve};
use crate::MAX_FRAME_BYTES;

struct TestHandler {
    received_key: Mutex<Option<Vec<u8>>>,
    dirty_log: Mutex<Vec<ProjectDirty>>,
    action_sender: std::sync::Mutex<Option<HostActionSender>>,
}

impl TestHandler {
    fn new() -> Self {
        Self {
            received_key: Mutex::new(None),
            dirty_log: Mutex::new(Vec::new()),
            action_sender: std::sync::Mutex::new(None),
        }
    }

    fn action_sender(&self) -> Option<HostActionSender> {
        self.action_sender
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }
}

impl BridgeHandler for TestHandler {
    fn on_host_action_sender(&self, sender: HostActionSender) {
        *self
            .action_sender
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(sender);
    }

    fn on_hello(&self, req: HelloReq) -> BoxFuture<'_, Result<HelloAck, BridgeError>> {
        Box::pin(async move {
            *self.received_key.lock().await = req.vault_key.map(|k| k.as_bytes().to_vec());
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

    fn on_rpc(&self, req: RpcRequest) -> BoxFuture<'_, Result<serde_json::Value, RpcError>> {
        Box::pin(async move {
            match req.command.as_str() {
                "echo" => Ok(req.args),
                "fail" => Err(RpcError {
                    kind: "invalid".into(),
                    code: "bad_input".into(),
                    params: json!({ "field": "name" }),
                }),
                other => Err(RpcError {
                    kind: "failed".into(),
                    code: "unknown_command".into(),
                    params: json!({ "command": other }),
                }),
            }
        })
    }

    fn on_stream(&self, kind: StreamKind) -> BoxFuture<'_, Result<StreamStarter, String>> {
        Box::pin(async move {
            if let StreamKind::View { ref profile_id } = kind
                && profile_id == "denied"
            {
                return Err("profile stopped".into());
            }
            let starter: StreamStarter = Box::new(move |mut stream| {
                tokio::spawn(async move {
                    while let Some(chunk) = stream.recv().await {
                        let mut reply = chunk;
                        reply.reverse();
                        if stream.send(reply).await.is_err() {
                            break;
                        }
                    }
                });
            });
            Ok(starter)
        })
    }

    fn on_project_dirty(&self, dirty: ProjectDirty) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            self.dirty_log.lock().await.push(dirty);
        })
    }
}

#[test]
fn vault_key_debug_is_redacted() {
    let key = VaultKeyMaterial::new(b"top-secret-master-key".to_vec());
    let dbg = format!("{key:?}");
    assert!(dbg.contains("redacted"));
    assert!(!dbg.contains("top-secret"));
}

#[tokio::test]
async fn codec_rejects_oversized_frame() {
    let (mut client, mut server) = tokio::io::duplex(64);
    let mut bad_header = [0u8; 9];
    bad_header[0] = 8; // StreamData
    bad_header[1..5].copy_from_slice(&1u32.to_be_bytes());
    let too_big = u32::try_from(MAX_FRAME_BYTES + 1).expect("fits in u32");
    bad_header[5..9].copy_from_slice(&too_big.to_be_bytes());

    tokio::io::AsyncWriteExt::write_all(&mut client, &bad_header)
        .await
        .expect("write bad header");
    let err = read_frame(&mut server).await.expect_err("must reject");
    assert!(matches!(err, CodecError::FrameTooLarge { .. }));
}

#[tokio::test]
async fn codec_roundtrip_hello_without_and_with_key() {
    let (mut w, mut r) = tokio::io::duplex(1024);
    let with_key = Frame::Hello(HelloReq {
        protocol: PROTOCOL_VERSION,
        host_version: "0.3.9".into(),
        vault_key: Some(VaultKeyMaterial::new(vec![0xAA, 0xBB, 0xCC, 0xDD])),
    });
    write_frame(&mut w, &with_key).await.expect("write");
    let got = read_frame(&mut r).await.expect("read").expect("frame");
    assert_eq!(got, with_key);

    let no_key = Frame::Hello(HelloReq {
        protocol: PROTOCOL_VERSION,
        host_version: "0.3.9".into(),
        vault_key: None,
    });
    write_frame(&mut w, &no_key).await.expect("write");
    let got2 = read_frame(&mut r).await.expect("read").expect("frame");
    assert_eq!(got2, no_key);
}

#[tokio::test]
async fn full_mux_rpc_events_streams_and_dirty() {
    let (c2s_w, c2s_r) = tokio::io::duplex(64 * 1024);
    let (s2c_w, s2c_r) = tokio::io::duplex(64 * 1024);
    let (ev_tx, ev_rx) = mpsc::channel(16);
    let handler = Arc::new(TestHandler::new());

    let server_handler = Arc::clone(&handler);
    let server_task = tokio::spawn(async move { serve(c2s_r, s2c_w, server_handler, ev_rx).await });

    let (client, mut client_events) = BridgeClient::connect(
        s2c_r,
        c2s_w,
        HelloReq {
            protocol: PROTOCOL_VERSION,
            host_version: "0.3.9-win".into(),
            vault_key: Some(VaultKeyMaterial::new(vec![1, 2, 3, 4])),
        },
    )
    .await
    .expect("handshake");

    assert!(client.ack().capabilities.kvm_available);
    assert_eq!(
        *handler.received_key.lock().await,
        Some(vec![1, 2, 3, 4])
    );

    // Parallel RPC calls
    let (r1, r2, r3) = tokio::join!(
        client.call("echo", json!({"n": 1}), vec![]),
        client.call("echo", json!({"n": 2}), vec![]),
        client.call("fail", json!({}), vec![]),
    );
    assert_eq!(r1.expect("r1"), json!({"n": 1}));
    assert_eq!(r2.expect("r2"), json!({"n": 2}));
    assert!(matches!(
        r3,
        Err(BridgeError::Rpc { ref kind, ref code, .. }) if kind == "invalid" && code == "bad_input"
    ));

    // Heartbeat ping
    client.ping().await.expect("ping");

    // Push event
    ev_tx
        .send(BridgeEvent {
            name: "proxy-check".into(),
            payload: json!({"ok": true}),
        })
        .await
        .expect("send event");
    let ev = client_events.recv().await.expect("recv event");
    assert_eq!(ev.name, "proxy-check");
    assert_eq!(ev.payload, json!({"ok": true}));

    // Rejected stream
    let denied = client
        .open_stream(StreamKind::View {
            profile_id: "denied".into(),
        })
        .await;
    assert!(matches!(denied, Err(BridgeError::StreamRejected(_))));

    // Bidirectional binary stream (VNC / SSH)
    let mut stream = client
        .open_stream(StreamKind::View {
            profile_id: "p1".into(),
        })
        .await
        .expect("open view stream");
    let too_big = stream.send(vec![0u8; MAX_FRAME_BYTES + 1]).await;
    assert!(matches!(too_big, Err(BridgeError::PayloadTooLarge { .. })));
    // Bridge stays healthy after rejecting an oversized stream chunk.
    stream.send(b"RFB 003.008".to_vec()).await.expect("send");
    let echoed = stream.recv().await.expect("recv");
    assert_eq!(echoed, b"800.300 BFR");
    stream.close(None).await;

    // Project dirty notification
    client
        .notify_project_dirty("p1", "web")
        .await
        .expect("dirty");
    client.ping().await.expect("sync barrier");
    let dirty = handler.dirty_log.lock().await;
    assert_eq!(dirty.len(), 1);
    assert_eq!(dirty[0].project, "web");
    drop(dirty);

    drop(client);
    drop(ev_tx);
    let _ = server_task.await;
}

#[test]
fn host_action_debug_redacts_clipboard_and_vault_key() {
    let clip = HostAction::ClipboardWrite {
        text: Zeroizing::new("super-secret-password-999".into()),
        ephemeral_ttl_ms: Some(30_000),
    };
    let clip_dbg = format!("{clip:?}");
    assert!(clip_dbg.contains("redacted"), "{clip_dbg}");
    assert!(!clip_dbg.contains("super-secret-password-999"), "{clip_dbg}");

    let save = HostAction::SaveVaultMasterKey {
        key: VaultKeyMaterial::new(b"raw-32-byte-secret-key-material!".to_vec()),
    };
    let save_dbg = format!("{save:?}");
    assert!(save_dbg.contains("redacted"), "{save_dbg}");
    assert!(!save_dbg.contains("raw-32-byte-secret"), "{save_dbg}");
}

struct MockHostActions {
    clipboard: Mutex<Vec<(String, Option<u64>)>>,
    saved_keys: Mutex<Vec<Vec<u8>>>,
}

impl HostActionHandler for MockHostActions {
    fn handle(&self, action: HostAction) -> BoxFuture<'_, Result<HostActionOutput, String>> {
        Box::pin(async move {
            match action {
                HostAction::ClipboardWrite {
                    text,
                    ephemeral_ttl_ms,
                } => {
                    self.clipboard
                        .lock()
                        .await
                        .push((text.as_str().to_owned(), ephemeral_ttl_ms));
                    Ok(HostActionOutput::Ack)
                }
                HostAction::FileDialog {
                    kind: FileDialogKind::OpenFiles,
                    title,
                    ..
                } => Ok(HostActionOutput::Paths {
                    paths: vec![format!("/mnt/c/Users/alice/{title}.txt")],
                }),
                HostAction::ReadClipboardFilesOrImage => Ok(HostActionOutput::ClipboardFiles {
                    paths: vec!["/mnt/c/Users/alice/clip.png".into()],
                    ephemeral: true,
                }),
                HostAction::SaveVaultMasterKey { key } => {
                    self.saved_keys.lock().await.push(key.as_bytes().to_vec());
                    Ok(HostActionOutput::Ack)
                }
                _ => Ok(HostActionOutput::Ack),
            }
        })
    }
}

#[tokio::test]
async fn host_actions_roundtrip_clipboard_file_dialog_and_missing_handler() {
    let (c2s_w, c2s_r) = tokio::io::duplex(64 * 1024);
    let (s2c_w, s2c_r) = tokio::io::duplex(64 * 1024);
    let (_ev_tx, ev_rx) = mpsc::channel(8);
    let handler = Arc::new(TestHandler::new());

    let server_handler = Arc::clone(&handler);
    let server_task = tokio::spawn(async move { serve(c2s_r, s2c_w, server_handler, ev_rx).await });

    let (client, _events) = BridgeClient::connect(
        s2c_r,
        c2s_w,
        HelloReq {
            protocol: PROTOCOL_VERSION,
            host_version: "0.3.9-win".into(),
            vault_key: None,
        },
    )
    .await
    .expect("handshake");

    // Synchronize via ping so server has invoked `on_host_action_sender`.
    client.ping().await.expect("ping");
    let sender = handler.action_sender().expect("host action sender installed");

    // Without a client handler, requests return a clean error.
    let err = sender
        .request(HostAction::ClipboardClearEphemeral)
        .await
        .expect_err("must fail without handler");
    assert!(err.contains("no host action handler"), "{err}");

    let mock = Arc::new(MockHostActions {
        clipboard: Mutex::new(Vec::new()),
        saved_keys: Mutex::new(Vec::new()),
    });
    client.set_host_action_handler(Arc::clone(&mock) as Arc<dyn HostActionHandler>);

    let clip_res = sender
        .request(HostAction::ClipboardWrite {
            text: Zeroizing::new("ephemeral-secret".into()),
            ephemeral_ttl_ms: Some(30_000),
        })
        .await
        .expect("clipboard write");
    assert_eq!(clip_res, HostActionOutput::Ack);
    assert_eq!(
        *mock.clipboard.lock().await,
        vec![("ephemeral-secret".to_owned(), Some(30_000))]
    );

    let dialog_res = sender
        .request(HostAction::FileDialog {
            kind: FileDialogKind::OpenFiles,
            title: "pick".into(),
            default_name: None,
            extensions: vec!["conf".into()],
        })
        .await
        .expect("file dialog");
    assert_eq!(
        dialog_res,
        HostActionOutput::Paths {
            paths: vec!["/mnt/c/Users/alice/pick.txt".into()],
        }
    );

    let key_res = sender
        .request(HostAction::SaveVaultMasterKey {
            key: VaultKeyMaterial::new(vec![0x5A; 32]),
        })
        .await
        .expect("save key");
    assert_eq!(key_res, HostActionOutput::Ack);
    assert_eq!(*mock.saved_keys.lock().await, vec![vec![0x5A; 32]]);

    let clip_files = sender
        .request(HostAction::ReadClipboardFilesOrImage)
        .await
        .expect("clipboard files");
    assert_eq!(clip_files, HostActionOutput::ClipboardFiles { paths: vec!["/mnt/c/Users/alice/clip.png".into()], ephemeral: true });

    drop(client);
    let _ = server_task.await;
}
