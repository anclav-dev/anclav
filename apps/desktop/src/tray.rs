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
    AppHandle, Emitter, LogicalSize, Manager, Monitor, PhysicalPosition, Rect, WebviewUrl, WebviewWindow,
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
const WIDTH: f64 = 320.0;
const MIN_HEIGHT: f64 = 96.0;
const MAX_HEIGHT: f64 = 560.0;
/// Between the menu bar and the window, and the window and the screen's edge.
const GAP: f64 = 6.0;
/// A click on the icon that closed the open window (it lost focus to the
/// click) does not open it again.
const REOPEN_AFTER: Duration = Duration::from_millis(300);

/// When the window last closed, where its top-left corner goes, and whether
/// a «Quit & stop machines» shutdown is already in progress.
#[derive(Debug, Default)]
pub struct TrayState {
    closed: Mutex<Option<Instant>>,
    corner: Mutex<Option<PhysicalPosition<f64>>>,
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
        let _ = w.destroy();
        return;
    }
    let just_closed = state(app)
        .closed
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .is_some_and(|at| at.elapsed() < REOPEN_AFTER);
    if just_closed {
        return;
    }
    if let Err(e) = open(app, icon) {
        eprintln!("anclav: the menu bar window did not open: {e}");
    }
}

#[derive(Debug, Clone, Copy)]
struct MonitorBounds {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    scale: f64,
}

impl MonitorBounds {
    fn from_monitor(monitor: &Monitor) -> Self {
        Self {
            x: monitor.position().x,
            y: monitor.position().y,
            width: monitor.size().width,
            height: monitor.size().height,
            scale: monitor.scale_factor(),
        }
    }

    fn contains(self, pos: PhysicalPosition<f64>) -> bool {
        let left = f64::from(self.x);
        let top = f64::from(self.y);
        let right = left + f64::from(self.width);
        let bottom = top + f64::from(self.height);
        pos.x >= left && pos.x < right && pos.y >= top && pos.y < bottom
    }
}

fn popover_corner(
    icon: Rect,
    monitors: &[MonitorBounds],
    fallback: Option<MonitorBounds>,
    default_scale: f64,
) -> PhysicalPosition<f64> {
    let screen = monitors
        .iter()
        .copied()
        .find(|m| m.contains(icon.position.to_physical::<f64>(m.scale)))
        .or(fallback);
    let scale = screen.map_or(default_scale, |m| m.scale);
    let at = icon.position.to_physical::<f64>(scale);
    let size = icon.size.to_physical::<f64>(scale);
    let width = WIDTH * scale;
    let mut x = at.x + size.width / 2.0 - width / 2.0;
    if let Some(m) = screen {
        let left = f64::from(m.x) + GAP * scale;
        let right = f64::from(m.x) + f64::from(m.width) - width - GAP * scale;
        x = x.clamp(left, right.max(left));
    }
    PhysicalPosition::new(x, at.y + size.height + GAP * scale)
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
    let window = crate::tray_window::popover(crate::window::guarded(app, builder)).build()?;
    let monitors: Vec<MonitorBounds> = window
        .available_monitors()
        .unwrap_or_default()
        .iter()
        .map(MonitorBounds::from_monitor)
        .collect();
    let fallback = window
        .current_monitor()
        .ok()
        .flatten()
        .as_ref()
        .map(MonitorBounds::from_monitor);
    let default_scale = window.scale_factor()?;
    let corner = popover_corner(icon, &monitors, fallback, default_scale);
    *state(app).corner.lock().unwrap_or_else(PoisonError::into_inner) = Some(corner);
    window.set_position(corner)
}

/// The window closes as it loses focus (a click elsewhere, the icon's included).
pub fn on_window_event(window: &Window, event: &WindowEvent) {
    if let WindowEvent::Focused(false) = event {
        *state(window.app_handle())
            .closed
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(Instant::now());
        let _ = window.destroy();
    }
}

/// The page's height: the window takes it (within bounds) under the icon and
/// shows, the first time, in front.
#[tauri::command]
pub fn tray_fit(window: WebviewWindow, height: f64) {
    let height = height.clamp(MIN_HEIGHT, MAX_HEIGHT);
    let _ = window.set_size(LogicalSize::new(WIDTH, height));
    let corner = *state(window.app_handle())
        .corner
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    if let Some(corner) = corner {
        let _ = window.set_position(corner);
    }
    if !window.is_visible().unwrap_or(true) {
        #[cfg(any(debug_assertions, feature = "test-hooks"))]
        if crate::window::test_copy() {
            crate::test_hooks::tray_shown(&window);
            return;
        }
        crate::tray_window::bring_forward(&window);
    }
}

/// Where the window's top-left corner goes from now on (a test copy's: off
/// the screen but a sliver).
#[cfg(any(debug_assertions, feature = "test-hooks"))]
pub fn place_corner(app: &AppHandle, corner: PhysicalPosition<f64>) {
    *state(app).corner.lock().unwrap_or_else(PoisonError::into_inner) = Some(corner);
}

fn main_window(app: &AppHandle) -> Option<WebviewWindow> {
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
mod tests {
    use tauri::{PhysicalSize, Position, Size};

    use super::*;

    fn physical_rect(x: i32, y: i32, w: u32, h: u32) -> Rect {
        Rect {
            position: Position::Physical(PhysicalPosition::new(x, y)),
            size: Size::Physical(PhysicalSize::new(w, h)),
        }
    }

    #[test]
    fn popover_corner_clamps_to_the_monitor_containing_the_tray_icon() {
        let primary = MonitorBounds {
            x: 0,
            y: 0,
            width: 2560,
            height: 1440,
            scale: 2.0,
        };
        let secondary_right = MonitorBounds {
            x: 2560,
            y: 0,
            width: 1920,
            height: 1080,
            scale: 1.0,
        };
        let secondary_left = MonitorBounds {
            x: -1920,
            y: 0,
            width: 1920,
            height: 1080,
            scale: 1.0,
        };
        let monitors = [primary, secondary_right, secondary_left];

        // Click near right edge of 1x secondary monitor on the right: must use scale=1.0
        // and clamp inside [2560 + 6, 2560 + 1920 - 320 - 6] = [2566, 4154].
        let right_icon = physical_rect(4440, 0, 24, 24);
        let corner = popover_corner(right_icon, &monitors, Some(primary), 2.0);
        assert_eq!(corner, PhysicalPosition::new(4154.0, 30.0));

        // Click near left edge of 1x secondary monitor at negative x: clamps to [-1920 + 6].
        let left_icon = physical_rect(-1900, 0, 24, 24);
        let corner = popover_corner(left_icon, &monitors, Some(primary), 2.0);
        assert_eq!(corner, PhysicalPosition::new(-1914.0, 30.0));

        // Click outside all listed monitors falls back to current_monitor.
        let outside = physical_rect(9000, 0, 24, 24);
        let corner = popover_corner(outside, &monitors, Some(primary), 2.0);
        assert_eq!(corner, PhysicalPosition::new(2560.0 - 640.0 - 12.0, 36.0));
    }
}
