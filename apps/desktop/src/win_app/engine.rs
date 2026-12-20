//! WSL2 `anclav-engine` bootstrap, lazy host diagnostics, daemon auto-reconnect,
//! 9p project watcher hydration, and panic-lock teardown.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use anclav_win_bridge::{BridgeClient, HelloReq, HostActionHandler, PROTOCOL_VERSION, VaultKeyMaterial};
use anclav_win_host::{
    ENGINE_DISTRO, HostSummary, SealedKeyStore, WinShellError, WslReadiness, spawn_daemon_with_env,
};
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::mpsc;

use crate::win_app::dpapi::WindowsDpapiProtector;
use crate::win_app::host_actions::WinHostActionHandler;
use crate::win_app::os_ops::{build_daemon_wsl_env, clear_vault_locked_sentinel, write_vault_locked_sentinel};
use crate::win_app::project_ops::{hydrate_project_watchers, install_project_watcher};
use crate::win_app::win32_fs::VaultReadyMutex;
use crate::win_app::{WIN_ENGINE_STATUS_EVENT, WinAppState, focus_main, ssh_config, win32_clipboard};

#[path = "engine_inspect.rs"]
mod inspect;

const RECONNECT_BACKOFFS: [Duration; 2] = [Duration::from_secs(1), Duration::from_secs(3)];
const PANIC_LOCK_TIMEOUT: Duration = Duration::from_secs(15);
const SSH_SYNC_DEBOUNCE: Duration = Duration::from_millis(150);
static SSH_SYNC_COALESCE: Mutex<(bool, bool)> = Mutex::new((false, false));

struct CoalesceResetGuard(bool);
impl Drop for CoalesceResetGuard {
    fn drop(&mut self) {
        if self.0 { *SSH_SYNC_COALESCE.lock().unwrap_or_else(PoisonError::into_inner) = (false, false); }
    }
}

pub(crate) fn readiness_host(readiness: &WslReadiness) -> Option<HostSummary> { readiness.host_summary().cloned() }
pub(crate) fn engine_error(stage: &str, detail: impl Into<String>, host: Option<HostSummary>) -> WslReadiness {
    WslReadiness::EngineError { stage: stage.to_owned(), detail: detail.into(), host }
}

fn fail_bootstrap_locked(app_state: &WinAppState, stage: &str, detail: impl Into<String>, host: Option<HostSummary>, preserve_locked: bool) -> WslReadiness {
    let current = app_state.shell.readiness();
    if app_state.app_exiting.load(Ordering::Acquire)
        || (preserve_locked && matches!(current, WslReadiness::Locked { .. }))
    {
        return current;
    }
    let failed = engine_error(stage, detail, host);
    app_state.shell.set_readiness(failed.clone());
    failed
}

/// Reads the current committed `WslReadiness` under `status_emit_lock` and emits
/// `WIN_ENGINE_STATUS_EVENT`, preventing stale snapshots from overtaking newer states.
pub(crate) fn emit_current_readiness(app: &AppHandle) -> WslReadiness {
    let state = app.state::<WinAppState>();
    let _emit = state.status_emit_lock.lock().unwrap_or_else(PoisonError::into_inner);
    let current = state.shell.readiness();
    let _ = app.emit(WIN_ENGINE_STATUS_EVENT, &current);
    current
}

pub(crate) fn fail_bootstrap_if_current(
    app_state: &WinAppState, expected_epoch: u64, stage: &str, detail: impl Into<String>, host: Option<HostSummary>,
) -> Option<WslReadiness> {
    let _life = app_state.lifecycle_lock.lock().unwrap_or_else(PoisonError::into_inner);
    if app_state.is_bootstrap_stale(expected_epoch) { return None; }
    Some(fail_bootstrap_locked(app_state, stage, detail, host, false))
}

/// Single-flight WSL2 inspection, first-run rootfs import, DPAPI key load, and
/// `anclav-daemon --stdio` launch (all blocking subprocesses run on `spawn_blocking`).
pub async fn bootstrap_engine(app: &AppHandle) -> WslReadiness {
    let start_epoch = app.state::<WinAppState>().daemon_epoch.load(Ordering::Acquire);
    let _ = bootstrap_engine_inner(app, start_epoch, false).await;
    app.state::<WinAppState>().shell.readiness()
}

async fn stop_for_sync_restart(state: &WinAppState, expected_epoch: u64) -> Option<u64> {
    let (next_epoch, old_watcher, child) = {
        let _life = state.lifecycle_lock.lock().unwrap_or_else(PoisonError::into_inner);
        if state.is_bootstrap_stale(expected_epoch) { return None; }
        let next = state.bump_daemon_epoch();
        let (w, c) = state.teardown_daemon_locked();
        (next, w, c)
    };
    WinAppState::finish_graceful_teardown(old_watcher, child).await;
    (!state.is_bootstrap_stale(next_epoch)).then_some(next_epoch)
}

async fn bootstrap_engine_inner(app: &AppHandle, mut expected_epoch: u64, skip_if_running: bool) -> Option<WslReadiness> {
    let state = app.state::<WinAppState>();
    let _single_flight = state.bootstrap_lock.lock().await;
    if state.is_bootstrap_stale(expected_epoch) || (skip_if_running && state.shell.client().is_some()) {
        return None;
    }

    let (tarball, install_dir) = (inspect::find_bundled_rootfs(app), inspect::engine_install_dir());
    let (readiness, synced) = tokio::task::spawn_blocking(move || inspect::inspect_and_import(tarball, install_dir))
        .await
        .unwrap_or_else(|err| (engine_error("inspect", err.to_string(), None), false));
    if state.is_bootstrap_stale(expected_epoch) { return None; }

    let host = readiness_host(&readiness);
    let can_run = matches!(readiness, WslReadiness::Ready { .. } | WslReadiness::RemoteOnly { .. });
    if !can_run {
        if !state.stop_daemon_graceful_if_current(expected_epoch, Some(readiness)).await { return None; }
        state.terminals.close_all();
        return Some(emit_current_readiness(app));
    }
    let already_running = {
        let _life = state.lifecycle_lock.lock().unwrap_or_else(PoisonError::into_inner);
        if state.is_bootstrap_stale(expected_epoch) { return None; }
        let running = state.shell.client().is_some();
        if running && !synced { state.shell.set_readiness(readiness.clone()); }
        running
    };
    if already_running {
        if !synced { return Some(emit_current_readiness(app)); }
        let next_epoch = stop_for_sync_restart(&state, expected_epoch).await?;
        expected_epoch = next_epoch;
    }
    match launch_daemon_bridge(app, &state, &readiness, host, expected_epoch).await {
        BridgeLaunch::Started | BridgeLaunch::Failed => Some(emit_current_readiness(app)),
        BridgeLaunch::Aborted => None,
    }
}

enum BridgeLaunch { Started, Failed, Aborted }

async fn abort_bridge_launch(client: Arc<BridgeClient>, child: tokio::process::Child) -> BridgeLaunch {
    drop(client);
    WinAppState::finish_graceful_teardown(None, Some(child)).await;
    BridgeLaunch::Aborted
}

fn launch_failure(app_state: &WinAppState, expected_epoch: u64, stage: &str, detail: String, host: Option<HostSummary>) -> BridgeLaunch {
    if fail_bootstrap_if_current(app_state, expected_epoch, stage, detail, host).is_some() { BridgeLaunch::Failed } else { BridgeLaunch::Aborted }
}

async fn launch_daemon_bridge(
    app: &AppHandle, state: &WinAppState, readiness: &WslReadiness, host: Option<HostSummary>, expected_epoch: u64,
) -> BridgeLaunch {
    let vault_key = match tokio::task::spawn_blocking(load_sealed_master_key).await
        .map_err(|err| format!("task error: {err}"))
        .and_then(std::convert::identity)
    {
        Ok(key) => Some(key),
        Err(err) => {
            eprintln!("anclav-win: refused vault key ({err})");
            return launch_failure(state, expected_epoch, "vault_key", err, host);
        }
    };
    if state.is_bootstrap_stale(expected_epoch) { return BridgeLaunch::Aborted; }

    let hello = HelloReq { protocol: PROTOCOL_VERSION, host_version: env!("CARGO_PKG_VERSION").to_owned(), vault_key };
    let host_actions: Arc<dyn HostActionHandler> = Arc::new(WinHostActionHandler::new(app.clone()));
    let owned_env = build_daemon_wsl_env();
    let extra_env: Vec<(&str, &str)> = owned_env.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let proc = match spawn_daemon_with_env(ENGINE_DISTRO, &extra_env, hello, Some(host_actions)).await {
        Ok(p) => p,
        Err(err) => {
            eprintln!("anclav-win: daemon start failed ({err})");
            return launch_failure(state, expected_epoch, "daemon_start", err.to_string(), host);
        }
    };

    let (client, child) = (Arc::new(proc.client), proc.child);
    if state.is_bootstrap_stale(expected_epoch) { return abort_bridge_launch(client, child).await; }
    let _ = tokio::task::spawn_blocking(clear_vault_locked_sentinel).await;
    let commit = {
        let _life = state.lifecycle_lock.lock().unwrap_or_else(PoisonError::into_inner);
        if state.is_bootstrap_stale(expected_epoch) {
            Err(child)
        } else {
            let old_watcher = install_project_watcher(state, &client);
            state.close_all_forwards();
            state.shell.close_all_views();
            let epoch = state.bump_daemon_epoch();
            state.shell.set_client(Arc::clone(&client));
            let old_child = state.daemon_child.lock().unwrap_or_else(PoisonError::into_inner).replace(child);
            if client.ack().vault_sock_ready {
                match VaultReadyMutex::acquire() {
                    Ok(g) => *state.vault_ready_mutex.lock().unwrap_or_else(PoisonError::into_inner) = Some(g),
                    Err(e) => eprintln!("anclav-win: vault-ready mutex failed ({e})"),
                }
            }
            state.shell.set_readiness(readiness.clone());
            Ok((epoch, old_watcher, old_child))
        }
    };
    let (epoch, old_watcher, old_child) = match commit {
        Ok(v) => v, Err(c) => return abort_bridge_launch(client, c).await,
    };
    drop(old_child);
    WinAppState::drop_watcher_async(old_watcher);

    spawn_event_and_reconnect_task(app.clone(), epoch, proc.events, host);
    tauri::async_runtime::spawn(hydrate_project_watchers(client, app.clone()));
    let sync_app = app.clone();
    tauri::async_runtime::spawn(async move { ssh_config::sync_if_enabled(&sync_app.state::<WinAppState>()).await; });
    BridgeLaunch::Started
}

fn schedule_ssh_sync(app: &AppHandle) {
    {
        let mut state = SSH_SYNC_COALESCE.lock().unwrap_or_else(PoisonError::into_inner);
        state.1 = true;
        if state.0 { return; }
        state.0 = true;
        state.1 = false;
    }
    let mut guard = CoalesceResetGuard(true);
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(SSH_SYNC_DEBOUNCE).await;
            SSH_SYNC_COALESCE.lock().unwrap_or_else(PoisonError::into_inner).1 = false;
            ssh_config::sync_if_enabled(&app.state::<WinAppState>()).await;
            let more = {
                let mut state = SSH_SYNC_COALESCE.lock().unwrap_or_else(PoisonError::into_inner);
                if state.1 { state.1 = false; true } else { state.0 = false; guard.0 = false; false }
            };
            if !more { break; }
        }
    });
}

fn reconcile_profiles_state(st: &WinAppState, payload: &Value) {
    let Some(items) = payload.as_array() else { return };
    let mut live = HashSet::new();
    for p in items {
        let Some(id) = p.get("id").and_then(Value::as_str) else { continue };
        if matches!(p.get("state").and_then(Value::as_str), Some("running" | "starting")) {
            live.insert(id);
        } else {
            st.close_forwards_for(id);
            st.shell.close_view(id);
        }
    }
    st.close_forwards_not_in(&live);
}

fn reconcile_ports_state(st: &WinAppState, payload: &Value) {
    let Some(id) = payload.get("id").and_then(Value::as_str) else { return };
    let Some(ports) = payload.get("ports").and_then(Value::as_array) else { return };
    let open: HashSet<u16> = ports.iter()
        .filter(|p| p.get("hostPort").and_then(Value::as_u64).is_some_and(|hp| u16::try_from(hp).is_ok_and(|n| n > 0)))
        .filter_map(|p| p.get("guestPort").and_then(Value::as_u64).and_then(|gp| u16::try_from(gp).ok()))
        .collect();
    st.reconcile_profile_ports(id, &open);
}

fn spawn_event_and_reconnect_task(
    ev_app: AppHandle, epoch: u64, mut events: mpsc::Receiver<anclav_win_bridge::BridgeEvent>, ev_host: Option<HostSummary>,
) {
    tauri::async_runtime::spawn(async move {
        while let Some(ev) = events.recv().await {
            if ev.name == "profiles" { reconcile_profiles_state(&ev_app.state::<WinAppState>(), &ev.payload); }
            else if ev.name == "ports" { reconcile_ports_state(&ev_app.state::<WinAppState>(), &ev.payload); }
            let _ = ev_app.emit(&ev.name, &ev.payload);
            if ev.name == "profiles" { schedule_ssh_sync(&ev_app); }
            else if ev.name == "transfer:staged" { focus_main(&ev_app); }
        }
        let (old_watcher, old_child, disconnected) = {
            let st = ev_app.state::<WinAppState>();
            let _life = st.lifecycle_lock.lock().unwrap_or_else(PoisonError::into_inner);
            if st.daemon_epoch.load(Ordering::Acquire) == epoch {
                let (w, c) = st.teardown_daemon_locked();
                let err = (!st.app_exiting.load(Ordering::Acquire))
                    .then(|| fail_bootstrap_locked(&st, "daemon_disconnected", "", ev_host, true));
                (w, c, err)
            } else { (None, None, None) }
        };
        drop(old_child);
        WinAppState::drop_watcher_async(old_watcher);
        let Some(err) = disconnected else { return };
        if matches!(err, WslReadiness::Locked { .. }) { return; }
        if !ev_app.state::<WinAppState>().is_bootstrap_stale(epoch) { let _ = emit_current_readiness(&ev_app); }
        for delay in RECONNECT_BACKOFFS {
            tokio::time::sleep(delay).await;
            {
                let st = ev_app.state::<WinAppState>();
                if st.is_bootstrap_stale(epoch) || st.shell.client().is_some() { return; }
            }
            if bootstrap_engine_inner(&ev_app, epoch, true).await.is_none() { return; }
            if ev_app.state::<WinAppState>().shell.client().is_some() { return; }
        }
    });
}

/// Serializes against `bootstrap_lock`, invalidates the daemon epoch, clears the
/// Windows ephemeral clipboard, forwards `panic_lock_all` (bounded to 15s), closes
/// views/terminals/forwards, tears down the daemon, and emits `WslReadiness::Locked`.
pub(crate) async fn execute_panic_lock_all(app: &AppHandle, state: &WinAppState) -> Result<Value, WinShellError> {
    state.invalidate_daemon_epoch();
    state.bump_ssh_sync_epoch();
    let _single_flight = state.bootstrap_lock.lock().await;
    state.invalidate_daemon_epoch();
    state.bump_ssh_sync_epoch();
    // 1. Write vault.locked sentinel & wipe materialized keys/clipboard BEFORE releasing mutex or RPC.
    let ssh_epoch = Arc::clone(&state.ssh_sync_epoch);
    let _ = tokio::task::spawn_blocking(move || {
        write_vault_locked_sentinel();
        ssh_epoch.fetch_add(1, Ordering::AcqRel);
        ssh_config::purge_materialized_ssh_keys();
        win32_clipboard::clear_ephemeral_now();
        win32_clipboard::clear_tmp_paste_dir();
    }).await;
    *state.vault_ready_mutex.lock().unwrap_or_else(PoisonError::into_inner) = None;

    let host = readiness_host(&state.shell.readiness());
    let call = state.shell.daemon_call("panic_lock_all".into(), json!({}), vec![]);
    let res = tokio::time::timeout(PANIC_LOCK_TIMEOUT, call).await
        .unwrap_or_else(|_| Err(WinShellError::failed("panic_lock_timeout", "panic lock timed out; local engine teardown completed")));
    state.terminals.close_all();
    state.stop_daemon_graceful_with_readiness(Some(WslReadiness::Locked { host })).await;
    let _ = emit_current_readiness(app);
    res
}

fn load_sealed_master_key() -> Result<VaultKeyMaterial, String> {
    let path = vault_key_path().ok_or_else(|| "LOCALAPPDATA is unset".to_owned())?;
    SealedKeyStore::new(path, WindowsDpapiProtector).load_or_create().map_err(|e| e.to_string())
}
pub(crate) fn vault_key_path() -> Option<PathBuf> { std::env::var_os("LOCALAPPDATA").map(|p| PathBuf::from(p).join("anclav").join("vault.key")) }

/// Throttled (30s per profile) async idle-timer touch for active Windows `ConPTY` sessions.
pub(crate) fn touch_terminal_activity_if_due(state: &WinAppState, profile_id: &str) {
    if !state.terminals.claim_activity_touch(profile_id, std::time::Instant::now()) { return; }
    let Some(client) = state.shell.client() else { return };
    let id = profile_id.to_owned();
    tauri::async_runtime::spawn(async move {
        let _ = client.call("snooze_profile_idle", json!({ "id": id, "minutes": 1 }), vec![]).await;
    });
}

#[cfg(test)]
#[allow(clippy::expect_used)]
#[path = "engine_tests.rs"]
mod tests;
