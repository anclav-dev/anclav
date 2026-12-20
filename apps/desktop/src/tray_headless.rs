//! No-op tray module used exclusively when building `anclav-daemon`
//! (`--no-default-features --features headless-daemon`), where the tray icon
//! lives on the Windows host shell rather than inside WSL2.

use crate::AppHandle;
use crate::error::CommandResult;
use crate::settings::AppSettingsView;

pub const LABEL: &str = "tray";
pub const OPEN_PROFILE_EVENT: &str = "open-profile";
pub const OPEN_SETTINGS_EVENT: &str = "open-settings";
pub(crate) const WIDTH: f64 = 320.0;

#[derive(Debug, Default)]
pub struct TrayState {
    _private: (),
}

#[allow(clippy::unnecessary_wraps, reason = "matches desktop tray::apply signature")]
pub fn apply(_app: &AppHandle, _on: bool) -> tauri::Result<()> {
    Ok(())
}

pub fn is_stopping_all(_app: &AppHandle) -> bool {
    false
}

pub fn set_attention(_app: &AppHandle, _count: usize) {}

pub fn quit_now(_app: AppHandle, _stop_machines: bool) {}

pub fn free(_app: &AppHandle) {}

#[cfg(any(debug_assertions, feature = "test-hooks"))]
#[allow(clippy::unnecessary_wraps, reason = "matches desktop tray::open_at signature")]
pub fn open_at(_app: &AppHandle, _at: tauri::LogicalPosition<f64>) -> tauri::Result<()> {
    Ok(())
}

pub fn on_window_event(_window: &crate::Window, _event: &tauri::WindowEvent) -> bool {
    false
}

#[tauri::command]
pub fn tray_fit(_app: AppHandle, _height: f64) {}

#[tauri::command]
pub fn tray_close(_app: AppHandle) {}

#[tauri::command]
pub fn tray_open_main(_app: AppHandle) {}

#[tauri::command]
pub fn tray_open_settings(_app: AppHandle) {}

#[tauri::command]
pub fn tray_open_profile(_app: AppHandle, _id: String) {}

#[tauri::command]
pub async fn tray_quit(_app: AppHandle, _stop_machines: Option<bool>) {}

#[tauri::command]
pub async fn set_menu_bar_icon(app: AppHandle, on: bool) -> CommandResult<AppSettingsView> {
    crate::off_main::run(app, move |_app, shared| {
        shared.core.settings.update(|s| s.menu_bar_icon = on)?;
        crate::settings::view(&shared.core)
    })
    .await
}
