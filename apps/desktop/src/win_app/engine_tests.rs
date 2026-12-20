use super::*;
use anclav_win_bridge::{
    BoxFuture, BridgeError, BridgeHandler, Capabilities, HelloAck, ProjectDirty, RpcError,
    RpcRequest, StreamKind, StreamStarter, serve,
};
use anclav_win_host::{start_loopback_forward, start_view_ws};
use crate::win_app::port_ops::ActiveForward;

#[test]
fn coalesce_reset_guard_clears_active_only_when_armed() {
    *SSH_SYNC_COALESCE.lock().unwrap_or_else(PoisonError::into_inner) = (true, true);
    drop(CoalesceResetGuard(false));
    assert_eq!(*SSH_SYNC_COALESCE.lock().unwrap_or_else(PoisonError::into_inner), (true, true));
    drop(CoalesceResetGuard(true));
    assert_eq!(*SSH_SYNC_COALESCE.lock().unwrap_or_else(PoisonError::into_inner), (false, false));
}

#[test]
fn fail_bootstrap_surfaces_unlock_errors_and_respects_epoch_and_exit() {
    let state = WinAppState::default();
    let pre_lock_epoch = state.daemon_epoch.load(Ordering::Acquire);
    // Panic Lock invalidates daemon_epoch and commits Locked readiness.
    let post_lock_epoch = state.invalidate_daemon_epoch();
    state.shell.set_readiness(WslReadiness::Locked { host: None });

    // Passive disconnect path preserves Locked so a late disconnect never clobbers Panic Lock.
    let passive = {
        let _life = state.lifecycle_lock.lock().unwrap_or_else(PoisonError::into_inner);
        fail_bootstrap_locked(&state, "daemon_disconnected", "", None, true)
    };
    assert!(matches!(passive, WslReadiness::Locked { .. }));
    assert!(matches!(state.shell.readiness(), WslReadiness::Locked { .. }));

    // Queued/in-flight bootstrap captured before Panic Lock is rejected and preserves Locked.
    assert!(state.is_bootstrap_stale(pre_lock_epoch));
    let stale_err = fail_bootstrap_if_current(&state, pre_lock_epoch, "daemon_start", "stale failure", None);
    assert!(stale_err.is_none());
    assert!(matches!(state.shell.readiness(), WslReadiness::Locked { .. }));

    // Post-lock Unlock captures the new epoch -> not stale and surfaces vault_key / daemon_start errors.
    assert!(!state.is_bootstrap_stale(post_lock_epoch));
    let unlock_err = fail_bootstrap_if_current(&state, post_lock_epoch, "vault_key", "dpapi unprotect failed", None);
    assert!(matches!(
        unlock_err,
        Some(WslReadiness::EngineError { ref stage, ref detail, .. })
            if stage == "vault_key" && detail == "dpapi unprotect failed"
    ));
    assert_eq!(Some(state.shell.readiness()), unlock_err);

    // Matching epoch also surfaces daemon_start failures.
    let current_err = fail_bootstrap_if_current(&state, post_lock_epoch, "daemon_start", "wsl timeout", None);
    assert!(matches!(
        current_err,
        Some(WslReadiness::EngineError { ref stage, ref detail, .. })
            if stage == "daemon_start" && detail == "wsl timeout"
    ));

    // Exiting app never overwrites readiness.
    state.shell.set_readiness(WslReadiness::Locked { host: None });
    state.app_exiting.store(true, Ordering::Release);
    assert!(state.is_bootstrap_stale(post_lock_epoch));
    assert!(fail_bootstrap_if_current(&state, post_lock_epoch, "daemon_start", "ignored", None).is_none());
    assert!(matches!(state.shell.readiness(), WslReadiness::Locked { .. }));
}

#[tokio::test]
async fn stop_daemon_graceful_if_current_refuses_when_exiting_or_epoch_mismatched() {
    let state = WinAppState::default();
    let pre_lock_epoch = state.daemon_epoch.load(Ordering::Acquire);
    let epoch = state.invalidate_daemon_epoch();
    state.shell.set_readiness(WslReadiness::Locked { host: None });

    // Pre-lock expected_epoch must not bump epoch or overwrite Locked readiness.
    let stale_ran = state
        .stop_daemon_graceful_if_current(
            pre_lock_epoch,
            Some(engine_error("inspect", "stale", None)),
        )
        .await;
    assert!(!stale_ran);
    assert_eq!(state.daemon_epoch.load(Ordering::Acquire), epoch);
    assert!(matches!(state.shell.readiness(), WslReadiness::Locked { .. }));

    // Exiting app must refuse stops even when expected_epoch matches.
    state.app_exiting.store(true, Ordering::Release);
    assert!(!state.stop_daemon_graceful_if_current(epoch, Some(engine_error("inspect", "exit", None))).await);
    assert_eq!(state.daemon_epoch.load(Ordering::Acquire), epoch);
    assert!(matches!(state.shell.readiness(), WslReadiness::Locked { .. }));

    // Post-lock Unlock epoch with NO live daemon commits readiness WITHOUT bumping epoch
    // so auto-reconnect Attempt 2 (3s) and queued user Retry clicks are preserved.
    state.app_exiting.store(false, Ordering::Release);
    let ran = state
        .stop_daemon_graceful_if_current(epoch, Some(engine_error("inspect", "wsl missing", None)))
        .await;
    assert!(ran);
    assert_eq!(state.daemon_epoch.load(Ordering::Acquire), epoch);
    assert!(matches!(
        state.shell.readiness(),
        WslReadiness::EngineError { ref stage, ref detail, .. }
            if stage == "inspect" && detail == "wsl missing"
    ));

    // Explicit stop_daemon always bumps epoch even with no live daemon.
    state.stop_daemon();
    assert_eq!(state.daemon_epoch.load(Ordering::Acquire), epoch.wrapping_add(1));
}

struct NoopHandler;
impl BridgeHandler for NoopHandler {
    fn on_hello(&self, _: HelloReq) -> BoxFuture<'_, Result<HelloAck, BridgeError>> {
        let capabilities = Capabilities {
            kvm_available: false, kvm_reason: None, fuse_available: false,
            engine_version: "test".into(), arch: "x86_64".into(),
        };
        Box::pin(async move { Ok(HelloAck { protocol: PROTOCOL_VERSION, capabilities, vault_sock_ready: false }) })
    }
    fn on_rpc(&self, _: RpcRequest) -> BoxFuture<'_, Result<Value, RpcError>> { Box::pin(async { Ok(json!({})) }) }
    fn on_stream(&self, _: StreamKind) -> BoxFuture<'_, Result<StreamStarter, String>> {
        Box::pin(async { Ok(Box::new(|_| {}) as StreamStarter) })
    }
    fn on_project_dirty(&self, _: ProjectDirty) -> BoxFuture<'_, ()> { Box::pin(async {}) }
}

async fn test_bridge_client() -> (Arc<BridgeClient>, tokio::task::JoinHandle<Result<(), BridgeError>>) {
    let ((c2s_w, c2s_r), (s2c_w, s2c_r)) = (tokio::io::duplex(4096), tokio::io::duplex(4096));
    let (_tx, ev_rx) = mpsc::channel(4);
    let server = tokio::spawn(async move { serve(c2s_r, s2c_w, Arc::new(NoopHandler), ev_rx).await });
    let hello = HelloReq { protocol: PROTOCOL_VERSION, host_version: "0.0.0-test".into(), vault_key: None };
    let (client, _ev) = BridgeClient::connect(s2c_r, c2s_w, hello).await.expect("connect");
    (Arc::new(client), server)
}

#[tokio::test]
async fn stop_daemon_graceful_if_current_bumps_epoch_when_live_client_is_torn_down() {
    let (client, server) = test_bridge_client().await;
    let state = WinAppState::default();
    let epoch = state.bump_daemon_epoch();
    state.shell.set_client(client);
    assert!(state.shell.client().is_some());

    let ran = state
        .stop_daemon_graceful_if_current(epoch, Some(engine_error("inspect", "wsl down", None)))
        .await;
    assert!(ran);
    assert!(state.shell.client().is_none());
    assert_eq!(state.daemon_epoch.load(Ordering::Acquire), epoch.wrapping_add(1));
    server.abort();
}

#[tokio::test]
async fn reconcile_profiles_and_ports_events_close_stale_forwards_and_views() {
    let (client, server) = test_bridge_client().await;
    let state = WinAppState::default();
    state.shell.set_client(Arc::clone(&client));
    for (pid, gp, wp) in [("p1", 3000u16, 41000u16), ("p1", 8000, 41001), ("p2", 3000, 42000)] {
        let h = start_loopback_forward(
            Arc::clone(&client),
            StreamKind::PortForward { profile_id: pid.into(), guest_port: gp },
        )
        .await
        .expect("forward");
        state.forwards.lock().unwrap_or_else(PoisonError::into_inner)
            .active.insert((pid.into(), gp), ActiveForward { handle: h, wsl_port: wp });
    }
    let s1 = client.open_stream(StreamKind::View { profile_id: "p1".into() }).await.expect("v1");
    let (_, vh1) = start_view_ws(s1).await.expect("ws1");
    state.shell.track_view("p1".into(), vh1);
    let s2 = client.open_stream(StreamKind::View { profile_id: "p2".into() }).await.expect("v2");
    let (_, vh2) = start_view_ws(s2).await.expect("ws2");
    state.shell.track_view("p2".into(), vh2);

    // "ports" closes p1:8000 (no hostPort) while preserving p1:3000 and p2:3000.
    reconcile_ports_state(&state, &json!({
        "id": "p1",
        "ports": [
            { "guestPort": 3000, "process": "node", "hostPort": 41000, "pinned": true, "listening": true },
            { "guestPort": 8000, "process": "python3", "pinned": false, "listening": true }
        ]
    }));
    {
        let reg = state.forwards.lock().unwrap_or_else(PoisonError::into_inner);
        assert!(reg.active.contains_key(&("p1".into(), 3000)));
        assert!(!reg.active.contains_key(&("p1".into(), 8000)));
        assert!(reg.active.contains_key(&("p2".into(), 3000)));
    }

    // "profiles" closes p2 forwards + view when p2 is stopped, keeping running p1.
    reconcile_profiles_state(&state, &json!([
        { "id": "p1", "state": "running" },
        { "id": "p2", "state": "stopped" }
    ]));
    {
        let reg = state.forwards.lock().unwrap_or_else(PoisonError::into_inner);
        assert!(reg.active.contains_key(&("p1".into(), 3000)));
        assert!(!reg.active.contains_key(&("p2".into(), 3000)));
    }
    assert_eq!(state.shell.open_view_count(), 1);

    state.close_all_forwards();
    state.shell.close_all_views();
    server.abort();
}

#[tokio::test]
async fn stop_for_sync_restart_tears_down_live_client_and_advances_epoch() {
    let (client, server) = test_bridge_client().await;
    let state = WinAppState::default();
    let epoch = state.bump_daemon_epoch();
    state.shell.set_client(client);

    // Stale epoch is refused without touching the live client.
    assert_eq!(stop_for_sync_restart(&state, epoch.wrapping_sub(1)).await, None);
    assert!(state.shell.client().is_some());

    // Current epoch tears down the live daemon and returns the exact next epoch.
    let next = stop_for_sync_restart(&state, epoch).await;
    assert_eq!(next, Some(epoch.wrapping_add(1)));
    assert!(state.shell.client().is_none());
    assert_eq!(state.daemon_epoch.load(Ordering::Acquire), epoch.wrapping_add(1));

    // Exiting app refuses restart even when epoch matches.
    state.app_exiting.store(true, Ordering::Release);
    assert_eq!(stop_for_sync_restart(&state, epoch.wrapping_add(1)).await, None);
    server.abort();
}

#[tokio::test]
#[ignore = "requires live Windows 11 host with WSL2 anclav-engine and browser-enabled guest image"]
#[allow(clippy::panic)]
async fn live_win11_sync_and_browser_vnc_e2e() {
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    use anclav_win_bridge::{StreamKind, VaultKeyMaterial};
    use anclav_win_host::{ENGINE_DISTRO, EngineManager, SealedKeyStore, SystemWslRunner, WslReadiness};

    use crate::win_app::dpapi::WindowsDpapiProtector;
    use super::inspect::inspect_and_import;

    let local_app_data = PathBuf::from(std::env::var_os("LOCALAPPDATA").expect("LOCALAPPDATA"));
    let installed_tar = [
        local_app_data.join("anclav").join("anclav-engine-linux-x86_64.tar.gz"),
        local_app_data.join("Programs").join("anclav").join("anclav-engine-linux-x86_64.tar.gz"),
    ].into_iter().find(|p| p.is_file()).expect("installed anclav-engine-linux-x86_64.tar.gz");
    let eng_dir = local_app_data.join("anclav").join("engine");

    let (r1, synced1) = inspect_and_import(Some(installed_tar.clone()), Some(eng_dir.clone()));
    eprintln!("LIVE_SYNC_PASS1: synced={synced1} readiness={r1:?}");
    assert!(matches!(r1, WslReadiness::Ready { .. }), "expected Ready after sync, got {r1:?}");
    let (r2, synced2) = inspect_and_import(Some(installed_tar), Some(eng_dir));
    eprintln!("LIVE_SYNC_PASS2: synced={synced2} readiness={r2:?}");
    assert!(matches!(r2, WslReadiness::Ready { .. }), "expected Ready on 2nd pass, got {r2:?}");
    assert!(!synced2, "2nd inspect_and_import must be a no-op once .bundle_sha256 matches");

    let master = SealedKeyStore::new(vault_key_path().expect("vault_key_path"), WindowsDpapiProtector)
        .load_or_create().expect("load DPAPI vault.key");
    let mgr = EngineManager::new(ENGINE_DISTRO, SystemWslRunner).expect("engine manager");
    let mut daemon = mgr.start_daemon_with_env(
        env!("CARGO_PKG_VERSION"), Some(VaultKeyMaterial::new(master.as_bytes().to_vec())), &[],
    ).await.expect("start_daemon_with_env");

    let settings = daemon.client.call("app_settings", json!({}), vec![]).await.expect("app_settings");
    eprintln!("LIVE_APP_SETTINGS_IMAGE: {}", settings["image"]);
    assert!(!settings["image"].is_null(), "guest image must be installed");
    assert_eq!(settings["image"]["outdated"], json!(false), "guest image must not be outdated");
    assert_eq!(settings["image"]["hasBrowser"], json!(true), "guest image must include browser.img");

    let drawn = daemon.client.call("draw_device", json!({}), vec![]).await.expect("draw_device");
    let name = format!("win-browser-e2e-{}", std::process::id());
    let created = daemon.client.call("create_profile", json!({
        "name": name, "device": drawn["device"],
        "resources": { "cores": 2, "memoryMib": 2048, "diskMib": 8192 }, "exit": "system",
    }), vec![]).await.expect("create_profile");
    let id = created["id"].as_str().map(str::to_owned).expect("profile id");

    let with_browser = daemon.client.call(
        "set_browser_installed", json!({ "id": id, "on": true, "forgetData": false }), vec![],
    ).await.expect("set_browser_installed");
    eprintln!("LIVE_BROWSER_ENABLED: id={id} cap={}", with_browser["browserCap"]);
    assert_ne!(with_browser["browserCap"], json!("noLayer"), "browserCap must not be noLayer");

    daemon.client.call("start_machine", json!({ "id": id }), vec![]).await.expect("start_machine");
    let deadline = Instant::now() + Duration::from_secs(60);
    let mut ready_row = None;
    while Instant::now() < deadline {
        if let Ok(list) = daemon.client.call("list_profiles", json!({}), vec![]).await
            && let Some(row) = list.as_array().and_then(|a| a.iter().find(|p| p["id"] == id))
            && row["state"] == "running"
        {
            ready_row = Some(row.clone());
            break;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    let row = ready_row.unwrap_or_else(|| panic!("microVM {id} did not reach running within 60s"));
    eprintln!("LIVE_VM_RUNNING: id={id} browserCap={}", row["browserCap"]);
    assert_eq!(row["browserCap"], json!("ready"), "running VM with browser must report browserCap=ready");

    daemon.client.call("browser_open", json!({ "profileId": id, "url": null }), vec![]).await.expect("browser_open");
    let mut rfb_banner = String::new();
    let vnc_deadline = Instant::now() + Duration::from_secs(30);
    while Instant::now() < vnc_deadline {
        if let Ok(mut stream) = daemon.client.open_stream(StreamKind::View { profile_id: id.clone() }).await
            && let Ok(Some(chunk)) = tokio::time::timeout(Duration::from_secs(5), stream.recv()).await
        {
            rfb_banner = String::from_utf8_lossy(&chunk).into_owned();
            break;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    eprintln!("LIVE_VNC_BANNER: {rfb_banner:?}");

    let _ = daemon.client.call("stop_machine", json!({ "id": id }), vec![]).await;
    let stop_deadline = Instant::now() + Duration::from_secs(20);
    while Instant::now() < stop_deadline {
        if let Ok(list) = daemon.client.call("list_profiles", json!({}), vec![]).await
            && list.as_array().is_some_and(|a| a.iter().any(|p| p["id"] == id && p["state"] == "stopped"))
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    let del = daemon.client.call("delete_profile", json!({ "id": id }), vec![]).await;
    let _ = daemon.child.kill().await;

    assert!(rfb_banner.starts_with("RFB "), "expected live RFB handshake from guest Xvnc/Camoufox, got {rfb_banner:?}");
    assert!(del.is_ok(), "cleanup delete_profile failed: {del:?}");
    eprintln!("LIVE_WIN11_SYNC_AND_BROWSER_VNC_E2E_PASS");
}
