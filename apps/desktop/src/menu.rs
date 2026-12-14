//! The menu bar: the system's usual one (Tauri's default for macOS), except
//! that ⌘W closes the focused pane of the main window's right panel, not the
//! window. In a profile's browser or terminal window ⌘W still closes that
//! window; ⇧⌘W closes any window.

use tauri::menu::{AboutMetadata, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow, Wry};

/// The menu item that closes the focused pane (or another window).
const CLOSE_PANE: &str = "close-pane";
/// The menu item that closes the focused window.
const CLOSE_WINDOW: &str = "close-window";
/// The main window hears that the person asked to close its focused pane.
pub const CLOSE_PANE_EVENT: &str = "close-pane";

/// The menu bar, built once as the app starts.
pub fn build(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let info = app.package_info();
    let about = AboutMetadata {
        name: Some(info.name.clone()),
        version: Some(info.version.to_string()),
        ..Default::default()
    };
    let app_menu = Submenu::with_items(
        app,
        info.name.clone(),
        true,
        &[
            &PredefinedMenuItem::about(app, None, Some(about))?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::services(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::hide(app, None)?,
            &PredefinedMenuItem::hide_others(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::quit(app, None)?,
        ],
    )?;
    let close_pane = MenuItem::with_id(app, CLOSE_PANE, "Close", true, Some("CmdOrCtrl+W"))?;
    let close_window = MenuItem::with_id(app, CLOSE_WINDOW, "Close Window", true, Some("CmdOrCtrl+Shift+W"))?;
    let file = Submenu::with_items(app, "File", true, &[&close_pane, &close_window])?;
    let edit = Submenu::with_items(
        app,
        "Edit",
        true,
        &[
            &PredefinedMenuItem::undo(app, None)?,
            &PredefinedMenuItem::redo(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::cut(app, None)?,
            &PredefinedMenuItem::copy(app, None)?,
            &PredefinedMenuItem::paste(app, None)?,
            &PredefinedMenuItem::select_all(app, None)?,
        ],
    )?;
    let view = Submenu::with_items(app, "View", true, &[&PredefinedMenuItem::fullscreen(app, None)?])?;
    let window = Submenu::with_items(
        app,
        "Window",
        true,
        &[
            &PredefinedMenuItem::minimize(app, None)?,
            &PredefinedMenuItem::maximize(app, None)?,
        ],
    )?;
    Menu::with_items(app, &[&app_menu, &file, &edit, &view, &window])
}

fn focused(app: &AppHandle) -> Option<WebviewWindow> {
    app.webview_windows()
        .into_values()
        .find(|w| w.is_focused().unwrap_or(false))
}

/// ⌘W: the main window closes its focused pane (the page decides which, and asks
/// first when a shell would end); any other window closes. ⇧⌘W: the window.
pub fn on_menu_event(app: &AppHandle, event: MenuEvent) {
    let id = event.id().as_ref();
    if id != CLOSE_PANE && id != CLOSE_WINDOW {
        return;
    }
    let Some(window) = focused(app) else {
        return;
    };
    if id == CLOSE_PANE && window.label() == crate::window::MAIN {
        let _ = app.emit_to(crate::window::MAIN, CLOSE_PANE_EVENT, ());
    } else {
        let _ = window.close();
    }
}
