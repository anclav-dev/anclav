//! The menu bar: the system's usual one (Tauri's default for macOS), except
//! that ⌘W closes the focused pane of the main window's right panel, not the
//! window. In a profile's browser or terminal window ⌘W still closes that
//! window; ⇧⌘W closes any window. The app's menu also holds «Settings…» and
//! «Profile Settings…», with the keys the person chose for them (⌘, and ⌥⌘,
//! unless rebound; the menu is built again when they change, `refresh`): the
//! main window comes forward and its page does them (`MENU_ACTION_EVENT`, the
//! same actions as its own keys). «Profile Settings…» is for the profile the
//! main window shows (none: disabled), or, from a profile's browser window,
//! that window's profile.

use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};

use serde::Serialize;
use tauri::menu::{AboutMetadata, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tauri::{Emitter, Manager};
use crate::{AppHandle, WebviewWindow, AppRuntime as Wry};

#[path = "menu_keys.rs"]
mod keys;

/// The menu item that closes the focused pane (or another window).
const CLOSE_PANE: &str = "close-pane";
/// The menu item that closes the focused window.
const CLOSE_WINDOW: &str = "close-window";
/// The main window hears that the person asked to close its focused pane.
pub const CLOSE_PANE_EVENT: &str = "close-pane";
/// The app's Settings (the page's `settings.open` action).
const OPEN_SETTINGS: &str = "settings.open";
/// Quick Settings entry inside the Window submenu (shares behavior with `OPEN_SETTINGS`).
const WINDOW_SETTINGS: &str = "window.settings";
/// Brings the main `anclav` window forward from the Window or Dock menu.
const OPEN_MAIN_WINDOW: &str = "window.main";
/// Intercepted ⌘Q / Quit menu item routed through `quit_guard`.
const QUIT_APP: &str = "quit-app";
/// The shown profile's full settings (the page's `profile.settings` action).
const PROFILE_SETTINGS: &str = "profile.settings";
/// The main window hears a menu item that is one of its actions ([`MenuAction`]).
pub const MENU_ACTION_EVENT: &str = "menu-action";

/// A menu item the page does: its action, and the profile it is for when the
/// item was chosen in that profile's own browser window.
#[derive(Debug, Clone, Serialize)]
struct MenuAction<'a> {
    action: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    profile: Option<&'a str>,
}

/// The menu's state the page changes: the profile the main window shows (as
/// its page last said, `set_shown_profile`) and «Profile Settings…» as now in
/// the menu. One lock for both, held across a whole rebuild, so a rebuild and
/// a change of the shown profile never cross.
struct MenuState {
    shown: Option<String>,
    profile_item: Option<MenuItem<Wry>>,
}

static STATE: Mutex<MenuState> = Mutex::new(MenuState {
    shown: None,
    profile_item: None,
});

fn state() -> std::sync::MutexGuard<'static, MenuState> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The keys the person chose (none before the app's state is there).
fn overrides(app: &AppHandle) -> BTreeMap<String, String> {
    app.try_state::<crate::Shared>()
        .and_then(|shared| shared.core.settings().ok())
        .map(|s| s.keybindings)
        .unwrap_or_default()
}

/// Builds the menu again with the keys now chosen, on the main thread (where
/// the menu lives): read the keys, build, install, keep the new «Profile
/// Settings…» and enable it for the shown profile — all under one lock.
pub fn refresh(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let mut st = state();
        if let Ok((menu, item)) = assemble(&handle) {
            let _ = handle.set_menu(menu.clone());
            if let Some(win_menu) = menu.get(tauri::menu::WINDOW_SUBMENU_ID)
                && let Some(sub) = win_menu.as_submenu()
            {
                let _ = sub.set_as_windows_menu_for_nsapp();
            }
            let _ = item.set_enabled(st.shown.is_some());
            st.profile_item = Some(item);
        }
    });
}

/// The page shows profile `id` (none: Overview, Settings…).
pub fn set_shown_profile(id: Option<String>) {
    let mut st = state();
    st.shown = id;
    if let Some(item) = st.profile_item.as_ref() {
        let _ = item.set_enabled(st.shown.is_some());
    }
}

/// The menu bar as the app starts (Tauri installs it).
pub fn build(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let mut st = state();
    let (menu, item) = assemble(app)?;
    let _ = item.set_enabled(st.shown.is_some());
    st.profile_item = Some(item);
    Ok(menu)
}

/// The menu bar with the keys now chosen, and its «Profile Settings…».
fn assemble(app: &AppHandle) -> tauri::Result<(Menu<Wry>, MenuItem<Wry>)> {
    let info = app.package_info();
    let about = AboutMetadata {
        name: Some(info.name.clone()),
        version: Some(info.version.to_string()),
        ..Default::default()
    };
    let chosen = overrides(app);
    let settings_keys = keys::keys_of(OPEN_SETTINGS, &chosen);
    let profile_item = MenuItem::with_id(
        app,
        PROFILE_SETTINGS,
        "Profile Settings…",
        false,
        keys::keys_of(PROFILE_SETTINGS, &chosen).as_deref(),
    )?;
    let app_menu = Submenu::with_items(
        app,
        info.name.clone(),
        true,
        &[
            &PredefinedMenuItem::about(app, None, Some(about))?,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, OPEN_SETTINGS, "Settings…", true, settings_keys.as_deref())?,
            &profile_item,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::services(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::hide(app, None)?,
            &PredefinedMenuItem::hide_others(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, QUIT_APP, "Quit anclav", true, Some("CmdOrCtrl+Q"))?,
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
    let window = Submenu::with_id_and_items(
        app,
        tauri::menu::WINDOW_SUBMENU_ID,
        "Window",
        true,
        &[
            &MenuItem::with_id(app, OPEN_MAIN_WINDOW, "Main Window", true, Some("CmdOrCtrl+0"))?,
            &MenuItem::with_id(app, WINDOW_SETTINGS, "Settings…", true, None::<&str>)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::minimize(app, None)?,
            &PredefinedMenuItem::maximize(app, None)?,
            &PredefinedMenuItem::separator(app)?,
        ],
    )?;
    Ok((
        Menu::with_items(app, &[&app_menu, &file, &edit, &view, &window])?,
        profile_item,
    ))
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
    if id == QUIT_APP {
        crate::quit_guard::request_quit(app);
        return;
    }
    if id == OPEN_MAIN_WINDOW {
        crate::quit_guard::focus_main(app);
        return;
    }
    if id == OPEN_SETTINGS || id == WINDOW_SETTINGS || id == PROFILE_SETTINGS {
        // From a profile's browser window: that window's profile.
        let window = focused(app);
        let profile = (id == PROFILE_SETTINGS)
            .then(|| {
                window
                    .as_ref()
                    .and_then(|w| crate::browser_window::profile_of(w.label()))
            })
            .flatten();
        let action = if id == WINDOW_SETTINGS { OPEN_SETTINGS } else { id };
        page_action(app, MenuAction { action, profile });
        return;
    }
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

/// The main window comes forward and its page does `action`.
fn page_action(app: &AppHandle, action: MenuAction<'_>) {
    crate::quit_guard::focus_main(app);
    let _ = app.emit_to(crate::window::MAIN, MENU_ACTION_EVENT, action);
}
