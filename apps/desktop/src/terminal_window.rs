//! A profile's terminal in a window of its own, one per profile: the same shell
//! the profile's page showed moves into it, with what was on its screen
//! (`terminal_screen`), and back when the window closes: closing the window
//! never ends the shell. The window loads only the app's own page and its
//! commands reach only its own profile, as a browser window's do.

use std::sync::{Mutex, PoisonError};

use anclav_store_fs::WindowSize;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::Shared;
use crate::error::{Code, CommandError, CommandResult};
use crate::off_main;

/// A terminal window's label is this and its profile's id.
const PREFIX: &str = "terminal-";
/// The page a terminal window loads (`web/terminal.html`).
const PAGE: &str = "terminal.html";
/// The main window hears where a profile's shell is shown ([`Moved`]).
pub const MOVED_EVENT: &str = "terminal-moved";
/// The main window hears that a profile's shell ended (the profile's id),
/// wherever it was shown.
pub const ENDED_EVENT: &str = "terminal-ended";
const DEFAULT_SIZE: WindowSize = WindowSize {
    width: 900,
    height: 560,
};
const MIN_WIDTH: f64 = 420.0;
const MIN_HEIGHT: f64 = 240.0;

pub fn label(id: &str) -> String {
    format!("{PREFIX}{id}")
}

/// The profile of a terminal window's label; `None` for any other window.
pub fn profile_of(label: &str) -> Option<&str> {
    label.strip_prefix(PREFIX).filter(|id| !id.is_empty())
}

/// Whether the window labelled `window` may act on profile `id`'s shell: the
/// main window on any (true), a terminal window on its own (false); any other
/// is refused.
pub fn may_reach(window: &str, id: &str) -> CommandResult<bool> {
    if window == crate::window::MAIN {
        return Ok(true);
    }
    match profile_of(window) {
        Some(own) if own == id => Ok(false),
        _ => Err(CommandError::new(Code::Internal)),
    }
}

/// The size the person last gave a terminal window, until it is saved.
#[derive(Debug, Default)]
pub struct TerminalWindows {
    size: Mutex<Option<WindowSize>>,
}

/// A profile's shell moved into its terminal window (`away`) or out of it.
#[derive(Debug, Clone, Serialize)]
pub struct Moved {
    pub id: String,
    pub away: bool,
}

/// Tells the main window where the profile's shell is shown.
pub fn moved(app: &AppHandle, id: &str, away: bool) {
    let _ = app.emit_to(
        crate::window::MAIN,
        MOVED_EVENT,
        Moved {
            id: id.to_owned(),
            away,
        },
    );
}

/// What a terminal window's page is told of its profile.
#[derive(Debug, Clone, Serialize)]
pub struct TerminalProfile {
    pub id: String,
    pub name: String,
}

#[tauri::command]
pub async fn terminal_profile(app: AppHandle, window: WebviewWindow) -> CommandResult<TerminalProfile> {
    let id = profile_of(window.label())
        .map(str::to_owned)
        .ok_or_else(|| CommandError::new(Code::Internal))?;
    off_main::run(app, move |_, shared| {
        let profile = shared.core.profile(&id)?;
        Ok(TerminalProfile {
            id,
            name: profile.name,
        })
    })
    .await
}

/// Opens the profile's terminal window, which takes its shell over (or starts
/// one), or raises and focuses the open one.
#[tauri::command]
pub async fn terminal_window_show(app: AppHandle, id: String) -> CommandResult<()> {
    off_main::run(app, move |app, shared| {
        let profile = shared.core.profile(&id)?;
        if let Some(window) = app.get_webview_window(&label(&id)) {
            if !crate::window::test_copy() {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
            return Ok(());
        }
        build(app, shared, &id, &profile.name).map_err(CommandError::failed)?;
        Ok(())
    })
    .await
}

/// Closes the profile's terminal window: its shell comes back to the page.
#[tauri::command]
pub async fn terminal_window_close(app: AppHandle, id: String) -> CommandResult<()> {
    if let Some(window) = app.get_webview_window(&label(&id)) {
        window.close().map_err(CommandError::failed)?;
    }
    Ok(())
}

fn build(app: &AppHandle, shared: &Shared, id: &str, name: &str) -> tauri::Result<WebviewWindow> {
    let last = *shared
        .terminal_windows
        .size
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let size = last
        .or_else(|| shared.core.settings().ok().and_then(|s| s.terminal_window))
        .unwrap_or(DEFAULT_SIZE);
    let builder = WebviewWindowBuilder::new(app, label(id), WebviewUrl::App(PAGE.into()))
        .inner_size(f64::from(size.width), f64::from(size.height))
        .min_inner_size(MIN_WIDTH, MIN_HEIGHT)
        .resizable(true);
    #[cfg(any(debug_assertions, feature = "test-hooks"))]
    let builder = builder.on_page_load(|window, payload| {
        if payload.event() == tauri::webview::PageLoadEvent::Finished {
            crate::test_hooks::on_load(&window);
        }
    });
    let initial_title = format!("{name} — Terminal");
    let builder = frame(crate::window::guarded(app, builder));
    #[cfg(any(debug_assertions, feature = "test-hooks"))]
    let window = crate::test_hooks::place_terminal(app, builder, id, &initial_title, f64::from(size.height))
        .build()?;
    #[cfg(not(any(debug_assertions, feature = "test-hooks")))]
    let window = named(builder, &initial_title).center().focused(true).build()?;
    #[cfg(any(debug_assertions, feature = "test-hooks"))]
    crate::test_hooks::terminal_built(app, id);
    Ok(window)
}

/// The page names the window («<profile> — terminal», in the person's language);
/// the profile's name until it does.
pub fn named<'a>(
    builder: WebviewWindowBuilder<'a, tauri::Wry, AppHandle>,
    name: &str,
) -> WebviewWindowBuilder<'a, tauri::Wry, AppHandle> {
    crate::browser_window::named(builder, name)
}

/// macOS: the title bar in the window's own colour.
#[cfg(target_os = "macos")]
fn frame(
    builder: WebviewWindowBuilder<'_, tauri::Wry, AppHandle>,
) -> WebviewWindowBuilder<'_, tauri::Wry, AppHandle> {
    builder.title_bar_style(tauri::TitleBarStyle::Transparent)
}

#[cfg(not(target_os = "macos"))]
fn frame(
    builder: WebviewWindowBuilder<'_, tauri::Wry, AppHandle>,
) -> WebviewWindowBuilder<'_, tauri::Wry, AppHandle> {
    builder
}

/// A terminal window's events: its size is kept; closing it leaves its shell
/// running and tells the main window, which shows it again. True when the
/// window was a terminal window.
pub fn on_window_event(window: &tauri::Window, event: &tauri::WindowEvent) -> bool {
    let Some(id) = profile_of(window.label()) else {
        return false;
    };
    let shared = window.state::<Shared>();
    match event {
        tauri::WindowEvent::Resized(size) => {
            if let Ok(scale) = window.scale_factor() {
                let points = size.to_logical::<f64>(scale);
                // Points fit in u32: a window is never that large.
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let size = WindowSize {
                    width: points.width.round() as u32,
                    height: points.height.round() as u32,
                };
                *shared
                    .terminal_windows
                    .size
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner) = Some(size);
            }
        }
        tauri::WindowEvent::Destroyed => {
            shared.screens.leave(window.label());
            moved(window.app_handle(), id, false);
            keep_size(window.app_handle());
        }
        _ => {}
    }
    true
}

/// Saves the size the person last gave a terminal window, off the window's thread.
fn keep_size(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let shared = app.state::<Shared>();
        let Some(size) = *shared
            .terminal_windows
            .size
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
        else {
            return;
        };
        if shared
            .core
            .settings()
            .is_ok_and(|s| s.terminal_window != Some(size))
        {
            let _ = shared.core.settings.update(|s| s.terminal_window = Some(size));
        }
    });
}

/// Closes every terminal window (the main window closed).
pub fn close_all(app: &AppHandle) {
    for (name, window) in app.webview_windows() {
        if profile_of(&name).is_some() {
            let _ = window.close();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_terminal_window_reaches_only_its_own_profile() {
        assert_eq!(profile_of(&label("work")), Some("work"));
        assert_eq!(profile_of("terminal-"), None);
        assert_eq!(profile_of("browser-work"), None);
        assert_eq!(may_reach("main", "home").ok(), Some(true));
        assert_eq!(may_reach(&label("work"), "work").ok(), Some(false));
        assert!(may_reach(&label("work"), "home").is_err());
        assert!(may_reach("browser-work", "work").is_err());
    }
}
