//! No-op Unix stubs for Windows thin-shell IPC commands so the 3-file Tauri IPC
//! lockstep (`commands.rs` / `build.rs` / `capabilities/main.json`) stays identical
//! across macOS, Linux, and Windows.

use serde_json::Value;

use crate::error::{CommandError, CommandResult};

#[tauri::command]
pub async fn daemon_call(
    _command: String,
    _args: Value,
    _headers: Vec<(String, String)>,
) -> CommandResult<Value> {
    Err(CommandError::failed(
        "daemon_call is only available on the Windows thin shell",
    ))
}

#[tauri::command]
pub fn win_engine_status() -> Value {
    serde_json::json!({ "state": "not_applicable" })
}

#[tauri::command]
pub async fn win_engine_setup() -> Value {
    serde_json::json!({ "state": "not_applicable" })
}
