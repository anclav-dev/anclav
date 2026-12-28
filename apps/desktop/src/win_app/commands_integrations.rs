//! Native Windows Tauri commands for settings, MCP client management, external
//! links, clipboard, and external terminal integration.

use std::path::Path;

use anclav_win_host::{WinShellError, windows_to_wsl, wsl_to_windows};
use serde_json::{Value, json};
use tauri::State;

use crate::win_app::WinAppState;
use crate::win_app::browser_transfer;
use crate::win_app::external_apps::{self, ConnectExternalResult, ExternalAppView};
use crate::win_app::mcp_clients::{self, McpClientView};
use crate::win_app::os_ops::{
    apply_autostart_registry, format_ssh_command, launch_external_terminal, open_url_sta,
    query_autostart_registry, read_win_clipboard, reject_windows_reparse, validate_release_url,
    write_win_clipboard,
};
use crate::win_app::{ssh_config, win_doctor};

#[tauri::command]
pub(crate) async fn app_settings(state: State<'_, WinAppState>) -> Result<Value, WinShellError> {
    let mut res = state
        .shell
        .daemon_call("app_settings".into(), json!({}), vec![])
        .await?;
    let ssh_flag = |k| res.get("ssh").and_then(|s| s.get(k)).and_then(Value::as_bool).unwrap_or(false);
    let (daemon_ssh_write, daemon_ssh_no_autostart) = (ssh_flag("writeConfig"), ssh_flag("noAutostart"));
    let (launch_at_login, mcp_cli_path, ssh_patch) = tokio::task::spawn_blocking(move || {
        let ssh_enabled = daemon_ssh_write && ssh_config::is_windows_ssh_include_installed();
        (
            query_autostart_registry(),
            mcp_clients::resolve_cli_exe().ok(),
            ssh_config::ssh_settings_patch(ssh_enabled, daemon_ssh_no_autostart),
        )
    })
    .await
    .unwrap_or((false, None, Value::Null));
    if let Some(obj) = res.as_object_mut() {
        obj.insert("launchAtLogin".into(), Value::Bool(launch_at_login));
        if let Some(cli_path) = mcp_cli_path {
            obj.insert("mcpCliPath".into(), Value::String(cli_path));
        }
        if !ssh_patch.is_null() {
            obj.insert("ssh".into(), ssh_patch);
        }
    }
    Ok(res)
}

#[tauri::command]
pub(crate) async fn set_launch_at_login(
    state: State<'_, WinAppState>,
    on: bool,
) -> Result<Value, WinShellError> {
    tokio::task::spawn_blocking(move || apply_autostart_registry(on))
        .await
        .map_err(|e| WinShellError::failed("autostart_failed", e.to_string()))??;
    app_settings(state).await
}

#[tauri::command]
pub(crate) async fn open_in_terminal(id: String) -> Result<(), WinShellError> {
    tokio::task::spawn_blocking(move || launch_external_terminal(&id))
        .await
        .map_err(|e| WinShellError::failed("open_terminal_failed", e.to_string()))?
}

#[tauri::command]
pub(crate) fn ssh_command(id: String) -> Result<String, WinShellError> {
    format_ssh_command(&id)
}

#[tauri::command]
pub(crate) async fn clipboard_text() -> Result<String, WinShellError> {
    tokio::task::spawn_blocking(read_win_clipboard)
        .await
        .map_err(|e| WinShellError::failed("clipboard_failed", e.to_string()))?
        .map_err(|e| WinShellError::failed("clipboard_failed", e))
}

#[tauri::command]
pub(crate) async fn clipboard_write(text: String) -> Result<(), WinShellError> {
    tokio::task::spawn_blocking(move || write_win_clipboard(&text))
        .await
        .map_err(|e| WinShellError::failed("clipboard_failed", e.to_string()))?
        .map_err(|e| WinShellError::failed("clipboard_failed", e))
}

#[tauri::command]
pub(crate) async fn browser_paste() -> Result<String, WinShellError> {
    clipboard_text().await
}

#[tauri::command]
pub(crate) async fn browser_copy(text: String) -> Result<(), WinShellError> {
    clipboard_write(text).await
}

#[tauri::command]
pub(crate) async fn open_app_release_url(url: String) -> Result<(), WinShellError> {
    let _ = validate_release_url(&url)?;
    open_url_sta(url).await
}

#[tauri::command]
pub(crate) async fn open_github_repo() -> Result<(), WinShellError> {
    open_url_sta("https://github.com/anclav-dev/anclav".to_owned()).await
}

#[tauri::command]
pub(crate) async fn list_mcp_clients() -> Result<Vec<McpClientView>, WinShellError> {
    tokio::task::spawn_blocking(mcp_clients::list_clients)
        .await
        .map_err(|e| WinShellError::failed("mcp_failed", e.to_string()))?
}

#[tauri::command]
pub(crate) async fn install_mcp_client(
    state: State<'_, WinAppState>,
    client_id: String,
) -> Result<Vec<McpClientView>, WinShellError> {
    let views = tokio::task::spawn_blocking(move || mcp_clients::install_client(&client_id))
        .await
        .map_err(|e| WinShellError::failed("mcp_failed", e.to_string()))??;
    state
        .shell
        .daemon_call("set_mcp_enabled".into(), json!({ "on": true }), vec![])
        .await?;
    Ok(views)
}

#[tauri::command]
pub(crate) async fn uninstall_mcp_client(client_id: String) -> Result<Vec<McpClientView>, WinShellError> {
    tokio::task::spawn_blocking(move || mcp_clients::uninstall_client(&client_id))
        .await
        .map_err(|e| WinShellError::failed("mcp_failed", e.to_string()))?
}

#[tauri::command]
pub(crate) async fn set_ssh_config(
    state: State<'_, WinAppState>,
    on: bool,
) -> Result<Value, WinShellError> {
    let _ = ssh_config::set_ssh_config(&state, on).await?;
    app_settings(state).await
}

#[tauri::command]
pub(crate) async fn list_external_apps() -> Result<Vec<ExternalAppView>, WinShellError> {
    tokio::task::spawn_blocking(external_apps::list_external_apps)
        .await
        .map_err(|e| WinShellError::failed("external_apps_failed", e.to_string()))
}

#[tauri::command]
pub(crate) async fn connect_external_app(
    state: State<'_, WinAppState>,
    profile_id: String,
    app_id: String,
    guest_path: Option<String>,
) -> Result<ConnectExternalResult, WinShellError> {
    external_apps::connect_external_app(&state, profile_id, app_id, guest_path).await
}

#[tauri::command]
pub(crate) async fn native_host_status(state: State<'_, WinAppState>) -> Result<Value, WinShellError> {
    browser_transfer::native_host_status(&state).await
}

#[tauri::command]
pub(crate) async fn install_native_host(
    state: State<'_, WinAppState>,
    chrome_id: Option<String>,
    firefox_id: Option<String>,
) -> Result<Value, WinShellError> {
    browser_transfer::install_native_host_with_ids(&state, chrome_id, firefox_id).await
}

#[tauri::command]
pub(crate) async fn uninstall_native_host(
    state: State<'_, WinAppState>,
) -> Result<Value, WinShellError> {
    browser_transfer::uninstall_native_host(&state).await
}

#[tauri::command]
pub(crate) async fn reveal_extension_folder() -> Result<(), WinShellError> {
    tokio::task::spawn_blocking(browser_transfer::reveal_extension_folder)
        .await
        .map_err(|e| WinShellError::failed("reveal_extension_failed", e.to_string()))?
}

#[tauri::command]
pub(crate) async fn open_browser_extensions(browser: String) -> Result<String, WinShellError> {
    browser_transfer::open_browser_extensions(browser).await
}

#[tauri::command]
pub(crate) async fn run_doctor(state: State<'_, WinAppState>) -> Result<Value, WinShellError> {
    win_doctor::run_doctor_windows(&state).await
}

#[tauri::command]
pub(crate) async fn copy_diagnostics(state: State<'_, WinAppState>) -> Result<String, WinShellError> {
    win_doctor::copy_diagnostics_windows(&state).await
}

#[tauri::command]
pub(crate) fn browser_icons() -> Value {
    json!([])
}

fn map_host_dir_path(raw: &str, check_reparse: bool) -> Result<String, WinShellError> {
    let profile = std::env::var("USERPROFILE").ok();
    map_host_dir_path_with_home(raw, check_reparse, profile.as_deref())
}

fn map_host_dir_path_with_home(
    raw: &str,
    check_reparse: bool,
    user_profile: Option<&str>,
) -> Result<String, WinShellError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(WinShellError::failed("invalid_path", "empty path"));
    }
    let (candidate, wsl) = if trimmed == "~" || trimmed.starts_with("~/") || trimmed.starts_with("~\\") {
        let Some(home) = user_profile.map(str::trim).filter(|s| !s.is_empty()) else {
            return Err(WinShellError::failed("invalid_path", "USERPROFILE is not set"));
        };
        let rest = trimmed.strip_prefix('~').unwrap_or("").trim_start_matches(['/', '\\']);
        let expanded = if rest.is_empty() {
            home.to_owned()
        } else {
            format!("{}\\{}", home.trim_end_matches(['\\', '/']), rest.replace('/', "\\"))
        };
        let wsl = windows_to_wsl(&expanded)
            .map_err(|e| WinShellError::failed("invalid_path", e.to_string()))?;
        (expanded, wsl)
    } else if trimmed.starts_with("/mnt/") {
        let win = wsl_to_windows(trimmed)
            .map_err(|e| WinShellError::failed("invalid_path", e.to_string()))?;
        if check_reparse {
            reject_windows_reparse(Path::new(&win))?;
        }
        return Ok(trimmed.to_owned());
    } else {
        let wsl = windows_to_wsl(trimmed)
            .map_err(|e| WinShellError::failed("invalid_path", e.to_string()))?;
        (trimmed.to_owned(), wsl)
    };
    if check_reparse {
        reject_windows_reparse(Path::new(&candidate))?;
        let normalized = wsl_to_windows(&wsl)
            .map_err(|e| WinShellError::failed("invalid_path", e.to_string()))?;
        reject_windows_reparse(Path::new(&normalized))?;
    }
    Ok(wsl)
}

#[tauri::command]
pub(crate) async fn list_host_dirs(
    state: State<'_, WinAppState>,
    path: Option<String>,
    show_hidden: Option<bool>,
) -> Result<Value, WinShellError> {
    let mapped_path = match path.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        None => None,
        Some(raw) => Some(map_host_dir_path(raw, false)?),
    };
    let mut res = state
        .shell
        .daemon_call(
            "list_host_dirs".into(),
            json!({ "path": mapped_path, "showHidden": show_hidden }),
            vec![],
        )
        .await?;
    remap_host_dir_listing_to_windows(&mut res);
    Ok(res)
}

#[tauri::command]
pub(crate) async fn choose_host_dir(
    state: State<'_, WinAppState>,
    id: String,
    path: String,
) -> Result<Value, WinShellError> {
    let mapped = tokio::task::spawn_blocking(move || map_host_dir_path(&path, true))
        .await
        .map_err(|e| WinShellError::failed("invalid_path", e.to_string()))??;
    let mut res = state
        .shell
        .daemon_call(
            "choose_host_dir".into(),
            json!({ "id": id, "path": mapped }),
            vec![],
        )
        .await?;
    remap_folder_choice_to_windows(&mut res);
    Ok(res)
}

fn remap_wsl_field(obj: &mut serde_json::Map<String, Value>, key: &str) {
    if let Some(raw) = obj.get(key).and_then(Value::as_str)
        && let Ok(win) = wsl_to_windows(raw)
    {
        obj.insert(key.to_owned(), Value::String(win));
    }
}

pub(crate) fn remap_folder_choice_to_windows(val: &mut Value) {
    if let Some(obj) = val.as_object_mut() {
        remap_wsl_field(obj, "path");
    }
}

fn remap_host_dir_listing_to_windows(val: &mut Value) {
    let Some(obj) = val.as_object_mut() else { return };
    for key in ["home", "current", "displayCurrent"] {
        remap_wsl_field(obj, key);
    }
    if let Some(raw_parent) = obj.get("parent").and_then(Value::as_str) {
        let mapped = wsl_to_windows(raw_parent).map_or(Value::Null, Value::String);
        obj.insert("parent".to_owned(), mapped);
    }
    for arr_key in ["entries", "quickRoots"] {
        if let Some(items) = obj.get_mut(arr_key).and_then(Value::as_array_mut) {
            for item in items {
                if let Some(item_obj) = item.as_object_mut() {
                    remap_wsl_field(item_obj, "path");
                }
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn host_dir_path_mapping_handles_tilde_wsl_and_windows_paths() {
        let home = Some(r"C:\Users\dev");
        assert_eq!(map_host_dir_path_with_home("~", false, home).expect("tilde"), "/mnt/c/Users/dev");
        assert_eq!(map_host_dir_path_with_home(r"~\code\app..v2", false, home).expect("dots"), "/mnt/c/Users/dev/code/app..v2");
        assert_eq!(map_host_dir_path_with_home("/mnt/c/Users/dev", false, home).expect("mnt"), "/mnt/c/Users/dev");
        assert_eq!(map_host_dir_path_with_home(r"C:\Users\dev\app", false, home).expect("win"), "/mnt/c/Users/dev/app");
        assert!(map_host_dir_path_with_home("~", true, None).is_err());
        assert!(map_host_dir_path_with_home("   ", false, home).is_err());
        assert!(map_host_dir_path_with_home("~/../etc", false, home).is_err());
        assert!(map_host_dir_path_with_home("/mnt", false, home).is_err());

        let tmp = tempfile::tempdir().expect("tempdir");
        let target = tmp.path().join("outside");
        let junc = tmp.path().join("junc");
        std::fs::create_dir_all(&target).expect("mkdir");
        let status = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&junc)
            .arg(&target)
            .status()
            .expect("mklink /J");
        assert!(status.success(), "mklink /J failed");
        let tmp_home = tmp.path().to_str().expect("utf8");
        assert!(map_host_dir_path_with_home("~/junc", true, Some(tmp_home)).is_err());
        assert!(map_host_dir_path_with_home(r"~\junc\.", true, Some(tmp_home)).is_err());
        assert!(map_host_dir_path_with_home(&format!(r"{}\.", junc.display()), true, Some(tmp_home)).is_err());
        assert!(map_host_dir_path_with_home("C:", true, Some(tmp_home)).is_err());
    }

    #[test]
    fn remaps_drive_root_parent_to_null_and_folder_choice_path_to_windows() {
        let mut listing = json!({
            "home": "/mnt/c/Users/dev",
            "current": "/mnt/c",
            "parent": "/mnt",
            "displayCurrent": "/mnt/c",
            "entries": [{ "name": "Users", "path": "/mnt/c/Users" }],
            "quickRoots": [{ "label": "Home", "path": "/mnt/c/Users/dev" }]
        });
        remap_host_dir_listing_to_windows(&mut listing);
        assert_eq!(listing["current"], r"C:\");
        assert_eq!(listing["parent"], Value::Null);
        assert_eq!(listing["entries"][0]["path"], r"C:\Users");

        let mut choice = json!({ "token": "abc", "path": "/mnt/c/Users/dev/app", "name": "app" });
        remap_folder_choice_to_windows(&mut choice);
        assert_eq!(choice["path"], r"C:\Users\dev\app");
    }
}
