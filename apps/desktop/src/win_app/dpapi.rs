//! Native Win32 DPAPI (`CryptProtectData` / `CryptUnprotectData`) `CurrentUser`
//! master-key protector (`< 1ms`, zero `.NET`/`PowerShell` exposure, works under
//! `PowerShell` Constrained Language Mode).

use anclav_win_host::MasterKeyProtector;
use zeroize::Zeroizing;

use crate::win_app::win32_ffi;

#[derive(Debug, Default, Clone, Copy)]
pub struct WindowsDpapiProtector;

impl MasterKeyProtector for WindowsDpapiProtector {
    fn protect(&self, plaintext: &[u8]) -> Result<Vec<u8>, String> {
        win32_ffi::dpapi_protect(plaintext)
    }

    fn unprotect(&self, ciphertext: &[u8]) -> Result<Zeroizing<Vec<u8>>, String> {
        win32_ffi::dpapi_unprotect(ciphertext)
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn dpapi_roundtrip_and_tamper_rejection() {
        let protector = WindowsDpapiProtector;
        let key = [0x5Au8; 32];
        let sealed = protector.protect(&key).expect("dpapi protect");
        assert_ne!(sealed.as_slice(), &key);
        let unsealed = protector.unprotect(&sealed).expect("dpapi unprotect");
        assert_eq!(unsealed.as_slice(), &key);
        let mut tampered = sealed;
        if let Some(last) = tampered.last_mut() {
            *last ^= 0xFF;
        }
        assert!(protector.unprotect(&tampered).is_err());
    }

    #[tokio::test]
    #[ignore = "requires live Windows 11 host with WSL2 anclav-engine and guest image"]
    async fn live_win11_dpapi_vault_and_microvm_e2e() {
        use std::time::{Duration, Instant};

        use anclav_win_bridge::VaultKeyMaterial;
        use anclav_win_host::{ENGINE_DISTRO, EngineManager, SealedKeyStore, SystemWslRunner};
        use serde_json::json;

        let key_path = crate::win_app::engine::vault_key_path().expect("LOCALAPPDATA");
        let master = SealedKeyStore::new(key_path, WindowsDpapiProtector)
            .load_or_create()
            .expect("dpapi load_or_create vault.key");
        let wire_key = VaultKeyMaterial::new(master.as_bytes().to_vec());

        let mgr = EngineManager::new(ENGINE_DISTRO, SystemWslRunner).expect("engine manager");
        let mut daemon = mgr
            .start_daemon_with_env(env!("CARGO_PKG_VERSION"), Some(wire_key), &[])
            .await
            .expect("start_daemon_with_env");
        let ack = daemon.client.ack();
        eprintln!("LIVE_DPAPI_HELLO: kvm={} fuse={} vault_sock={}", ack.capabilities.kvm_available, ack.capabilities.fuse_available, ack.vault_sock_ready);
        assert!(ack.vault_sock_ready, "DPAPI-unlocked daemon must report vault_sock_ready=true");

        let ssh = daemon
            .client
            .call("__win_ssh_sync_bundle", json!({}), vec![])
            .await
            .expect("__win_ssh_sync_bundle");
        assert!(ssh.is_object(), "ssh sync bundle must be JSON object");

        let drawn = daemon.client.call("draw_device", json!({}), vec![]).await.expect("draw_device");
        let smoke_name = format!("win-e2e-{}", std::process::id());
        let created = daemon
            .client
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
        let id = created["id"].as_str().map(str::to_owned).expect("profile id");
        eprintln!("LIVE_DPAPI_VM_CREATED: id={id}");

        let start = daemon.client.call("start_machine", json!({ "id": id }), vec![]).await;
        if let Err(err) = start {
            let _ = daemon.client.call("delete_profile", json!({ "id": id }), vec![]).await;
            panic!("start_machine failed: {err:?}");
        }

        let deadline = Instant::now() + Duration::from_secs(45);
        let mut running = false;
        while Instant::now() < deadline {
            if let Ok(list) = daemon.client.call("list_profiles", json!({}), vec![]).await
                && list.as_array().is_some_and(|a| a.iter().any(|p| p["id"] == id && p["state"] == "running"))
            {
                running = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        eprintln!("LIVE_DPAPI_VM_RUNNING: id={id} running={running}");

        let _ = daemon.client.call("stop_machine", json!({ "id": id }), vec![]).await;
        tokio::time::sleep(Duration::from_secs(2)).await;
        let del = daemon.client.call("delete_profile", json!({ "id": id }), vec![]).await;
        eprintln!("LIVE_DPAPI_VM_CLEANUP: id={id} deleted={}", del.is_ok());

        let _ = daemon.child.kill().await;
        assert!(running, "local Debian 13 microVM did not reach running state within 45s");
        assert!(del.is_ok(), "delete_profile cleanup failed: {del:?}");
        eprintln!("LIVE_DPAPI_MICROVM_E2E_PASS");
    }
}
