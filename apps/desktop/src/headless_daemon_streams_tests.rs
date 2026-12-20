//! Unit tests for `headless_daemon_streams` (symlink checks, SSH sync bundle,
//! and symmetric half-close / mutual half-close in `pump_duplex`).

use std::sync::Arc;
use std::time::{Duration, Instant};

use anclav_win_bridge::{
    BridgeClient, BridgeError, BridgeHandler, Capabilities, HelloAck, HelloReq, PROTOCOL_VERSION,
    ProjectDirty, RpcError, RpcRequest, StreamKind, StreamStarter, serve,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};
use tokio::sync::{Mutex, mpsc, oneshot};

use super::{
    build_win_ssh_sync_bundle_from_core, pump_duplex, pump_duplex_with_idle, verify_socket_path,
};

#[test]
fn verify_socket_path_walks_up_to_runs_root_and_rejects_symlinks() {
    let dir = tempfile::tempdir().expect("tempdir");
    let runs_root = dir.path().join("run");
    let nested = runs_root.join("abc123").join("sub");
    std::fs::create_dir_all(&nested).expect("mkdir");
    let sock = nested.join("view.sock");
    assert!(verify_socket_path(&sock, &runs_root).is_ok());

    // Path outside runs_root or with parent traversal is rejected.
    assert!(verify_socket_path(&dir.path().join("other/view.sock"), &runs_root).is_err());
    assert!(verify_socket_path(&runs_root.join("../evil.sock"), &runs_root).is_err());

    // Symlink at intermediate component between path and runs_root is rejected.
    #[cfg(unix)]
    {
        let target = dir.path().join("outside");
        std::fs::create_dir_all(&target).expect("mkdir target");
        let link_dir = runs_root.join("linked");
        std::os::unix::fs::symlink(&target, &link_dir).expect("symlink dir");
        assert!(verify_socket_path(&link_dir.join("deep/view.sock"), &runs_root).is_err());

        let link_root = dir.path().join("run-link");
        std::os::unix::fs::symlink(&target, &link_root).expect("symlink root");
        assert!(verify_socket_path(&link_root.join("a/view.sock"), &link_root).is_err());
    }
}

#[test]
fn ssh_sync_bundle_materializes_new_profile_key_and_resolves_direct_host_user() {
    use std::num::NonZeroU16;
    use std::path::PathBuf;

    use anclav_app::{ProfileStore, ServerStore};
    use anclav_domain::{
        KeyName, Location, PublicExit, Server, ServerHealth, ServerHost, ServerId, ServerKey,
        ServerMode, ServerName, ServerUser,
    };
    use anclav_store_fs::{Layout, ProgramDirs, Vault};
    use rand::{SeedableRng, rngs::StdRng};

    let dir = tempfile::tempdir().expect("tempdir");
    let layout = Layout::new(dir.path());
    let cli = dir.path().join("anclav");
    std::fs::write(&cli, "").expect("write cli");
    let vault = Vault::for_tests(&layout, ProgramDirs::only(Vec::new()));
    let core = crate::core::Core::new(layout, vault, PathBuf::new(), cli);
    core.vault.set_ram_master_key([0xAA; 32]);

    let mut rng = StdRng::seed_from_u64(77);
    let fresh = core.profile_service().create("brand-new", &mut rng).expect("create");
    let sid = ServerId::generate(&mut rng);
    core.servers
        .save(&Server {
            id: sid.clone(),
            name: ServerName::try_from("DirectVps".to_owned()).expect("name"),
            host: ServerHost::try_from("198.51.100.2".to_owned()).expect("host"),
            port: NonZeroU16::new(22).expect("port"),
            user: ServerUser::try_from("ubuntu".to_owned()).expect("user"),
            key: ServerKey::Own(KeyName::try_from("id_ed25519".to_owned()).expect("key")),
            route: PublicExit::System,
            via: None,
            arch: None,
            auto_start: false,
            health: ServerHealth::default(),
            folder: None,
            host_key_confirmed: None,
        })
        .expect("save server");
    let mut direct = core.profile_service().create("direct-box", &mut rng).expect("direct");
    direct.location = Location::Server(sid);
    direct.runtime_mode = ServerMode::DirectHost;
    core.profiles.save(&direct).expect("save direct");

    let bundle = build_win_ssh_sync_bundle_from_core(&core).expect("bundle");
    let rows = bundle["profiles"].as_array().expect("rows");
    let find = |id: &str| rows.iter().find(|r| r["id"] == id).expect("row");

    let fresh_row = find(fresh.id.as_str());
    assert_eq!(fresh_row["isDirectHost"], false);
    assert!(
        fresh_row["privateKeyPem"]
            .as_str()
            .is_some_and(|p| p.contains("BEGIN OPENSSH PRIVATE KEY")),
        "brand-new profile must materialize key: {fresh_row}"
    );
    let direct_row = find(direct.id.as_str());
    assert_eq!(direct_row["user"], "ubuntu");
    assert_eq!(direct_row["isDirectHost"], true);
}

struct PumpTestHandler {
    guest_side: Mutex<Option<DuplexStream>>,
    done_tx: Mutex<Option<oneshot::Sender<()>>>,
    idle_timeout: Option<Duration>,
}

impl BridgeHandler for PumpTestHandler {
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
        Box::pin(async {
            let sock = self.guest_side.lock().await.take().ok_or("no stream")?;
            let done_tx = self.done_tx.lock().await.take();
            let idle = self.idle_timeout;
            Ok(Box::new(move |bridge| {
                tokio::spawn(async move {
                    if let Some(d) = idle {
                        pump_duplex_with_idle(sock, bridge, d).await;
                    } else {
                        pump_duplex(sock, bridge).await;
                    }
                    if let Some(tx) = done_tx {
                        let _ = tx.send(());
                    }
                });
            }) as StreamStarter)
        })
    }

    fn on_project_dirty(&self, _d: ProjectDirty) -> anclav_win_bridge::BoxFuture<'_, ()> {
        Box::pin(async {})
    }
}

#[tokio::test]
async fn pump_duplex_preserves_upload_after_guest_half_close_without_stall() {
    let (guest_app, pump_side) = tokio::io::duplex(64 * 1024);
    let (done_tx, done_rx) = oneshot::channel();
    let handler = Arc::new(PumpTestHandler {
        guest_side: Mutex::new(Some(pump_side)),
        done_tx: Mutex::new(Some(done_tx)),
        idle_timeout: None,
    });

    let (c2s_w, c2s_r) = tokio::io::duplex(64 * 1024);
    let (s2c_w, s2c_r) = tokio::io::duplex(64 * 1024);
    let (_ev_tx, ev_rx) = mpsc::channel(4);
    let srv = tokio::spawn(serve(c2s_r, s2c_w, handler, ev_rx));
    let hello = HelloReq { protocol: PROTOCOL_VERSION, host_version: "0.3.9".into(), vault_key: None };
    let (client, _ev) = BridgeClient::connect(s2c_r, c2s_w, hello).await.expect("connect");

    let kind = StreamKind::PortForward { profile_id: "p1".into(), guest_port: 8080 };
    let (mut br_rx, br_tx) = client.open_stream(kind).await.expect("open").into_split();

    let (mut g_rd, mut g_wr) = tokio::io::split(guest_app);
    // Guest sends banner and half-closes its write side while continuing to read upload.
    let guest_task = tokio::spawn(async move {
        g_wr.write_all(b"BANNER").await.expect("banner");
        g_wr.shutdown().await.expect("guest half-close");
        let mut uploaded = Vec::new();
        g_rd.read_to_end(&mut uploaded).await.expect("read upload");
        uploaded
    });

    let mut banner = Vec::new();
    while let Some(chunk) = br_rx.recv().await {
        banner.extend_from_slice(&chunk);
    }
    assert_eq!(banner, b"BANNER");
    assert!(br_rx.is_half_closed(), "guest half-close must propagate as StreamHalfClose");

    let started = Instant::now();
    br_tx.send(b"UPLOAD-PAYLOAD".to_vec()).await.expect("send upload");
    br_tx.half_close().await.expect("client half-close");

    let uploaded = tokio::time::timeout(Duration::from_millis(500), guest_task)
        .await
        .expect("guest read timeout")
        .expect("guest join");
    assert_eq!(uploaded, b"UPLOAD-PAYLOAD");

    tokio::time::timeout(Duration::from_millis(500), done_rx)
        .await
        .expect("pump_duplex stalled on mutual half-close")
        .expect("done signal");
    assert!(
        started.elapsed() < Duration::from_millis(500),
        "mutual half-close must not stall: {:?}",
        started.elapsed()
    );

    br_tx.close(None).await;
    client.close();
    let _ = srv.await;
}

#[tokio::test]
async fn pump_duplex_resets_idle_timeout_across_slow_upload_chunks() {
    let (guest_app, pump_side) = tokio::io::duplex(64 * 1024);
    let (done_tx, done_rx) = oneshot::channel();
    let handler = Arc::new(PumpTestHandler {
        guest_side: Mutex::new(Some(pump_side)),
        done_tx: Mutex::new(Some(done_tx)),
        idle_timeout: Some(Duration::from_millis(120)),
    });

    let (c2s_w, c2s_r) = tokio::io::duplex(64 * 1024);
    let (s2c_w, s2c_r) = tokio::io::duplex(64 * 1024);
    let (_ev_tx, ev_rx) = mpsc::channel(4);
    let srv = tokio::spawn(serve(c2s_r, s2c_w, handler, ev_rx));
    let hello = HelloReq { protocol: PROTOCOL_VERSION, host_version: "0.3.9".into(), vault_key: None };
    let (client, _ev) = BridgeClient::connect(s2c_r, c2s_w, hello).await.expect("connect");

    let kind = StreamKind::PortForward { profile_id: "p1".into(), guest_port: 8080 };
    let (mut br_rx, br_tx) = client.open_stream(kind).await.expect("open").into_split();

    let (mut g_rd, mut g_wr) = tokio::io::split(guest_app);
    let guest_task = tokio::spawn(async move {
        g_wr.shutdown().await.expect("guest half-close");
        let mut uploaded = Vec::new();
        g_rd.read_to_end(&mut uploaded).await.expect("read upload");
        uploaded
    });

    assert!(br_rx.recv().await.is_none());
    assert!(br_rx.is_half_closed());
    // Send 4 chunks spaced 60ms apart (240ms total > 120ms idle timeout).
    for i in 0..4u8 {
        tokio::time::sleep(Duration::from_millis(60)).await;
        br_tx.send(vec![b'0' + i]).await.expect("send chunk");
    }
    br_tx.half_close().await.expect("client half-close");

    let uploaded = tokio::time::timeout(Duration::from_secs(2), guest_task)
        .await
        .expect("guest read timeout")
        .expect("guest join");
    assert_eq!(uploaded, b"0123");
    tokio::time::timeout(Duration::from_secs(1), done_rx)
        .await
        .expect("pump_duplex done timeout")
        .expect("done signal");

    br_tx.close(None).await;
    client.close();
    let _ = srv.await;
}
