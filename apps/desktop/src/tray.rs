//! The app's icon in the menu bar (macOS status item), shown while Settings
//! keeps «Show the icon in the menu bar» on. A click opens a small window
//! under it (`tray.html`): the running machines with their load, Anclav's
//! total, and the app's few actions. A native menu cannot show live charts
//! with aligned numbers, so the window is the app's own page; it exists only
//! while open (made on the click, gone when it loses focus), and its page
//! reads the load only while shown: nothing runs while it is closed.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use anclav_app::{MachineRuntime, RuntimeStatus};
use tauri::image::Image;
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, Rect, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, Window, WindowEvent,
};

use crate::error::CommandResult;
use crate::off_main;
use crate::settings::AppSettingsView;

/// The window's label; `capabilities/tray.json` grants commands to it.
pub const LABEL: &str = "tray";
const ICON_ID: &str = "anclav";
/// The main window hears that the person picked a profile in the window.
pub const OPEN_PROFILE_EVENT: &str = "open-profile";
/// The main window hears that the person picked Settings in the menu bar window.
pub const OPEN_SETTINGS_EVENT: &str = "open-settings";
pub(crate) const WIDTH: f64 = 320.0;
const MIN_HEIGHT: f64 = 96.0;
const MAX_HEIGHT: f64 = 560.0;
/// A click on the icon that closed the open window (it lost focus to the
/// click) does not open it again.
const REOPEN_AFTER: Duration = Duration::from_millis(300);
/// Ignores transient macOS activation/Space-transition blur events fired while
/// the popover is still coming forward.
const FOCUS_SETTLE: Duration = Duration::from_millis(200);

#[derive(Debug, Default)]
struct PopoverState {
    generation: u64,
    show_requested: bool,
    shown_at: Option<Instant>,
    recheck_scheduled: bool,
    deactivate_on_dismiss: bool,
    closed: Option<Instant>,
    corner: Option<PhysicalPosition<f64>>,
}

/// Popover lifecycle state and whether a «Quit & stop machines» shutdown is in progress.
#[derive(Debug, Default)]
pub struct TrayState {
    popover: Mutex<PopoverState>,
    stopping_all: AtomicBool,
}

/// Shows the icon or removes it.
pub fn apply(app: &AppHandle, on: bool) -> tauri::Result<()> {
    // A test copy leaves the person's menu bar alone; its script opens the
    // window (`test_hooks`).
    let on = on && !crate::window::test_copy();
    match (on, app.tray_by_id(ICON_ID)) {
        (true, None) => build(app).map(drop),
        (false, Some(_)) => {
            app.remove_tray_by_id(ICON_ID);
            if let Some(w) = app.get_webview_window(LABEL) {
                let _ = w.destroy();
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

fn build(app: &AppHandle) -> tauri::Result<TrayIcon> {
    let icon = Image::new_owned(
        crate::tray_icon::rgba(),
        crate::tray_icon::SIZE,
        crate::tray_icon::SIZE,
    );
    TrayIconBuilder::with_id(ICON_ID)
        .icon(icon)
        .icon_as_template(true)
        .tooltip("anclav")
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                rect,
                button: MouseButton::Left | MouseButton::Right,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                toggle(tray.app_handle(), rect);
            }
        })
        .build(app)
}

fn state(app: &AppHandle) -> &TrayState {
    &app.state::<crate::Shared>().inner().tray
}

fn toggle(app: &AppHandle, icon: Rect) {
    if let Some(w) = app.get_webview_window(LABEL) {
        let deactivate = {
            let mut p = state(app).popover.lock().unwrap_or_else(PoisonError::into_inner);
            p.closed = Some(Instant::now());
            p.deactivate_on_dismiss
        };
        crate::tray_window::dismiss(w, deactivate);
        return;
    }
    let just_closed = state(app)
        .popover
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .closed
        .is_some_and(|at| at.elapsed() < REOPEN_AFTER);
    if just_closed {
        return;
    }
    if let Err(e) = open(app, icon) {
        eprintln!("anclav: the menu bar window did not open: {e}");
    }
}

/// Made hidden; the page shows it once it knows its height (`tray_fit`).
pub fn open(app: &AppHandle, icon: Rect) -> tauri::Result<()> {
    let builder = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("tray.html".into()))
        .title("anclav")
        .inner_size(WIDTH, MIN_HEIGHT)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .visible(false);
    {
        let mut p = state(app).popover.lock().unwrap_or_else(PoisonError::into_inner);
        p.generation = p.generation.wrapping_add(1);
        p.show_requested = false;
        p.shown_at = None;
        p.recheck_scheduled = false;
        p.deactivate_on_dismiss = false;
    }
    let window = crate::tray_window::popover(crate::window::guarded(app, builder)).build()?;
    crate::tray_window::prepare(&window);
    let corner = crate::tray_window::corner_for_icon(&window, icon, WIDTH)?;
    state(app)
        .popover
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .corner = Some(corner);
    window.set_position(corner)
}

pub(crate) fn should_close_on_blur(shown_at: Option<Instant>, now: Instant) -> bool {
    shown_at.is_some_and(|at| now.saturating_duration_since(at) >= FOCUS_SETTLE)
}

fn schedule_focus_recheck(app: AppHandle, generation: u64) {
    std::thread::spawn(move || {
        std::thread::sleep(FOCUS_SETTLE);
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            let same_shown = {
                let p = state(&handle)
                    .popover
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner);
                p.generation == generation && p.shown_at.is_some()
            };
            if !same_shown {
                return;
            }
            if let Some(w) = handle.get_webview_window(LABEL)
                && !w.is_focused().unwrap_or(false)
            {
                state(&handle)
                    .popover
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .closed = Some(Instant::now());
                let _ = w.destroy();
            }
        });
    });
}

/// The window closes as it loses focus (a click elsewhere, the icon's included).
pub fn on_window_event(window: &Window, event: &WindowEvent) {
    let app = window.app_handle();
    match event {
        WindowEvent::Focused(false) => {
            let now = Instant::now();
            let mut p = state(app).popover.lock().unwrap_or_else(PoisonError::into_inner);
            if p.shown_at.is_none() {
                return;
            }
            if should_close_on_blur(p.shown_at, now) {
                p.closed = Some(now);
                drop(p);
                let _ = window.destroy();
                return;
            }
            if !p.recheck_scheduled {
                p.recheck_scheduled = true;
                let generation = p.generation;
                drop(p);
                schedule_focus_recheck(app.clone(), generation);
            }
        }
        WindowEvent::Destroyed => {
            if app.get_webview_window(LABEL).is_none() {
                let mut p = state(app).popover.lock().unwrap_or_else(PoisonError::into_inner);
                p.show_requested = false;
                p.shown_at = None;
                p.recheck_scheduled = false;
            }
        }
        _ => {}
    }
}

/// The page's height: the window takes it (within bounds) under the icon and
/// shows, the first time, in front.
#[tauri::command]
pub fn tray_fit(window: WebviewWindow, height: f64) {
    let height = height.clamp(MIN_HEIGHT, MAX_HEIGHT);
    let _ = window.set_size(LogicalSize::new(WIDTH, height));
    let (corner, first_gen) = {
        let mut p = state(window.app_handle())
            .popover
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let first = if p.show_requested {
            None
        } else {
            p.show_requested = true;
            Some(p.generation)
        };
        (p.corner, first)
    };
    if let Some(corner) = corner {
        let _ = window.set_position(corner);
    }
    if let Some(generation) = first_gen {
        #[cfg(any(debug_assertions, feature = "test-hooks"))]
        if crate::window::test_copy() {
            crate::test_hooks::tray_shown(&window);
            return;
        }
        let app = window.app_handle().clone();
        crate::tray_window::bring_forward(&window, move |was_active| {
            let mut p = state(&app).popover.lock().unwrap_or_else(PoisonError::into_inner);
            if p.generation == generation {
                p.shown_at = Some(Instant::now());
                p.deactivate_on_dismiss = !was_active;
            }
        });
    }
}

/// Where the window's top-left corner goes from now on (a test copy's: off
/// the screen but a sliver).
#[cfg(any(debug_assertions, feature = "test-hooks"))]
pub fn place_corner(app: &AppHandle, corner: PhysicalPosition<f64>) {
    state(app)
        .popover
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .corner = Some(corner);
}

fn main_window(app: &AppHandle) -> Option<WebviewWindow> {
    if let Some(tray) = app.get_webview_window(LABEL) {
        let _ = tray.destroy();
    }
    let main = app.get_webview_window(crate::window::MAIN)?;
    let _ = main.unminimize();
    let _ = main.show();
    let _ = main.set_focus();
    Some(main)
}

/// «Open anclav»: the main window in front.
#[tauri::command]
pub fn tray_open_main(app: AppHandle) {
    main_window(&app);
}

/// «Settings»: brings the main window in front and opens Settings.
#[tauri::command]
pub fn tray_open_settings(app: AppHandle) {
    if let Some(main) = main_window(&app) {
        let _ = main.emit(OPEN_SETTINGS_EVENT, ());
    }
}

/// A machine's row: its profile's page in the main window.
#[tauri::command]
pub fn tray_open_profile(app: AppHandle, id: String) {
    if let Some(main) = main_window(&app) {
        let _ = main.emit(OPEN_PROFILE_EVENT, id);
    }
}

/// «Quit» (machines keep running) or «Quit & stop machines» (stops running local
/// virtual machines cleanly before quitting; remote server machines stay up).
#[tauri::command]
pub fn tray_quit(app: AppHandle, stop_machines: Option<bool>) {
    if stop_machines.unwrap_or(false) {
        quit_stopping_machines(app);
        return;
    }
    if !crate::browser_window::hold_exit(&app) {
        app.exit(0);
    }
}

fn quit_stopping_machines(app: AppHandle) {
    if state(&app).stopping_all.swap(true, Ordering::AcqRel) {
        return;
    }
    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = w.destroy();
    }
    crate::browser_window::begin_close_all(&app);
    let handle = app.clone();
    std::thread::spawn(move || {
        let shared = handle.state::<crate::Shared>();
        shared.browsers.wait_all_closed();
        let running_local: Vec<_> = shared
            .core
            .profile_service()
            .list()
            .unwrap_or_default()
            .into_iter()
            .filter(|p| {
                p.location.is_local()
                    && matches!(
                        shared.core.runtime.status(&p.id),
                        Ok(RuntimeStatus::Running { .. })
                    )
            })
            .map(|p| p.id)
            .collect();
        std::thread::scope(|s| {
            for id in &running_local {
                let core = &shared.core;
                s.spawn(move || {
                    let _ = core.machines().stop(id);
                });
            }
        });
        handle.exit(0);
    });
}

/// Settings → «Show the icon in the menu bar».
#[tauri::command]
pub async fn set_menu_bar_icon(app: AppHandle, on: bool) -> CommandResult<AppSettingsView> {
    let view = off_main::run(app.clone(), move |_, shared| {
        shared.core.settings.update(|s| s.menu_bar_icon = on)?;
        crate::settings::view(&shared.core)
    })
    .await?;
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Err(e) = apply(&handle, on) {
            eprintln!("anclav: the menu bar icon: {e}");
        }
    });
    Ok(view)
}

#[cfg(test)]
#[path = "tray_tests.rs"]
mod tests;
