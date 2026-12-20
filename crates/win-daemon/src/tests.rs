use std::sync::{Arc, Mutex};

use anclav_vmm_protocol::VIEW_SOCKET;
use anclav_win_bridge::{
    BridgeClient, BridgeError, Capabilities, HelloReq, PROTOCOL_VERSION, ProjectDirty, StreamKind,
    VaultKeyMaterial, serve,
};
use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::UnixListener;
use tokio::sync::mpsc;

use crate::daemon::{DaemonServer, DirtySink};
use crate::router::RpcRouter;
use crate::sockets::RunDirSocketResolver;

struct CaptureDirty(Mutex<Vec<ProjectDirty>>);

impl DirtySink for CaptureDirty {
    fn on_dirty(&self, dirty: ProjectDirty) {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(dirty);
    }
}

struct ArcDirty(Arc<CaptureDirty>);
impl DirtySink for ArcDirty {
    fn on_dirty(&self, d: ProjectDirty) {
        self.0.on_dirty(d);
    }
}

#[tokio::test]
async fn daemon_serves_rpc_vault_key_dirty_and_real_unix_socket_stream() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let prof_dir = tmp.path().join("prof-1");
    std::fs::create_dir_all(&prof_dir).expect("mkdir");
    let view_sock = prof_dir.join(VIEW_SOCKET);
    let listener = UnixListener::bind(&view_sock).expect("bind view.sock");

    // Mock VNC server listening on view.sock
    let vnc_task = tokio::spawn(async move {
        let (mut conn, _) = listener.accept().await.expect("accept");
        conn.write_all(b"RFB 003.008\n").await.expect("banner");
        let mut buf = [0u8; 12];
        conn.read_exact(&mut buf).await.expect("read client");
        conn.write_all(&buf).await.expect("echo");
    });

    let mut router = RpcRouter::new();
    router.register("list_profiles", |_req| async {
        Ok(json!([{ "id": "prof-1", "name": "work" }]))
    });
    let caps = Capabilities {
        kvm_available: true,
        kvm_reason: None,
        fuse_available: true,
        engine_version: "0.3.9".into(),
        arch: "x86_64".into(),
    };
    let dirty = Arc::new(CaptureDirty(Mutex::new(Vec::new())));
    let dirty_ref = Arc::clone(&dirty);

    let daemon = Arc::new(DaemonServer::new(
        router,
        RunDirSocketResolver::new(tmp.path().to_path_buf()),
        ArcDirty(dirty_ref),
        caps,
    ));

    let (c2s_w, c2s_r) = tokio::io::duplex(64 * 1024);
    let (s2c_w, s2c_r) = tokio::io::duplex(64 * 1024);
    let (_ev_tx, ev_rx) = mpsc::channel(8);

    let daemon_ref = Arc::clone(&daemon);
    let server_task = tokio::spawn(async move { serve(c2s_r, s2c_w, daemon_ref, ev_rx).await });

    let (client, _events) = BridgeClient::connect(
        s2c_r,
        c2s_w,
        HelloReq {
            protocol: PROTOCOL_VERSION,
            host_version: "0.3.9-win".into(),
            vault_key: Some(VaultKeyMaterial::new(vec![0x42; 32])),
        },
    )
    .await
    .expect("handshake");

    assert!(daemon.has_vault_key());
    daemon.with_vault_key(|k| assert_eq!(k.expect("key").as_bytes(), &[0x42; 32]));

    // Known RPC works; unknown RPC returns structured unknown_command error.
    let res = client
        .call("list_profiles", json!({}), vec![])
        .await
        .expect("rpc");
    assert_eq!(res[0]["id"], "prof-1");

    let err = client.call("no_such_cmd", json!({}), vec![]).await;
    assert!(matches!(
        err,
        Err(BridgeError::Rpc { ref code, .. }) if code == "unknown_command"
    ));

    // Path traversal in profile_id is rejected before connecting.
    let bad = client
        .open_stream(StreamKind::View {
            profile_id: "../etc".into(),
        })
        .await;
    assert!(matches!(bad, Err(BridgeError::StreamRejected(_))));

    // Real UnixStream bridge works end-to-end.
    let mut stream = client
        .open_stream(StreamKind::View {
            profile_id: "prof-1".into(),
        })
        .await
        .expect("open view.sock");
    let banner = stream.recv().await.expect("banner");
    assert_eq!(banner, b"RFB 003.008\n");
    stream.send(b"RFB 003.008\n".to_vec()).await.expect("reply");
    let echoed = stream.recv().await.expect("echoed");
    assert_eq!(echoed, b"RFB 003.008\n");
    stream.close(None).await;

    // ProjectDirty reaches the daemon's sink.
    client
        .notify_project_dirty("prof-1", "frontend")
        .await
        .expect("dirty");
    client.ping().await.expect("sync barrier");
    assert_eq!(dirty.0.lock().expect("lock").len(), 1);

    vnc_task.await.expect("vnc task");
    drop(client);
    let _ = server_task.await;
}
