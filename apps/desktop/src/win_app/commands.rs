//! Native Windows Tauri commands + universal `daemon_call` forwarder.
//!
//! Keep the 58 registered commands in `handler()` in exact 1:1 lockstep with
//! `WIN_HOST_COMMANDS` in `web/src/shared/win-bridge.ts`.

#[path = "commands_integrations.rs"]
pub(crate) mod integrations;

#[allow(clippy::wildcard_imports)]
use self::integrations::*;

use std::sync::Arc;
use std::sync::atomic::Ordering;

use anclav_win_host::{WinShellError, WslReadiness};
use serde_json::{Value, json};
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::win_app::engine::{execute_panic_lock_all, touch_terminal_activity_if_due};
use crate::win_app::port_ops::{
    ViewWsInfo, close_port_forward, ensure_port_forward, open_port_in_browser, open_view_ws,
};
use crate::win_app::project_ops::{
    add_project_and_watch, delete_profile_and_cleanup, pick_project_folder,
    remove_project_and_unwatch,
};
use crate::win_app::pty::TerminalOpened;
use crate::win_app::quit_guard::finish_app_quit;
use crate::win_app::{WinAppState, bootstrap_engine, focus_main};

pub(crate) fn handler() -> impl Fn(tauri::ipc::Invoke) -> bool + Send + Sync + 'static {
    tauri::generate_handler![
        daemon_call,
        win_engine_status,
        win_engine_setup,
        log_error,
        host_pressure,
        confirm_app_quit,
        cancel_app_quit,
        app_settings,
        set_launch_at_login,
        view_ws_open,
        browser_embedded_hidden,
        browser_close,
        terminal_open,
        terminal_write,
        terminal_drawn,
        terminal_resize,
        terminal_close,
        terminal_type,
        terminal_greeting,
        terminal_fonts,
        open_in_terminal,
        ssh_command,
        clipboard_text,
        clipboard_write,
        browser_paste,
        browser_copy,
        choose_project_folder,
        add_project,
        remove_project,
        delete_profile,
        port_open,
        port_close,
        open_forwarded_port,
        open_app_release_url,
        open_github_repo,
        panic_lock_all,
        list_mcp_clients,
        install_mcp_client,
        uninstall_mcp_client,
        set_ssh_config,
        list_external_apps,
        connect_external_app,
        native_host_status,
        install_native_host,
        uninstall_native_host,
        reveal_extension_folder,
        open_browser_extensions,
        tray_open_main,
        tray_open_settings,
        tray_open_profile,
        tray_quit,
        tray_fit,
        tray_close,
        run_doctor,
        copy_diagnostics,
        list_host_dirs,
        choose_host_dir,
        browser_icons,
    ]
}

#[tauri::command]
async fn daemon_call(
    state: State<'_, WinAppState>,
    command: String,
    args: Value,
    headers: Vec<(String, String)>,
) -> Result<Value, WinShellError> {
    state.shell.daemon_call(command, args, headers).await
}

#[tauri::command]
fn win_engine_status(state: State<'_, WinAppState>) -> WslReadiness {
    state.shell.readiness()
}

#[tauri::command]
async fn win_engine_setup(app: AppHandle) -> WslReadiness {
    bootstrap_engine(&app).await
}

#[tauri::command]
fn log_error(command: String, detail: String) {
    eprintln!("anclav-win [{command}]: {detail}");
}

#[tauri::command]
fn host_pressure() -> Value {
    json!({
        "memory": "none", "cpu": "none", "disk": "none",
        "heaviestProfiles": [], "severeSince": {},
    })
}

#[tauri::command]
async fn confirm_app_quit(
    app: AppHandle,
    state: State<'_, WinAppState>,
    stop_machines: bool,
) -> Result<(), WinShellError> {
    finish_app_quit(&app, &state, stop_machines).await;
    Ok(())
}

#[tauri::command]
pub fn cancel_app_quit(app: AppHandle) {
    crate::win_app::quit_guard::cancel_quit(&app);
}

#[tauri::command]
async fn view_ws_open(state: State<'_, WinAppState>, profile_id: Option<String>) -> Result<ViewWsInfo, WinShellError> {
    open_view_ws(&state, profile_id).await
}

#[tauri::command]
async fn browser_embedded_hidden(state: State<'_, WinAppState>, id: String) -> Result<Value, WinShellError> {
    state.shell.close_view(&id);
    state.shell.daemon_call("browser_embedded_hidden".into(), json!({ "id": id }), vec![]).await
}

#[tauri::command]
async fn browser_close(state: State<'_, WinAppState>, profile_id: Option<String>) -> Result<Value, WinShellError> {
    if let Some(id) = profile_id.as_deref() {
        state.shell.close_view(id);
    }
    state.shell.daemon_call("browser_close".into(), json!({ "profileId": profile_id }), vec![]).await
}

#[tauri::command]
async fn terminal_open(
    app: AppHandle,
    state: State<'_, WinAppState>,
    id: String,
    slot: Option<u32>,
    cols: u16,
    rows: u16,
    events: Channel<InvokeResponseBody>,
) -> Result<TerminalOpened, WinShellError> {
    if state.app_exiting.load(Ordering::Acquire) {
        return Err(WinShellError::failed("app_exiting", "application is exiting"));
    }
    if state.shell.client().is_none() {
        return Err(WinShellError::failed("engine_not_ready", "WSL2 engine is not running"));
    }
    let daemon_epoch = state.daemon_epoch.load(Ordering::Acquire);
    let open_epoch = state.terminals.snapshot_open_epoch(&id);
    let app_guard = app.clone();
    let terms = Arc::clone(&state.terminals);
    tokio::task::spawn_blocking(move || {
        terms.open(app, &id, slot, cols, rows, events, open_epoch, || {
            let st = app_guard.state::<WinAppState>();
            !st.app_exiting.load(Ordering::Acquire)
                && st.daemon_epoch.load(Ordering::Acquire) == daemon_epoch
                && st.shell.client().is_some()
        })
    })
    .await
    .map_err(|e| WinShellError::failed("terminal_open_failed", e.to_string()))?
    .map_err(|e| WinShellError::failed("terminal_open_failed", e))
}

#[tauri::command]
async fn terminal_write(state: State<'_, WinAppState>, terminal: u32, data: String) -> Result<(), WinShellError> {
    let owner = (!data.is_empty()).then(|| state.terminals.profile_of(terminal)).flatten();
    let terms = Arc::clone(&state.terminals);
    tokio::task::spawn_blocking(move || terms.write(terminal, &data))
        .await
        .map_err(|e| WinShellError::failed("terminal_write_failed", e.to_string()))?
        .map_err(|e| WinShellError::failed("terminal_write_failed", e))?;
    if let Some(profile_id) = owner {
        touch_terminal_activity_if_due(&state, &profile_id);
    }
    Ok(())
}

#[tauri::command]
fn terminal_drawn(state: State<'_, WinAppState>, terminal: u32, bytes: usize) {
    state.terminals.drawn(terminal, bytes);
}

#[tauri::command]
async fn terminal_resize(state: State<'_, WinAppState>, terminal: u32, cols: u16, rows: u16) -> Result<(), WinShellError> {
    let terms = Arc::clone(&state.terminals);
    tokio::task::spawn_blocking(move || terms.resize(terminal, cols, rows))
        .await
        .map_err(|e| WinShellError::failed("terminal_resize_failed", e.to_string()))?
        .map_err(|e| WinShellError::failed("terminal_resize_failed", e))
}

#[tauri::command]
fn terminal_close(state: State<'_, WinAppState>, terminal: u32) {
    state.terminals.close(terminal);
}

#[tauri::command]
async fn terminal_type(state: State<'_, WinAppState>, id: String, text: String) -> Result<(), WinShellError> {
    let has_input = !text.is_empty();
    let profile_id = id.clone();
    let terms = Arc::clone(&state.terminals);
    tokio::task::spawn_blocking(move || terms.type_to_profile(&id, &text))
        .await
        .map_err(|e| WinShellError::failed("terminal_type_failed", e.to_string()))?;
    if has_input {
        touch_terminal_activity_if_due(&state, &profile_id);
    }
    Ok(())
}

#[tauri::command]
fn terminal_greeting(state: State<'_, WinAppState>, id: String, slot: Option<u32>, text: String) {
    state.terminals.set_greeting(&id, slot, &text);
}

#[tauri::command]
fn terminal_fonts() -> Vec<&'static str> {
    vec!["Cascadia Mono", "Consolas", "JetBrains Mono", "Fira Code"]
}

#[tauri::command]
async fn choose_project_folder(app: AppHandle, state: State<'_, WinAppState>, id: String) -> Result<Option<Value>, WinShellError> {
    pick_project_folder(&app, &state, &id).await
}

#[tauri::command]
async fn add_project(
    state: State<'_, WinAppState>,
    id: String,
    folder: String,
    name: Option<String>,
    ignore: Option<Vec<String>>,
) -> Result<Value, WinShellError> {
    add_project_and_watch(&state, &id, folder, name, ignore.unwrap_or_default()).await
}

#[tauri::command]
async fn remove_project(state: State<'_, WinAppState>, id: String, name: String) -> Result<Value, WinShellError> {
    remove_project_and_unwatch(&state, &id, &name).await
}

#[tauri::command]
async fn delete_profile(state: State<'_, WinAppState>, id: String) -> Result<Value, WinShellError> {
    delete_profile_and_cleanup(&state, &id).await
}

#[tauri::command]
async fn port_open(state: State<'_, WinAppState>, id: String, guest_port: u16) -> Result<u16, WinShellError> {
    ensure_port_forward(&state, &id, guest_port).await
}

#[tauri::command]
async fn port_close(state: State<'_, WinAppState>, id: String, guest_port: u16) -> Result<(), WinShellError> {
    close_port_forward(&state, &id, guest_port).await
}

#[tauri::command]
async fn open_forwarded_port(state: State<'_, WinAppState>, id: String, guest_port: u16) -> Result<u16, WinShellError> {
    open_port_in_browser(&state, &id, guest_port).await
}

#[tauri::command]
async fn panic_lock_all(app: AppHandle, state: State<'_, WinAppState>) -> Result<Value, WinShellError> {
    execute_panic_lock_all(&app, &state).await
}

#[tauri::command]
fn tray_open_main(app: AppHandle) { focus_main(&app); }

#[tauri::command]
fn tray_open_settings(app: AppHandle) {
    focus_main(&app);
    let _ = app.emit("open-settings", ());
}

#[tauri::command]
fn tray_open_profile(app: AppHandle, id: String) {
    focus_main(&app);
    let _ = app.emit("open-profile", id);
}

#[tauri::command]
async fn tray_quit(app: AppHandle, state: State<'_, WinAppState>, stop_machines: Option<bool>) -> Result<(), WinShellError> {
    finish_app_quit(&app, &state, stop_machines == Some(true)).await;
    Ok(())
}

#[tauri::command]
fn tray_fit(_height: f64) {}

#[tauri::command]
fn tray_close() {}
