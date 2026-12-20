//! End-to-end integration tests for `HeadlessDesktopHandler` (`MockRuntime`)
//! running over `anclav-win-bridge` (`BridgeClient` <-> `serve`).

use std::path::PathBuf;
use std::sync::Arc;

use anclav_store_fs::{Layout, ProgramDirs, Vault};
use anclav_win_bridge::{
    BridgeClient, BridgeError, BridgeEvent, HelloReq, PROTOCOL_VERSION, VaultKeyMaterial, serve,
};
use serde_json::json;
use tokio::sync::mpsc;

use super::{HeadlessDesktopHandler, allowed_rpc_commands};
use crate::core::Core;

#[tokio::test]
async fn headless_daemon_serves_real_commands_and_enforces_acl() {
    let dir = tempfile::tempdir().expect("tempdir");
    let layout = Layout::new(dir.path());
    let cli = dir.path().join("anclav");
    std::fs::write(&cli, "").expect("write dummy cli");
    let vault = Vault::for_tests(&layout, ProgramDirs::only(Vec::new()));
    let core = Core::new(layout, vault, PathBuf::new(), cli);
    let (ev_tx, ev_rx) = mpsc::channel::<BridgeEvent>(64);
    let handler = Arc::new(
        HeadlessDesktopHandler::build(core, ev_tx, false).expect("build headless handler"),
    );

    let (client_io, server_io) = tokio::io::duplex(256 * 1024);
    let (s_rd, s_wr) = tokio::io::split(server_io);
    let (c_rd, c_wr) = tokio::io::split(client_io);

    let server_task = tokio::spawn(async move { serve(s_rd, s_wr, handler, ev_rx).await });

    let (client, _events) = BridgeClient::connect(
        c_rd,
        c_wr,
        HelloReq {
            protocol: PROTOCOL_VERSION,
            host_version: "0.3.9".into(),
            vault_key: Some(VaultKeyMaterial::new(vec![0xAB; 32])),
        },
    )
    .await
    .expect("handshake");
    assert!(!client.ack().capabilities.arch.is_empty());
    assert!(client.ack().vault_sock_ready);

    // Invoke real commands registered in `apps/desktop/src/commands.rs`.
    let cpus = client
        .call("cpu_models", json!({}), vec![])
        .await
        .expect("cpu_models rpc");
    assert!(cpus.is_array(), "expected array of CPU models, got {cpus}");

    let choices = client
        .call("device_choices", json!({}), vec![])
        .await
        .expect("device_choices rpc");
    assert!(choices.is_object(), "expected device_choices object, got {choices}");

    // Disallowed / recursive Windows-only & detached-window commands must be refused by capability ACL.
    for blocked in [
        "nonexistent_admin_cmd",
        "daemon_call",
        "win_engine_status",
        "browser_show",
        "browser_dock",
        "browser_hide",
        "terminal_window_show",
        "terminal_window_close",
        "process_window_show",
        "process_window_close",
    ] {
        let err = client
            .call(blocked, json!({}), vec![])
            .await
            .expect_err("blocked command must fail");
        match err {
            BridgeError::Rpc { code, .. } => assert_eq!(code, "command_not_allowed"),
            other => panic!("expected command_not_allowed for {blocked}, got {other:?}"),
        }
    }

    // Internal WebView2 reload hook closes orphaned main-window process watches.
    let reloaded = client
        .call("__win_main_reloaded", json!({}), vec![])
        .await
        .expect("__win_main_reloaded hook");
    assert!(reloaded.is_null());

    drop(client);
    let _ = server_task.await;
}

#[test]
fn capability_acl_excludes_windows_router_and_detached_window_commands() {
    let allowed = allowed_rpc_commands();
    assert!(allowed.contains("cpu_models"));
    assert!(allowed.contains("device_choices"));
    for blocked in [
        "daemon_call",
        "win_engine_status",
        "win_engine_setup",
        "browser_show",
        "browser_dock",
        "browser_hide",
        "terminal_window_show",
        "terminal_window_close",
        "process_window_show",
        "process_window_close",
    ] {
        assert!(!allowed.contains(blocked), "{blocked} must not be allowed");
    }
}

#[tokio::test]
async fn win_ssh_sync_bundle_requires_unlocked_vault_and_reads_regular_keys_only() {
    use anclav_app::ProfileStore;
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    let dir = tempfile::tempdir().expect("tempdir");
    let layout = Layout::new(dir.path());
    let cli = dir.path().join("anclav");
    std::fs::write(&cli, "").expect("write dummy cli");
    let vault = Vault::for_tests(&layout, ProgramDirs::only(Vec::new()));
    let core = Core::new(layout.clone(), vault, PathBuf::new(), cli);

    let mut rng = StdRng::seed_from_u64(99);
    let p_regular = core
        .profile_service()
        .create("ssh-regular", &mut rng)
        .expect("create regular");
    let p_symlink = core
        .profile_service()
        .create("ssh-symlink", &mut rng)
        .expect("create symlink");
    let p_oversized = core
        .profile_service()
        .create("ssh-oversized", &mut rng)
        .expect("create oversized");

    let pem = "-----BEGIN OPENSSH PRIVATE KEY-----\ntest-pem\n-----END OPENSSH PRIVATE KEY-----\n";
    let reg_dir = layout.profile(&p_regular.id);
    std::fs::create_dir_all(&reg_dir).expect("mkdir regular");
    std::fs::write(reg_dir.join("id_ed25519"), pem).expect("write pem");

    let outside = dir.path().join("secret.txt");
    std::fs::write(&outside, "do-not-read").expect("write outside");
    let sym_dir = layout.profile(&p_symlink.id);
    std::fs::create_dir_all(&sym_dir).expect("mkdir sym");
    std::os::unix::fs::symlink(&outside, sym_dir.join("id_ed25519")).expect("symlink key");

    let big_dir = layout.profile(&p_oversized.id);
    std::fs::create_dir_all(&big_dir).expect("mkdir big");
    std::fs::write(big_dir.join("id_ed25519"), vec![b'A'; 17 * 1024]).expect("write big");

    // 1. Locked session (`vault_key: None`) must refuse with `vault_locked`.
    let (ev_tx, ev_rx) = mpsc::channel::<BridgeEvent>(64);
    let locked_handler = Arc::new(
        HeadlessDesktopHandler::build(core, ev_tx, false).expect("build locked handler"),
    );
    let (c_io, s_io) = tokio::io::duplex(256 * 1024);
    let (s_rd, s_wr) = tokio::io::split(s_io);
    let (c_rd, c_wr) = tokio::io::split(c_io);
    let s_task = tokio::spawn(async move { serve(s_rd, s_wr, locked_handler, ev_rx).await });
    let (client, _) = BridgeClient::connect(
        c_rd,
        c_wr,
        HelloReq {
            protocol: PROTOCOL_VERSION,
            host_version: "0.3.9".into(),
            vault_key: None,
        },
    )
    .await
    .expect("locked handshake");
    let err = client
        .call("__win_ssh_sync_bundle", json!({}), vec![])
        .await
        .expect_err("locked bundle must fail");
    assert!(matches!(err, BridgeError::Rpc { ref code, .. } if code == "vault_locked"), "{err:?}");
    drop(client);
    let _ = s_task.await;

    // 2. Unlocked session returns profiles with PEM for regular file only.
    let cli2 = dir.path().join("anclav");
    let vault2 = Vault::for_tests(&layout, ProgramDirs::only(Vec::new()));
    let core2 = Core::new(layout, vault2, PathBuf::new(), cli2);
    assert_eq!(core2.profiles.list().expect("list").len(), 3);
    let (ev_tx2, ev_rx2) = mpsc::channel::<BridgeEvent>(64);
    let unlocked_handler = Arc::new(
        HeadlessDesktopHandler::build(core2, ev_tx2, false).expect("build unlocked handler"),
    );
    let (c_io2, s_io2) = tokio::io::duplex(256 * 1024);
    let (s_rd2, s_wr2) = tokio::io::split(s_io2);
    let (c_rd2, c_wr2) = tokio::io::split(c_io2);
    let s_task2 = tokio::spawn(async move { serve(s_rd2, s_wr2, unlocked_handler, ev_rx2).await });
    let (client2, _) = BridgeClient::connect(
        c_rd2,
        c_wr2,
        HelloReq {
            protocol: PROTOCOL_VERSION,
            host_version: "0.3.9".into(),
            vault_key: Some(VaultKeyMaterial::new(vec![0xCD; 32])),
        },
    )
    .await
    .expect("unlocked handshake");
    let bundle = client2
        .call("__win_ssh_sync_bundle", json!({}), vec![])
        .await
        .expect("unlocked bundle");
    let rows = bundle["profiles"].as_array().expect("profiles array");
    assert_eq!(rows.len(), 3);
    let find = |id: &str| rows.iter().find(|r| r["id"] == id).expect("profile row");
    let reg = find(p_regular.id.as_str());
    assert_eq!(reg["user"], p_regular.device.user.as_str());
    assert_eq!(reg["hostname"], p_regular.device.hostname.as_str());
    assert_eq!(reg["machineId"], p_regular.device.machine_id.as_str());
    assert_eq!(reg["isLocal"], true);
    assert_eq!(reg["privateKeyPem"], pem);
    assert!(find(p_symlink.id.as_str())["privateKeyPem"].is_null());
    assert!(find(p_oversized.id.as_str())["privateKeyPem"].is_null());

    // 3. After `panic_lock_all`, bundle refuses with `vault_locked` again.
    let _ = client2.call("panic_lock_all", json!({}), vec![]).await;
    let err2 = client2
        .call("__win_ssh_sync_bundle", json!({}), vec![])
        .await
        .expect_err("post-panic bundle must fail");
    assert!(matches!(err2, BridgeError::Rpc { ref code, .. } if code == "vault_locked"), "{err2:?}");

    drop(client2);
    let _ = s_task2.await;
}
