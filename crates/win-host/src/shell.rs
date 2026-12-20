//! Windows desktop shell state & native host helpers (`daemon_call`, URL validation,
//! autostart registry constants, `ConPTY` terminal SSH spec, and `rfd` path mapping).

use std::collections::HashMap;
use std::ffi::OsString;
use std::sync::{Arc, Mutex, PoisonError};

use anclav_win_bridge::{BridgeClient, BridgeError};
use serde::Serialize;
use serde_json::Value;

use crate::diag::WslReadiness;
use crate::paths::{PathMapError, windows_to_wsl};
use crate::ws_bridge::ViewWsHandle;
use crate::wsl::{WslCommandSpec, cli_shim_spec_with_env};
use crate::ENGINE_DISTRO;

/// Registry Run key path for per-user Windows login autostart (no admin rights needed).
pub const WIN_AUTOSTART_REG_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
/// Registry value name under [`WIN_AUTOSTART_REG_KEY`].
pub const WIN_AUTOSTART_VALUE: &str = "anclav";

const MAX_PROFILE_ID_LEN: usize = 128;
const WIN_HOME_WSL_ENV: &str = "ANCLAV_WIN_HOME_WSL";

/// Structured error shape matching `CoreErrorData` expected by `web/src/shared/api.ts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WinShellError {
    pub kind: String,
    pub code: String,
    #[serde(skip_serializing_if = "Value::is_null")]
    pub params: Value,
}

impl WinShellError {
    pub fn failed(code: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            kind: "failed".into(),
            code: code.into(),
            params: serde_json::json!({ "detail": detail.into() }),
        }
    }

    pub fn from_bridge(err: BridgeError) -> Self {
        match err {
            BridgeError::Rpc { kind, code, params } => Self { kind, code, params },
            BridgeError::Disconnected => {
                Self::failed("engine_disconnected", "WSL2 engine disconnected")
            }
            other => Self::failed("bridge_error", other.to_string()),
        }
    }
}

#[derive(Debug, Default)]
struct ViewsRegistry {
    active: HashMap<String, ViewWsHandle>,
    close_epochs: HashMap<String, u64>,
    clear_epoch: u64,
}

/// Shared state held by the Windows Tauri shell (`tauri::State<WinShellState>`).
#[derive(Debug)]
pub struct WinShellState {
    readiness: Mutex<WslReadiness>,
    client: Mutex<Option<Arc<BridgeClient>>>,
    views: Mutex<ViewsRegistry>,
}

impl WinShellState {
    pub fn new(initial: WslReadiness) -> Self {
        Self {
            readiness: Mutex::new(initial),
            client: Mutex::new(None),
            views: Mutex::new(ViewsRegistry::default()),
        }
    }

    pub fn set_client(&self, client: Arc<BridgeClient>) {
        let prev = {
            let mut guard = self.client.lock().unwrap_or_else(PoisonError::into_inner);
            if guard.as_ref().is_some_and(|old| Arc::ptr_eq(old, &client)) { return; }
            guard.replace(client)
        };
        if let Some(old) = prev { old.close(); }
    }

    /// Clears the active bridge client, immediately closing its transport (even if
    /// clones are held), and closes all active loopback VNC views so the daemon can
    /// restart cleanly.
    pub fn clear_client(&self) {
        let prev = self.client.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(old) = prev { old.close(); }
        self.close_all_views();
    }

    pub fn client(&self) -> Option<Arc<BridgeClient>> {
        self.client.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    pub fn readiness(&self) -> WslReadiness {
        self.readiness.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    pub fn set_readiness(&self, next: WslReadiness) {
        *self.readiness.lock().unwrap_or_else(PoisonError::into_inner) = next;
    }

    /// Forwards a Tauri command to `anclav-daemon --stdio` over the private stdio mux.
    pub async fn daemon_call(
        &self,
        command: String,
        args: Value,
        headers: Vec<(String, String)>,
    ) -> Result<Value, WinShellError> {
        if command.is_empty() || command == "daemon_call" || command.starts_with("__") {
            return Err(WinShellError::failed("invalid_command", "recursive, internal, or empty daemon_call"));
        }
        self.dispatch_daemon_call(command, args, headers).await
    }

    /// Forwards a trusted host-initiated RPC (including internal `__win_*` hooks)
    /// to `anclav-daemon --stdio`. Must never be exposed directly to `WebView` IPC.
    pub async fn internal_daemon_call(&self, cmd: String, args: Value) -> Result<Value, WinShellError> {
        if cmd.is_empty() || cmd == "daemon_call" {
            return Err(WinShellError::failed("invalid_command", "recursive or empty internal_daemon_call"));
        }
        self.dispatch_daemon_call(cmd, args, Vec::new()).await
    }

    async fn dispatch_daemon_call(
        &self,
        command: String,
        args: Value,
        headers: Vec<(String, String)>,
    ) -> Result<Value, WinShellError> {
        let client = self
            .client
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
            .ok_or_else(|| WinShellError::failed("engine_not_ready", "WSL2 engine is not running"))?;
        // Do NOT clear `self.client` on `BridgeError::Disconnected` here: the
        // event/reconnect loop owns client teardown and checks `daemon_epoch`
        // to decide whether to trigger auto-reconnect.
        client.call(command, args, headers).await.map_err(WinShellError::from_bridge)
    }

    /// Snapshots `(profile_close_epoch, clear_epoch)` before opening a view stream.
    pub fn snapshot_view_epoch(&self, id: &str) -> (u64, u64) {
        let guard = self.views.lock().unwrap_or_else(PoisonError::into_inner);
        (guard.close_epochs.get(id).copied().unwrap_or(0), guard.clear_epoch)
    }

    /// Tracks a VNC loopback WebSocket bridge handle under `profile_id` (closing any prior one).
    pub fn track_view(&self, profile_id: String, handle: ViewWsHandle) {
        let prev = self.views.lock().unwrap_or_else(PoisonError::into_inner).active.insert(profile_id, handle);
        if let Some(old) = prev { old.close(); }
    }

    /// Atomically tracks a VNC bridge only if `expected` is still the active bridge
    /// client and neither `close_view(profile_id)` nor `close_all_views()` ran since `snap`.
    pub fn track_view_if_client(
        &self,
        profile_id: String,
        handle: ViewWsHandle,
        expected: &Arc<BridgeClient>,
        snap: (u64, u64),
    ) -> bool {
        let mut guard = self.views.lock().unwrap_or_else(PoisonError::into_inner);
        let cur_key = guard.close_epochs.get(&profile_id).copied().unwrap_or(0);
        if cur_key != snap.0
            || guard.clear_epoch != snap.1
            || !self.client().is_some_and(|cur| Arc::ptr_eq(&cur, expected))
        {
            drop(guard);
            handle.close();
            return false;
        }
        let prev = guard.active.insert(profile_id, handle);
        drop(guard);
        if let Some(old) = prev { old.close(); }
        true
    }

    /// Closes and removes a single profile's loopback VNC WebSocket bridge if active,
    /// advancing its per-profile close epoch to reject any in-flight `open_view_ws`.
    pub fn close_view(&self, profile_id: &str) -> bool {
        let prev = {
            let mut guard = self.views.lock().unwrap_or_else(PoisonError::into_inner);
            let entry = guard.close_epochs.entry(profile_id.to_owned()).or_insert(0);
            *entry = entry.wrapping_add(1);
            guard.active.remove(profile_id)
        };
        if let Some(handle) = prev { handle.close(); true } else { false }
    }

    /// Returns the number of currently active loopback VNC WebSocket bridges (pruning finished ones).
    pub fn open_view_count(&self) -> usize {
        let mut guard = self.views.lock().unwrap_or_else(PoisonError::into_inner);
        guard.active.retain(|_, h| !h.is_finished());
        guard.active.len()
    }

    /// Closes and removes all active loopback VNC WebSocket bridges (e.g. on panic-lock or quit).
    pub fn close_all_views(&self) {
        let handles: Vec<ViewWsHandle> = {
            let mut guard = self.views.lock().unwrap_or_else(PoisonError::into_inner);
            guard.clear_epoch = guard.clear_epoch.wrapping_add(1);
            guard.close_epochs.clear();
            guard.active.drain().map(|(_, h)| h).collect()
        };
        for handle in handles { handle.close(); }
    }
}

/// Validates that an external URL uses strictly `http://` or `https://`, has a non-empty
/// host, and contains no control characters, whitespace, or shell quote characters.
pub fn validate_external_url(url: &str) -> Result<&str, &'static str> {
    if url.chars().any(|c| c.is_control() || c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>' | '`')) {
        return Err("url contains disallowed characters");
    }
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .ok_or("only http:// and https:// URLs are permitted")?;
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    if host.is_empty() {
        return Err("url is missing a host");
    }
    Ok(url)
}

/// Converts a folder selected via `rfd` on Windows (`C:\Users\dev\repo`) into the
/// WSL2 mount path (`/mnt/c/Users/dev/repo`) passed to `anclav-daemon`.
pub fn map_picked_project_dir(win_path: &str) -> Result<String, PathMapError> {
    windows_to_wsl(win_path)
}

fn terminal_ssh_spec_with_win_home(
    profile_id: &str,
    userprofile: Option<&str>,
) -> Result<WslCommandSpec, &'static str> {
    if profile_id.is_empty()
        || profile_id.len() > MAX_PROFILE_ID_LEN
        || profile_id.starts_with('-')
        || !profile_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    {
        return Err("invalid profile_id");
    }
    let win_home = userprofile
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|raw| windows_to_wsl(raw).ok());
    let mut extra_env: Vec<(&str, &str)> = Vec::new();
    if let Some(dir) = win_home.as_deref() {
        extra_env.push((WIN_HOME_WSL_ENV, dir));
    }
    cli_shim_spec_with_env(
        ENGINE_DISTRO,
        [
            OsString::from("ssh"),
            OsString::from("--"),
            OsString::from(profile_id),
        ],
        &extra_env,
    )
    .map_err(|_| "invalid engine distro")
}

/// Builds the exact `wsl.exe` invocation used by `ConPTY` (`portable-pty`) to open an
/// interactive SSH session inside a machine without exposing any local TCP port.
/// Forwards `ANCLAV_WIN_HOME_WSL` (from `%USERPROFILE%`) so `ServerKey::Own`
/// servers reconnect cleanly from `ConPTY` and external terminals.
pub fn terminal_ssh_spec(profile_id: &str) -> Result<WslCommandSpec, &'static str> {
    let userprofile = std::env::var("USERPROFILE").ok();
    terminal_ssh_spec_with_win_home(profile_id, userprofile.as_deref())
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn daemon_call_rejects_empty_recursive_and_internal_commands() {
        let state = WinShellState::new(WslReadiness::Checking);
        for cmd in [
            "",
            "daemon_call",
            "__win_main_reloaded",
            "__win_ssh_sync_bundle",
            "__internal_hook",
        ] {
            let err = state
                .daemon_call(cmd.to_owned(), serde_json::json!({}), vec![])
                .await
                .expect_err("must reject disallowed command");
            assert_eq!(err.code, "invalid_command", "cmd={cmd}");
        }
    }

    #[tokio::test]
    async fn internal_daemon_call_allows_internal_prefix_and_rejects_empty_or_recursive() {
        let state = WinShellState::new(WslReadiness::Checking);
        let err = state
            .internal_daemon_call("__win_ssh_sync_bundle".to_owned(), serde_json::json!({}))
            .await
            .expect_err("no engine client attached");
        assert_eq!(err.code, "engine_not_ready");

        for cmd in ["", "daemon_call"] {
            let err = state
                .internal_daemon_call(cmd.to_owned(), serde_json::json!({}))
                .await
                .expect_err("must reject empty or recursive internal call");
            assert_eq!(err.code, "invalid_command", "cmd={cmd}");
        }
    }

    #[test]
    fn terminal_ssh_spec_forwards_win_home_wsl_when_userprofile_valid() {
        let spec = terminal_ssh_spec_with_win_home("prof-1", Some(r"C:\Users\dev"))
            .expect("valid terminal ssh spec");
        assert!(spec.cleared_env.contains(&OsString::from("WSLENV")));
        assert!(spec.args.contains(&OsString::from("/usr/bin/env")));
        assert!(spec.args.contains(&OsString::from("ANCLAV_WIN_HOME_WSL=/mnt/c/Users/dev")));
        assert_eq!(
            &spec.args[spec.args.len() - 3..],
            [OsString::from("ssh"), OsString::from("--"), OsString::from("prof-1")]
        );

        for unset in [None, Some(""), Some("   "), Some(r"\\server\share")] {
            let plain = terminal_ssh_spec_with_win_home("prof-1", unset).expect("plain spec");
            assert!(!plain.args.contains(&OsString::from("/usr/bin/env")), "unset={unset:?}");
        }
        assert!(terminal_ssh_spec_with_win_home("-bad", Some(r"C:\Users\dev")).is_err());
    }

    #[tokio::test]
    async fn track_view_if_client_enforces_per_profile_clear_and_client_epochs() {
        use anclav_win_bridge::{
            BoxFuture, BridgeHandler, Capabilities, HelloAck, HelloReq, PROTOCOL_VERSION,
            ProjectDirty, RpcError, RpcRequest, StreamKind, StreamStarter, serve,
        };
        struct Noop;
        impl BridgeHandler for Noop {
            fn on_hello(&self, _: HelloReq) -> BoxFuture<'_, Result<HelloAck, BridgeError>> {
                let capabilities = Capabilities {
                    kvm_available: false, kvm_reason: None, fuse_available: false,
                    engine_version: "test".into(), arch: "x86_64".into(),
                };
                Box::pin(async move { Ok(HelloAck { protocol: PROTOCOL_VERSION, capabilities, vault_sock_ready: false }) })
            }
            fn on_rpc(&self, _: RpcRequest) -> BoxFuture<'_, Result<Value, RpcError>> { Box::pin(async { Ok(serde_json::json!({})) }) }
            fn on_stream(&self, _: StreamKind) -> BoxFuture<'_, Result<StreamStarter, String>> { Box::pin(async { Ok(Box::new(|_| {}) as StreamStarter) }) }
            fn on_project_dirty(&self, _: ProjectDirty) -> BoxFuture<'_, ()> { Box::pin(async {}) }
        }
        let ((c2s_w, c2s_r), (s2c_w, s2c_r)) = (tokio::io::duplex(4096), tokio::io::duplex(4096));
        let (_tx, ev_rx) = tokio::sync::mpsc::channel(4);
        let server = tokio::spawn(async move { serve(c2s_r, s2c_w, Arc::new(Noop), ev_rx).await });
        let hello = HelloReq { protocol: PROTOCOL_VERSION, host_version: "0.0.0-test".into(), vault_key: None };
        let (client, _) = BridgeClient::connect(s2c_r, c2s_w, hello).await.expect("connect");
        let client = Arc::new(client);
        let make_view = |id: &str| {
            let c = Arc::clone(&client);
            let profile_id = id.to_owned();
            async move {
                let s = c.open_stream(StreamKind::View { profile_id }).await.expect("stream");
                crate::ws_bridge::start_view_ws(s).await.expect("ws").1
            }
        };

        let shell = WinShellState::new(WslReadiness::Checking);
        shell.set_client(Arc::clone(&client));
        let (snap_p1, snap_p2) = (shell.snapshot_view_epoch("p1"), shell.snapshot_view_epoch("p2"));
        assert!(!shell.close_view("p1"));
        assert!(!shell.track_view_if_client("p1".into(), make_view("p1").await, &client, snap_p1));
        assert_eq!(shell.open_view_count(), 0);
        assert!(shell.track_view_if_client("p2".into(), make_view("p2").await, &client, snap_p2));
        assert_eq!(shell.open_view_count(), 1);

        let snap_p1_next = shell.snapshot_view_epoch("p1");
        shell.close_all_views();
        assert!(!shell.track_view_if_client("p1".into(), make_view("p1").await, &client, snap_p1_next));
        assert_eq!(shell.open_view_count(), 0);

        let view_stale_client = make_view("p1").await;
        shell.clear_client();
        let snap_cleared = shell.snapshot_view_epoch("p1");
        assert!(!shell.track_view_if_client("p1".into(), view_stale_client, &client, snap_cleared));
        server.abort();
    }
}
