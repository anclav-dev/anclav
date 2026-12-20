//! The app's menu bar icon (macOS status item popover `tray.html`; Linux
//! native menu `tray_menu.rs`), shown while Settings keeps the icon on.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, LogicalPosition, Manager, Rect, WebviewUrl, WindowEvent};
use crate::{AppHandle, WebviewWindow, WebviewWindowBuilder, Window};

use crate::error::CommandResult;
use crate::off_main;
use crate::settings::AppSettingsView;
pub use crate::tray_icon::set_attention;
use crate::tray_popover::{Blur, Click, FOCUS_SETTLE, Popover};

/// The window's label; `capabilities/tray.json` grants commands to it.
pub const LABEL: &str = "tray";
pub(crate) const ICON_ID: &str = "anclav";
/// The main window hears that the person picked a profile in the window.
pub const OPEN_PROFILE_EVENT: &str = "open-profile";
/// The main window hears that the person picked Settings in the menu bar window.
pub const OPEN_SETTINGS_EVENT: &str = "open-settings";
pub(crate) const WIDTH: f64 = 320.0;
const MIN_HEIGHT: u32 = 96;
const MAX_HEIGHT: u32 = 560;

/// Popover lifecycle state, pending tool-ask badge state, and shutdown guard.
#[derive(Debug, Default)]
pub struct TrayState {
    popover: Mutex<Popover>,
    stopping_all: AtomicBool,
    pub(crate) pending_asks: AtomicUsize,
    pub(crate) rendered_attention: AtomicBool,
}

/// Shows the icon, or removes it with its window. The window is made on the
/// first click (`open`), not here: a person who never clicks never pays for it.
pub fn apply(app: &AppHandle, on: bool) -> tauri::Result<()> {
    // A test copy leaves the person's menu bar alone; its script opens the
    // window (`test_hooks`).
    let on = on && !crate::window::test_copy();
    match (on, app.tray_by_id(ICON_ID)) {
        (true, None) => build(app).map(drop),
        (false, Some(_)) => {
            app.remove_tray_by_id(ICON_ID);
            free(app);
            Ok(())
        }
        _ => Ok(()),
    }
}

fn build(app: &AppHandle) -> tauri::Result<TrayIcon> {
    let state = &app.state::<crate::Shared>().inner().tray;
    let pending = state.pending_asks.load(Ordering::Acquire);
    let attention = pending > 0;
    state.rendered_attention.store(attention, Ordering::Release);
    let builder = TrayIconBuilder::with_id(ICON_ID)
        .icon(crate::tray_icon::image(attention))
        .icon_as_template(true)
        .tooltip(crate::tray_icon::tooltip(attention));
    // A Linux tray reports no clicks, it only shows the icon's menu.
    #[cfg(target_os = "linux")]
    let builder = builder
        .menu(&crate::tray_menu::build(app, pending)?)
        .on_menu_event(crate::tray_menu::on_event);
    builder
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

fn popover(app: &AppHandle) -> MutexGuard<'_, Popover> {
    app.state::<crate::Shared>()
        .inner()
        .tray
        .popover
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

/// The window, made hidden on the first open: its page loads, says its height
/// and the window shows then, at that size.
fn ensure(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    if let Some(window) = app.get_webview_window(LABEL) {
        return Ok(window);
    }
    let builder = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("tray.html".into()))
        .title("anclav")
        .inner_size(WIDTH, f64::from(MIN_HEIGHT))
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .visible(false);
    popover(app).forget();
    let window = crate::tray_window::popover(crate::window::guarded(app, builder)).build()?;
    crate::tray_window::prepare(&window);
    Ok(window)
}

/// Hides the window if it is open (an action of its own, the app quitting).
fn hide(app: &AppHandle) {
    let was_open = popover(app).hide(None);
    if was_open && let Some(w) = app.get_webview_window(LABEL) {
        crate::tray_window::hide(&w);
    }
}

/// Hides the open window as the person's doing (focus elsewhere, the icon,
/// Esc): a click on the icon right after does not open it again.
fn dismiss(app: &AppHandle) {
    let was_open = popover(app).hide(Some(Instant::now()));
    if was_open && let Some(w) = app.get_webview_window(LABEL) {
        crate::tray_window::hide(&w);
    }
}

/// Lets the window go (the icon turned off, the main window gone, so the app
/// can quit as before).
pub fn free(app: &AppHandle) {
    popover(app).forget();
    if let Some(w) = app.get_webview_window(LABEL) {
        crate::tray_window::free(w);
    }
}

fn toggle(app: &AppHandle, icon: Rect) {
    let click = popover(app).click(Instant::now());
    match click {
        Click::Hide => dismiss(app),
        Click::Ignore => {}
        Click::Show => {
            if let Err(e) = open(app, icon) {
                eprintln!("anclav: the menu bar window did not open: {e}");
            }
        }
    }
}

/// Places the window under the icon and shows it.
pub fn open(app: &AppHandle, icon: Rect) -> tauri::Result<()> {
    let window = ensure(app)?;
    let corner = crate::tray_window::corner_for_icon(&window, icon, WIDTH)?;
    present(app, &window, corner)
}

/// A test copy's window: at `corner` (off the screen but a sliver).
#[cfg(any(debug_assertions, feature = "test-hooks"))]
pub fn open_at(app: &AppHandle, corner: LogicalPosition<f64>) -> tauri::Result<()> {
    let window = ensure(app)?;
    present(app, &window, corner)
}

/// Moves the hidden window to `corner` (in points, whatever screen it is on
/// now), then shows it at once if the page has said its height, else as soon
/// as it does (`tray_fit`).
fn present(app: &AppHandle, window: &WebviewWindow, corner: LogicalPosition<f64>) -> tauri::Result<()> {
    window.set_position(corner)?;
    let now = popover(app).request();
    if let Some(generation) = now {
        show(window, generation);
    }
    Ok(())
}

fn show(window: &WebviewWindow, generation: u64) {
    #[cfg(any(debug_assertions, feature = "test-hooks"))]
    if crate::window::test_copy() {
        crate::test_hooks::tray_shown(window);
        return;
    }
    let app = window.app_handle().clone();
    crate::tray_window::bring_forward(window, move || {
        popover(&app).shown(generation, Instant::now());
    });
}

fn schedule_focus_recheck(app: AppHandle, generation: u64) {
    std::thread::spawn(move || {
        std::thread::sleep(FOCUS_SETTLE);
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            if !popover(&handle).still_shown(generation) {
                return;
            }
            if let Some(w) = handle.get_webview_window(LABEL)
                && !w.is_focused().unwrap_or(false)
            {
                dismiss(&handle);
            }
        });
    });
}

/// The window hides as it loses focus (a click elsewhere, the icon's
/// included) and when asked to close (⌘W); it is kept for the next open.
pub fn on_window_event(window: &Window, event: &WindowEvent) {
    let app = window.app_handle();
    match event {
        WindowEvent::Focused(false) => {
            let blur = popover(app).blur(Instant::now());
            match blur {
                Blur::Ignore => {}
                Blur::Hide => dismiss(app),
                Blur::Recheck(generation) => schedule_focus_recheck(app.clone(), generation),
            }
        }
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            dismiss(app);
        }
        WindowEvent::Destroyed => {
            if app.get_webview_window(LABEL).is_none() {
                crate::tray_window::forget(app, LABEL);
                popover(app).forget();
            }
        }
        _ => {}
    }
}

/// The page's height, said whenever it changes, shown or hidden: the window
/// takes it (within bounds) with its top edge kept, and shows if it was
/// waiting for it.
#[tauri::command]
pub fn tray_fit(window: WebviewWindow, height: u32) {
    let height = height.clamp(MIN_HEIGHT, MAX_HEIGHT);
    let fit = popover(window.app_handle()).fit(height);
    if fit.resize {
        crate::tray_window::set_height(&window, WIDTH, f64::from(height));
    }
    if let Some(generation) = fit.show {
        show(&window, generation);
    }
}

fn main_window(app: &AppHandle) -> Option<WebviewWindow> {
    hide(app);
    let main = app.get_webview_window(crate::window::MAIN)?;
    let _ = main.unminimize();
    let _ = main.show();
    let _ = main.set_focus();
    Some(main)
}

/// Esc in the window: it hides as a click elsewhere hides it.
#[tauri::command]
pub fn tray_close(app: AppHandle) {
    dismiss(&app);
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

/// Whether a «Quit & stop machines» parallel VM shutdown is currently in flight.
#[must_use]
pub fn is_stopping_all(app: &AppHandle) -> bool {
    app.state::<crate::Shared>()
        .inner()
        .tray
        .stopping_all
        .load(Ordering::Acquire)
}

/// Approves exit and quits cleanly: closes open browsers, optionally stops all
/// running local virtual machines in parallel, and exits the app.
pub fn quit_now(app: AppHandle, stop_machines: bool) {
    crate::quit_guard::approve();
    if is_stopping_all(&app) {
        return;
    }
    if stop_machines {
        quit_stopping_machines(app);
        return;
    }
    if !crate::browser_window::hold_exit(&app) {
        app.exit(0);
    }
}

/// «Quit» (machines keep running) or «Quit & stop machines» (stops running local
/// virtual machines cleanly before quitting; remote server machines stay up).
#[tauri::command]
pub fn tray_quit(app: AppHandle, stop_machines: Option<bool>) {
    quit_now(app, stop_machines.unwrap_or(false));
}

fn quit_stopping_machines(app: AppHandle) {
    if app
        .state::<crate::Shared>()
        .inner()
        .tray
        .stopping_all
        .swap(true, Ordering::AcqRel)
    {
        return;
    }
    hide(&app);
    crate::quit_guard::stop_local_machines_and_exit(app);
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
