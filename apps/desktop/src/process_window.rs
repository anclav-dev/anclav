//! A profile's process monitor in a window of its own («Open in a window»),
//! one per profile: the same list as the profile's «Processes», watched
//! while the window is shown. Closing it closes only the window; nothing in
//! the machine stops. The window loads only the app's own page, its commands
//! reach only its own profile, and its size and place are kept for the next.

use std::sync::{Mutex, PoisonError};

use anclav_store_fs::WindowFrame;
use tauri::{
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};

use crate::Shared;
use crate::error::{Code, CommandError, CommandResult};
use crate::off_main;
use crate::views::ProfileSummary;

/// A process window's label is this and its profile's id.
const PREFIX: &str = "processes-";
/// The page a process window loads (`web/processes.html`).
const PAGE: &str = "processes.html";
const DEFAULT_WIDTH: f64 = 980.0;
const DEFAULT_HEIGHT: f64 = 660.0;
const MIN_WIDTH: f64 = 560.0;
const MIN_HEIGHT: f64 = 360.0;
/// Another profile's window opens this much lower and to the right of the
/// saved place for each one already open, not on top of it.
const CASCADE: i32 = 28;

pub fn label(id: &str) -> String {
    format!("{PREFIX}{id}")
}

/// The profile of a process window's label; `None` for any other window.
pub fn profile_of(label: &str) -> Option<&str> {
    label.strip_prefix(PREFIX).filter(|id| !id.is_empty())
}

/// Whether the window labelled `window` may watch and signal profile `id`'s
/// processes: the main window any, a process window its own only.
pub fn may_watch(window: &str, id: &str) -> CommandResult<()> {
    if window == crate::window::MAIN || profile_of(window) == Some(id) {
        Ok(())
    } else {
        Err(CommandError::new(Code::Internal))
    }
}

/// The size and place the person last gave a process window, until saved.
#[derive(Debug, Default)]
pub struct ProcessWindows {
    frame: Mutex<Option<WindowFrame>>,
}

impl ProcessWindows {
    fn frame(&self) -> std::sync::MutexGuard<'_, Option<WindowFrame>> {
        self.frame.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The window's own profile as the sidebar shows it (its name, its
/// machine's state, whether it is a Direct VPS): asked again when the
/// profiles change.
#[tauri::command]
pub async fn process_window_profile(app: AppHandle, window: WebviewWindow) -> CommandResult<ProfileSummary> {
    let id = profile_of(window.label())
        .map(str::to_owned)
        .ok_or_else(|| CommandError::new(Code::Internal))?;
    off_main::run(app, move |_, shared| {
        let profile = shared.core.profile(&id)?;
        Ok(crate::profiles::detail(shared, &profile)?.summary)
    })
    .await
}

/// Opens the profile's process window, or raises and focuses the open one.
#[tauri::command]
pub async fn process_window_show(app: AppHandle, id: String) -> CommandResult<()> {
    off_main::run(app, move |app, shared| {
        let profile = shared.core.profile(&id)?;
        if let Some(window) = app.get_webview_window(&label(&id)) {
            let _ = window.unminimize();
            let _ = window.show();
            let _ = window.set_focus();
            return Ok(());
        }
        build(app, shared, &id, &profile.name).map_err(CommandError::failed)?;
        Ok(())
    })
    .await
}

/// Closes the window that asks (its own «✕»): nothing in the machine stops.
#[tauri::command]
pub async fn process_window_close(window: WebviewWindow) -> CommandResult<()> {
    if profile_of(window.label()).is_none() {
        return Err(CommandError::new(Code::Internal));
    }
    window.close().map_err(CommandError::failed)
}

fn build(app: &AppHandle, shared: &Shared, id: &str, name: &str) -> tauri::Result<WebviewWindow> {
    let last = *shared.process_windows.frame();
    let saved = last.or_else(|| shared.core.settings().ok().and_then(|s| s.process_window));
    let builder = WebviewWindowBuilder::new(app, label(id), WebviewUrl::App(PAGE.into())).on_page_load(
        |window, payload| {
            // A page loaded anew has no watch: the ones it had end.
            if payload.event() == tauri::webview::PageLoadEvent::Started {
                crate::processes::page_loaded(&window);
            }
            if payload.event() == tauri::webview::PageLoadEvent::Finished
                && let Ok(full) = window.is_fullscreen()
            {
                let _ = window.eval(crate::window::fullscreen_js(full));
            }
        },
    );
    let builder = crate::window::guarded(app, builder)
        .min_inner_size(MIN_WIDTH, MIN_HEIGHT)
        .resizable(true);
    let open = app
        .webview_windows()
        .keys()
        .filter(|l| profile_of(l).is_some())
        .count();
    let builder = match saved.map(|f| cascaded(f, open)) {
        Some(f) => {
            let builder = builder.inner_size(f64::from(f.width), f64::from(f.height));
            if on_a_screen(app, f) {
                builder.position(f64::from(f.x), f64::from(f.y))
            } else {
                builder.center()
            }
        }
        None => builder.inner_size(DEFAULT_WIDTH, DEFAULT_HEIGHT).center(),
    };
    let initial_title = format!("{name} — Processes");
    crate::browser_window::named(frame(builder), &initial_title)
        .focused(true)
        .build()
}

/// `f` moved down and right for each of the `open` process windows.
fn cascaded(f: WindowFrame, open: usize) -> WindowFrame {
    let step = i32::try_from(open).unwrap_or(i32::MAX).saturating_mul(CASCADE);
    WindowFrame {
        x: f.x.saturating_add(step),
        y: f.y.saturating_add(step),
        ..f
    }
}

/// Whether a saved place still lies on one of the screens (one may have been
/// taken away since): otherwise the window opens in the middle.
fn on_a_screen(app: &AppHandle, f: WindowFrame) -> bool {
    let Ok(screens) = app.available_monitors() else {
        return false;
    };
    screens.iter().any(|m| {
        let scale = m.scale_factor();
        let at: LogicalPosition<f64> = m.position().to_logical(scale);
        let size: LogicalSize<f64> = m.size().to_logical(scale);
        let (x, y) = (f64::from(f.x), f64::from(f.y));
        x >= at.x && y >= at.y && x < at.x + size.width && y < at.y + size.height
    })
}

/// macOS: the page's own bar is the window's title bar (its name, its
/// controls), with the system's buttons over its left end — one header.
#[cfg(target_os = "macos")]
fn frame(
    builder: WebviewWindowBuilder<'_, tauri::Wry, AppHandle>,
) -> WebviewWindowBuilder<'_, tauri::Wry, AppHandle> {
    builder
        .title_bar_style(tauri::TitleBarStyle::Overlay)
        .hidden_title(true)
        .traffic_light_position(crate::window::TRAFFIC_LIGHTS_COMPACT)
}

#[cfg(not(target_os = "macos"))]
fn frame(
    builder: WebviewWindowBuilder<'_, tauri::Wry, AppHandle>,
) -> WebviewWindowBuilder<'_, tauri::Wry, AppHandle> {
    builder
}

/// A process window's events: its size and place are kept; when it goes,
/// its watches end and the size and place are saved. True when the window
/// was a process window.
pub fn on_window_event(window: &tauri::Window, event: &tauri::WindowEvent) -> bool {
    if profile_of(window.label()).is_none() {
        return false;
    }
    let shared = window.state::<Shared>();
    match event {
        tauri::WindowEvent::Resized(_) | tauri::WindowEvent::Moved(_) => {
            if let Some(f) = frame_of(window) {
                *shared.process_windows.frame() = Some(f);
            }
            // Full screen hides the system's buttons: the title bar takes their room back.
            if matches!(event, tauri::WindowEvent::Resized(_))
                && let (Ok(full), Some(page)) = (
                    window.is_fullscreen(),
                    window.app_handle().get_webview_window(window.label()),
                )
            {
                let _ = page.eval(crate::window::fullscreen_js(full));
            }
        }
        tauri::WindowEvent::Destroyed => {
            crate::processes::window_gone(window.app_handle(), window.label());
            keep_frame(window.app_handle());
        }
        _ => {}
    }
    true
}

/// The window's size and place now, in points.
fn frame_of(window: &tauri::Window) -> Option<WindowFrame> {
    let scale = window.scale_factor().ok()?;
    let size: LogicalSize<f64> = window.inner_size().ok()?.to_logical(scale);
    let at: LogicalPosition<f64> = window.outer_position().ok()?.to_logical(scale);
    // Points fit: a window is never that large nor that far.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let frame = WindowFrame {
        width: size.width.round() as u32,
        height: size.height.round() as u32,
        x: at.x.round() as i32,
        y: at.y.round() as i32,
    };
    Some(frame)
}

/// Saves the size and place the person last gave a process window, off the
/// window's thread.
fn keep_frame(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let shared = app.state::<Shared>();
        let Some(frame) = *shared.process_windows.frame() else {
            return;
        };
        if shared
            .core
            .settings()
            .is_ok_and(|s| s.process_window != Some(frame))
        {
            let _ = shared.core.settings.update(|s| s.process_window = Some(frame));
        }
    });
}

/// Each open process window hears of its own profile only, as a list of one.
pub fn after_publish(app: &AppHandle, profiles: &[ProfileSummary]) {
    for (name, _) in app.webview_windows() {
        let Some(id) = profile_of(&name) else { continue };
        let own: Vec<&ProfileSummary> = profiles.iter().filter(|p| p.id == id).collect();
        let _ = app.emit_to(name.as_str(), crate::machines::PROFILES_EVENT, &own);
    }
}

/// Closes every process window (the main window closed).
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
    fn another_profiles_window_opens_off_the_saved_place() {
        let f = WindowFrame {
            width: 900,
            height: 600,
            x: 100,
            y: 50,
        };
        assert_eq!(cascaded(f, 0), f);
        let second = cascaded(f, 2);
        assert_eq!((second.x, second.y, second.width), (156, 106, 900));
    }

    #[test]
    fn a_process_window_reaches_only_its_own_profile() {
        assert_eq!(profile_of(&label("work")), Some("work"));
        assert_eq!(profile_of("processes-"), None);
        assert_eq!(profile_of("terminal-work"), None);
        assert!(may_watch("main", "home").is_ok());
        assert!(may_watch(&label("work"), "work").is_ok());
        assert!(may_watch(&label("work"), "home").is_err());
        assert!(may_watch("terminal-work", "work").is_err());
        assert!(may_watch("browser-work", "work").is_err());
    }
}
