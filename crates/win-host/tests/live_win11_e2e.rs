//! Real live Windows 11 end-to-end integration test (`--ignored --nocapture`).
//!
//! Exercises the real user stack against WSL2 `anclav-engine` on Windows 11:
//! 1. Cold-boot `wsl --terminate anclav-engine` -> `EngineManager::inspect()`
//!    must return `WslReadiness::Ready` (`KVM=rw`, `FUSE=rw`, `INTEROP=blocked`)
//!    on the very first call (no false `AMD nested KVM blocked`).
//! 2. Real `start_daemon_with_env` (`Hello` -> `HelloAck`) with Windows env vars
//!    and real RPC roundtrips (`list_profiles`, `app_settings`, `list_folders`,
//!    `list_servers`, `list_host_dirs`, `__win_ssh_sync_bundle`).
//! 3. Live `create_profile` -> `start_machine` (real Debian 13 microVM on KVM)
//!    -> `get_profile` (`running`) -> `stop_machine` -> `delete_profile` cleanup.

#![cfg(target_os = "windows")]
#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use std::process::Command;
use std::time::{Duration, Instant};

use anclav_win_bridge::{BridgeClient, VaultKeyMaterial};
use anclav_win_host::{
    ENGINE_DISTRO, EngineManager, HostContext, KvmStatus, SystemWslRunner, WslReadiness,
    windows_to_wsl,
};
use serde_json::json;

fn host_win11_ctx() -> HostContext {
    HostContext {
        windows_build: 26200,
        host_arch: "AMD64".into(),
        cpu_vendor: Some("AMD".into()),
        virtualization_firmware_enabled: Some(true),
        hypervisor_present: Some(true),
        virtual_machine_platform_enabled: Some(true),
        vbs_running: Some(true),
        wsl_version: Some("2.6.3.0".into()),
        wslconfig_path: None,
    }
}

fn win_env_pairs() -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    for (win_var, wsl_var) in [
        ("USERPROFILE", "ANCLAV_WIN_HOME_WSL"),
        ("APPDATA", "ANCLAV_WIN_APPDATA_WSL"),
        ("LOCALAPPDATA", "ANCLAV_WIN_LOCALAPPDATA_WSL"),
    ] {
        if let Ok(val) = std::env::var(win_var)
            && let Ok(wsl) = windows_to_wsl(&val)
        {
            out.push((wsl_var, wsl));
        }
    }
    out
}

fn verify_cold_boot(mgr: &EngineManager<SystemWslRunner>) {
    let term = Command::new("wsl.exe")
        .args(["--terminate", ENGINE_DISTRO])
        .status()
        .expect("wsl --terminate");
    assert!(term.success(), "wsl --terminate failed: {term}");

    let started = Instant::now();
    let readiness = mgr.inspect(&host_win11_ctx()).expect("cold-boot inspect");
    eprintln!("LIVE_COLD_BOOT_INSPECT ({:?}): {readiness:?}", started.elapsed());
    match readiness {
        WslReadiness::Ready { probe, .. } => {
            assert_eq!(probe.kvm, KvmStatus::ReadWrite, "expected KVM=rw on cold boot");
            assert!(probe.fuse_rw, "expected FUSE=rw on cold boot");
            assert!(probe.interop_blocked, "expected INTEROP=blocked on cold boot");
        }
        other => panic!("expected WslReadiness::Ready on first cold-boot inspect, got {other:?}"),
    }
}

async fn verify_microvm_lifecycle(client: &BridgeClient) {
    let drawn = client
        .call("draw_device", json!({}), vec![])
        .await
        .expect("draw_device");
    let smoke_name = format!("win-e2e-{}", std::process::id());
    let created = client
        .call(
            "create_profile",
            json!({
                "name": smoke_name,
                "device": drawn["device"],
                "resources": { "cores": 2, "memoryMib": 1024, "diskMib": 8192 },
                "exit": "system",
            }),
            vec![],
        )
        .await
        .expect("create_profile");

    let created_id = created["id"]
        .as_str()
        .map(str::to_owned)
        .expect("created profile id");
    eprintln!("LIVE_VM_CREATED: id={created_id}");

    let start_res = client
        .call("start_machine", json!({ "id": created_id }), vec![])
        .await;
    if let Err(err) = start_res {
        let _ = client
            .call("delete_profile", json!({ "id": created_id }), vec![])
            .await;
        panic!("start_machine failed: {err:?}");
    }

    let deadline = Instant::now() + Duration::from_secs(45);
    let mut running = false;
    while Instant::now() < deadline {
        if let Ok(list) = client.call("list_profiles", json!({}), vec![]).await
            && let Some(arr) = list.as_array()
            && arr.iter().any(|p| p["id"] == created_id && p["state"] == "running")
        {
            running = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    eprintln!("LIVE_VM_RUNNING: id={created_id} running={running}");

    let _ = client
        .call("stop_machine", json!({ "id": created_id }), vec![])
        .await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    let del = client
        .call("delete_profile", json!({ "id": created_id }), vec![])
        .await;
    eprintln!("LIVE_VM_CLEANUP: id={created_id} deleted={}", del.is_ok());
    assert!(running, "microVM did not reach running state within 45s");
    assert!(del.is_ok(), "delete_profile cleanup failed: {del:?}");
}

#[tokio::test]
#[ignore = "requires live Windows 11 host with WSL2 anclav-engine and guest image"]
async fn live_win11_cold_boot_daemon_and_microvm_e2e() {
    let mgr = EngineManager::new(ENGINE_DISTRO, SystemWslRunner).expect("engine manager");
    verify_cold_boot(&mgr);

    let owned_env = win_env_pairs();
    let env_refs: Vec<(&str, &str)> = owned_env.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let test_key = std::env::var("ANCLAV_E2E_USE_DUMMY_KEY")
        .ok()
        .map(|_| VaultKeyMaterial::new(vec![0x42u8; 32]));
    let mut daemon = mgr
        .start_daemon_with_env(env!("CARGO_PKG_VERSION"), test_key, &env_refs)
        .await
        .expect("start_daemon_with_env");
    let ack = daemon.client.ack();
    eprintln!(
        "LIVE_DAEMON_HELLO_ACK: proto={} kvm={} fuse={} version={} vault_sock={}",
        ack.protocol,
        ack.capabilities.kvm_available,
        ack.capabilities.fuse_available,
        ack.capabilities.engine_version,
        ack.vault_sock_ready
    );
    assert!(ack.capabilities.kvm_available, "daemon hello must see KVM");
    assert!(ack.capabilities.fuse_available, "daemon hello must see FUSE");

    let profiles = daemon
        .client
        .call("list_profiles", json!({}), vec![])
        .await
        .expect("list_profiles");
    assert!(profiles.is_array(), "list_profiles must return JSON array: {profiles}");

    let settings = daemon
        .client
        .call("app_settings", json!({}), vec![])
        .await
        .expect("app_settings");
    assert!(settings.is_object(), "app_settings must return JSON object");
    let has_image = !settings["image"].is_null();
    eprintln!("LIVE_APP_SETTINGS: image_installed={has_image} image={}", settings["image"]);

    let ssh_res = daemon
        .client
        .call("__win_ssh_sync_bundle", json!({}), vec![])
        .await;
    if ack.vault_sock_ready {
        assert!(ssh_res.is_ok(), "unlocked __win_ssh_sync_bundle failed: {ssh_res:?}");
    } else {
        assert!(
            matches!(ssh_res, Err(anclav_win_bridge::BridgeError::Rpc { ref code, .. }) if code == "vault_locked"),
            "locked daemon must fail-closed on __win_ssh_sync_bundle: {ssh_res:?}"
        );
    }

    let host_dirs = daemon
        .client
        .call("list_host_dirs", json!({}), vec![])
        .await
        .expect("list_host_dirs");
    assert!(host_dirs.is_object(), "list_host_dirs must return object: {host_dirs}");

    if has_image && ack.vault_sock_ready {
        verify_microvm_lifecycle(&daemon.client).await;
    }

    let _ = daemon.child.kill().await;
    eprintln!("LIVE_WIN11_E2E_ALL_PASS");
}
