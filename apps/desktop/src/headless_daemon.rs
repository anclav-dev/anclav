//! Headless WSL2 daemon (`anclav-daemon --stdio`) built directly over Tauri 2's
//! `MockRuntime` — serves all 300+ commands in `commands.rs` with zero duplication,
//! zero GTK/WebKit/X11 dependencies, capability ACL enforcement, background
//! monitors, live `app.emit(...)` event forwarding, and full-duplex `UnixStream`
//! bridges for `view.sock` / `ssh.sock` (with symlink checks and viewer leases).

#[path = "headless_daemon_streams.rs"]
mod streams;
#[path = "headless_host_actions.rs"]
pub(crate) mod host_actions;
#[path = "headless_vault_sock.rs"]
pub(crate) mod vault_sock;

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use anclav_app::MachineRuntime;
use anclav_domain::ProfileId;
use anclav_win_bridge::{
    BoxFuture, BridgeError, BridgeEvent, BridgeHandler, Capabilities, HelloAck, HelloReq,
    HostActionSender, PROTOCOL_VERSION, ProjectDirty, RpcError, RpcRequest, StreamKind,
    StreamStarter,
};
use serde_json::{Value, json};
use tauri::ipc::{CallbackFn, InvokeBody, InvokeResponse, InvokeResponseBody};
use tauri::test::{INVOKE_KEY, MockRuntime, mock_builder};
use tauri::webview::InvokeRequest;
use tauri::{Emitter, Listener, Manager, Url, Webview, WebviewUrl, WebviewWindowBuilder};
use tokio::sync::{mpsc, oneshot};
use zeroize::Zeroizing;

use crate::Shared;
use crate::core::Core;

const EXPECTED_VAULT_KEY_LEN: usize = 32;
const EVENT_QUEUE: usize = 256;
const MAX_FORWARDED_HEADERS: usize = 8;
const MAX_HEADER_VALUE_LEN: usize = 256;

const MAIN_CAPABILITY: &str = include_str!("../capabilities/main.json");

/// Events emitted by `apps/desktop` that are forwarded from WSL2 to Windows `WebView2`.
const FORWARDED_EVENTS: &[&str] = &[
    "profiles", "folders", "machine-error", "projects",
    "ports", "harnesses", "connections", "machine-events",
    "exit-reach", "browser-state", "browser-page", "browser:popped-out",
    "browser:dock", "terminal-settings", "terminal-moved", "terminal-ended",
    "server-install", "server-restarts", "proxy-check", "image-download",
    "browser-update-progress", "secrets-move", "transfer:staged", "transfer:list-changed",
    "profile-connect-step", "tool-asks", "app-update", "ui-size",
    "language", "quit-requested", "win-transfer-event", "win-process-event",
    "vault-key-sock-error",
];

pub(crate) fn allowed_rpc_commands() -> &'static HashSet<String> {
    static ALLOWED: OnceLock<HashSet<String>> = OnceLock::new();
    ALLOWED.get_or_init(|| {
        let parsed: Value = serde_json::from_str(MAIN_CAPABILITY).unwrap_or(Value::Null);
        parsed["permissions"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|p| p.as_str()?.strip_prefix("allow-"))
            .map(|c| c.replace('-', "_"))
            .filter(|c| {
                !matches!(
                    c.as_str(),
                    "daemon_call" | "win_engine_status" | "win_engine_setup"
                        | "browser_show" | "browser_dock" | "browser_hide"
                        | "terminal_window_show" | "terminal_window_close"
                        | "process_window_show" | "process_window_close"
                )
            })
            .collect()
    })
}

/// Entry point for `anclav-daemon --serve-vault-key` invoked by the Windows CLI shim.
pub use vault_sock::serve_ephemeral_vault_key_stdin;

/// Entry point for the `anclav-daemon --stdio` binary inside WSL2.
pub async fn run_stdio() -> Result<(), Box<dyn std::error::Error>> {
    let core = Core::from_env()?;
    let (ev_tx, ev_rx) = mpsc::channel::<BridgeEvent>(EVENT_QUEUE);
    let handler = Arc::new(HeadlessDesktopHandler::new(core, ev_tx)?);
    let res = anclav_win_bridge::serve(
        tokio::io::stdin(),
        tokio::io::stdout(),
        Arc::clone(&handler),
        ev_rx,
    )
    .await;
    host_actions::clear_sender();
    handler.cleanup_on_exit();
    res?;
    Ok(())
}

/// Bridges `anclav-win-bridge` RPC/events/streams directly into an in-memory
/// `tauri::App<MockRuntime>` hosting the full `commands::handler()`.
pub struct HeadlessDesktopHandler {
    /// Kept alive behind a mutex so `MockRuntime` satisfies `Sync`.
    _app: Mutex<tauri::App<MockRuntime>>,
    handle: tauri::AppHandle<MockRuntime>,
    webview: Webview<MockRuntime>,
    capabilities: Capabilities,
    vault_sock: Mutex<Option<vault_sock::VaultKeyServer>>,
    prune_logs_pending: AtomicBool,
}

impl std::fmt::Debug for HeadlessDesktopHandler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HeadlessDesktopHandler")
            .field("capabilities", &self.capabilities)
            .finish_non_exhaustive()
    }
}

impl HeadlessDesktopHandler {
    pub fn new(core: Core, ev_tx: mpsc::Sender<BridgeEvent>) -> tauri::Result<Self> {
        Self::build(core, ev_tx, true)
    }

    pub(crate) fn build(
        core: Core,
        ev_tx: mpsc::Sender<BridgeEvent>,
        start_monitors: bool,
    ) -> tauri::Result<Self> {
        let app = mock_builder()
            .manage(Shared::new(core))
            .invoke_handler(crate::commands::handler())
            .build(tauri::generate_context!("tauri.headless.conf.json"))?;

        let window =
            WebviewWindowBuilder::new(&app, crate::window::MAIN, WebviewUrl::default()).build()?;
        let webview = window.as_ref().clone();
        let handle = app.handle().clone();

        for &event_name in FORWARDED_EVENTS {
            let tx = ev_tx.clone();
            let name = event_name.to_owned();
            app.listen_any(event_name, move |ev| {
                let payload: Value =
                    serde_json::from_str(ev.payload()).unwrap_or_else(|_| json!(ev.payload()));
                if let Err(mpsc::error::TrySendError::Full(_)) = tx.try_send(BridgeEvent {
                    name: name.clone(),
                    payload,
                }) {
                    eprintln!(
                        "anclav-daemon: dropped event '{name}': event queue full ({EVENT_QUEUE})"
                    );
                }
            });
        }

        if start_monitors {
            // Start the same background monitors, auto-updates, telemetry, and sweeps as desktop.
            crate::follow::start(handle.clone());
            crate::usage::start_sampler(handle.clone());
            crate::harness_updates::start_sweep(handle.clone());
            crate::auto_update::start_sweep(handle.clone());
            crate::telemetry::spawn_heartbeat_loop(handle.clone());
            crate::remote_sync::start(handle.clone());
            crate::old_images::tidy_soon(handle.clone());
            crate::host_build::sweep_stale_places_soon(handle.state::<Shared>().core.layout.home().to_path_buf());
        }

        Ok(Self {
            _app: Mutex::new(app),
            handle,
            webview,
            capabilities: streams::probe_local_capabilities(),
            vault_sock: Mutex::new(None),
            prune_logs_pending: AtomicBool::new(start_monitors),
        })
    }

    fn lock_vault_socket(&self) {
        if let Some(server) = self
            .vault_sock
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
        {
            server.lock_and_zeroize();
        }
    }

    /// Deterministically releases RAM vault secrets, socket server, and picked
    /// upload handles when the stdio bridge terminates.
    pub(crate) fn cleanup_on_exit(&self) {
        self.lock_vault_socket();
        let shared = self.handle.state::<Shared>();
        shared.core.vault.clear_ram_master_key();
        shared.transfers.clear_picked();
    }

    /// Invokes any capability-allowed command from `commands.rs` via `MockRuntime`.
    async fn invoke_command(&self, req: RpcRequest) -> Result<Value, RpcError> {
        if !allowed_rpc_commands().contains(&req.command) {
            return Err(RpcError {
                kind: "refused".into(),
                code: "command_not_allowed".into(),
                params: json!({ "command": req.command }),
            });
        }
        if req.command == "panic_lock_all" {
            let home = self.handle.state::<Shared>().core.layout.home().to_path_buf();
            if let Err(err) = vault_sock::write_vault_locked_marker(&home) {
                eprintln!("anclav-daemon: failed to write vault.locked marker: {err}");
            }
            self.lock_vault_socket();
            self.handle
                .state::<Shared>()
                .core
                .vault
                .clear_ram_master_key();
        }
        let mut headers = tauri::http::HeaderMap::new();
        for (k, v) in req.headers.into_iter().take(MAX_FORWARDED_HEADERS) {
            if !k.to_ascii_lowercase().starts_with("anclav-") || v.len() > MAX_HEADER_VALUE_LEN {
                continue;
            }
            if let (Ok(name), Ok(val)) = (
                tauri::http::header::HeaderName::from_bytes(k.as_bytes()),
                tauri::http::header::HeaderValue::from_str(&v),
            ) {
                headers.insert(name, val);
            }
        }
        let Ok(url) = Url::parse("tauri://localhost") else {
            return Err(RpcError {
                kind: "failed".into(),
                code: "internal".into(),
                params: json!({ "detail": "invalid invoke url" }),
            });
        };
        let invoke = InvokeRequest {
            cmd: req.command,
            callback: CallbackFn(0),
            error: CallbackFn(1),
            url,
            body: InvokeBody::Json(req.args),
            headers,
            invoke_key: INVOKE_KEY.to_owned(),
        };

        let (tx, rx) = oneshot::channel::<InvokeResponse>();
        self.webview.clone().on_message(
            invoke,
            Box::new(move |_wv, _cmd, response, _cb, _err| {
                let _ = tx.send(response);
            }),
        );

        let response = rx.await.map_err(|_| RpcError {
            kind: "failed".into(),
            code: "command_dropped".into(),
            params: Value::Null,
        })?;
        match response {
            InvokeResponse::Ok(InvokeResponseBody::Json(raw)) => {
                serde_json::from_str(&raw).map_err(|e| RpcError {
                    kind: "failed".into(),
                    code: "decode_error".into(),
                    params: json!({ "detail": e.to_string() }),
                })
            }
            InvokeResponse::Ok(InvokeResponseBody::Raw(bytes)) => Ok(json!(bytes)),
            InvokeResponse::Err(err) => Err(parse_rpc_error(err.0)),
        }
    }
}

impl BridgeHandler for HeadlessDesktopHandler {
    fn on_host_action_sender(&self, sender: HostActionSender) {
        host_actions::set_sender(sender);
    }

    fn on_hello(&self, req: HelloReq) -> BoxFuture<'_, Result<HelloAck, BridgeError>> {
        Box::pin(async move {
            let mut vault_sock_ready = false;
            if let Some(key) = req.vault_key {
                let raw: Zeroizing<[u8; EXPECTED_VAULT_KEY_LEN]> = Zeroizing::new(
                    key.as_bytes()
                        .try_into()
                        .map_err(|_| BridgeError::UnexpectedHandshake)?,
                );
                let home = {
                    let shared = self.handle.state::<Shared>();
                    shared.core.vault.set_ram_master_key(*raw);
                    shared.core.layout.home().to_path_buf()
                };
                match vault_sock::VaultKeyServer::start(&home, raw) {
                    Ok(server) => {
                        *self
                            .vault_sock
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner) = Some(server);
                        vault_sock_ready = true;
                    }
                    Err(err) => {
                        let sock = anclav_store_fs::vault_key_socket_path(&home);
                        eprintln!(
                            "anclav-daemon: ERROR failed to bind vault-key.sock at {}: {err}",
                            sock.display()
                        );
                        let _ = self.handle.emit(
                            "vault-key-sock-error",
                            json!({
                                "path": sock.display().to_string(),
                                "detail": err.to_string(),
                            }),
                        );
                    }
                }
            }
            if self.prune_logs_pending.swap(false, Ordering::AcqRel) {
                crate::settings::prune_logs_soon(self.handle.clone());
            }
            Ok(HelloAck {
                protocol: PROTOCOL_VERSION,
                capabilities: self.capabilities.clone(),
                vault_sock_ready,
            })
        })
    }

    fn on_rpc(&self, req: RpcRequest) -> BoxFuture<'_, Result<Value, RpcError>> {
        Box::pin(async move {
            if req.command == "__win_main_reloaded" {
                self.handle
                    .state::<Shared>()
                    .processes
                    .close_of(crate::window::MAIN);
                return Ok(Value::Null);
            }
            if req.command == "__win_ssh_sync_bundle" {
                let handle = self.handle.clone();
                return tokio::task::spawn_blocking(move || streams::build_win_ssh_sync_bundle(&handle))
                    .await
                    .map_err(|e| RpcError {
                        kind: "failed".into(),
                        code: "internal".into(),
                        params: json!({ "detail": format!("ssh sync bundle join: {e}") }),
                    })?;
            }
            self.invoke_command(req).await
        })
    }

    fn on_stream(&self, kind: StreamKind) -> BoxFuture<'_, Result<StreamStarter, String>> {
        Box::pin(async move { streams::open_stream(&self.handle, kind).await })
    }

    fn on_project_dirty(&self, dirty: ProjectDirty) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            let handle = self.handle.clone();
            let _ = tokio::task::spawn_blocking(move || {
                let shared = handle.state::<Shared>();
                if let Ok(id) = ProfileId::try_from(dirty.profile_id.as_str()) {
                    let _ = shared.core.runtime.rescan_project(&id, &dirty.project);
                    let _ = shared.core.runtime.status(&id);
                    shared.machines.publish(
                        &handle,
                        &shared.core,
                        &crate::profile_rows::Scope::one(id.as_str()),
                    );
                }
            })
            .await;
        })
    }
}

fn parse_rpc_error(val: Value) -> RpcError {
    if let (Some(kind), Some(code)) = (
        val.get("kind").and_then(Value::as_str),
        val.get("code").and_then(Value::as_str),
    ) {
        return RpcError {
            kind: kind.to_owned(),
            code: code.to_owned(),
            params: val.get("params").cloned().unwrap_or(Value::Null),
        };
    }
    RpcError {
        kind: "failed".into(),
        code: "internal".into(),
        params: json!({ "detail": val.to_string() }),
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
#[path = "headless_daemon_tests.rs"]
mod tests;
