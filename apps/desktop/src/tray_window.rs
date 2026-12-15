//! The menu bar window's frame. On macOS it is a titled window whose title
//! bar is out of sight and whose buttons are hidden: the system then gives
//! it a menu's rounded corners, edge and shadow, which a borderless window
//! lacks. It joins all Spaces and full-screen Spaces at pop-up menu level so
//! clicking the menu bar icon works from any Space or full-screen app without
//! pulling the main window forward.

use tauri::{AppHandle, Monitor, PhysicalPosition, Rect, WebviewWindow, WebviewWindowBuilder, Wry};

/// Between the menu bar and the window, and the window and the screen's edge.
const GAP: f64 = 6.0;

#[derive(Debug, Clone, Copy)]
pub(crate) struct MonitorBounds {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub scale: f64,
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

pub(crate) fn popover_corner(
    icon: Rect,
    width_logical: f64,
    monitors: &[MonitorBounds],
    fallback: Option<MonitorBounds>,
    default_scale: f64,
) -> PhysicalPosition<f64> {
    let icon_center = |m: MonitorBounds| {
        let p = icon.position.to_physical::<f64>(m.scale);
        let s = icon.size.to_physical::<f64>(m.scale);
        PhysicalPosition::new(p.x + s.width / 2.0, p.y + s.height / 2.0)
    };
    let screen = monitors
        .iter()
        .copied()
        .find(|m| m.contains(icon_center(*m)))
        .or(fallback);
    let scale = screen.map_or(default_scale, |m| m.scale);
    let at = icon.position.to_physical::<f64>(scale);
    let size = icon.size.to_physical::<f64>(scale);
    let width = width_logical * scale;
    let mut x = at.x + size.width / 2.0 - width / 2.0;
    if let Some(m) = screen {
        let left = f64::from(m.x) + GAP * scale;
        let right = f64::from(m.x) + f64::from(m.width) - width - GAP * scale;
        x = x.clamp(left, right.max(left));
    }
    PhysicalPosition::new(x, at.y + size.height + GAP * scale)
}

pub fn corner_for_icon(
    window: &WebviewWindow,
    icon: Rect,
    width_logical: f64,
) -> tauri::Result<PhysicalPosition<f64>> {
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
    Ok(popover_corner(
        icon,
        width_logical,
        &monitors,
        fallback,
        default_scale,
    ))
}

#[cfg(target_os = "macos")]
pub fn popover(
    builder: WebviewWindowBuilder<'_, Wry, AppHandle>,
) -> WebviewWindowBuilder<'_, Wry, AppHandle> {
    builder
        .title_bar_style(tauri::TitleBarStyle::Overlay)
        .hidden_title(true)
}

#[cfg(not(target_os = "macos"))]
pub fn popover(
    builder: WebviewWindowBuilder<'_, Wry, AppHandle>,
) -> WebviewWindowBuilder<'_, Wry, AppHandle> {
    builder.decorations(false)
}

#[cfg(target_os = "macos")]
fn configure_macos_popover(w: &objc2_app_kit::NSWindow) {
    use objc2_app_kit::{NSPopUpMenuWindowLevel, NSWindowButton, NSWindowCollectionBehavior};

    for b in [
        NSWindowButton::CloseButton,
        NSWindowButton::MiniaturizeButton,
        NSWindowButton::ZoomButton,
    ] {
        if let Some(button) = w.standardWindowButton(b) {
            button.setHidden(true);
        }
    }
    // Replace collection behavior cleanly (CanJoinAllSpaces/MoveToActiveSpace
    // and FullScreenPrimary/FullScreenAuxiliary are mutually exclusive).
    w.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::FullScreenAuxiliary
            | NSWindowCollectionBehavior::Transient
            | NSWindowCollectionBehavior::IgnoresCycle,
    );
    w.setLevel(NSPopUpMenuWindowLevel);
    w.setHidesOnDeactivate(false);
}

#[cfg(target_os = "macos")]
fn with_ns_window(window: &WebviewWindow, f: impl FnOnce(&objc2_app_kit::NSWindow)) {
    use objc2::MainThreadMarker;
    use objc2::rc::Retained;
    use objc2_app_kit::NSApplication;

    if let (Some(main), Ok(ns_window)) = (MainThreadMarker::new(), window.ns_window()) {
        // Found among the app's windows by its address: no `unsafe` cast.
        let windows = NSApplication::sharedApplication(main).windows();
        if let Some(w) = windows
            .iter()
            .find(|w| Retained::as_ptr(w).addr() == ns_window.addr())
        {
            f(&w);
        }
    }
}

/// Applies macOS popover Space/level flags right after creation (while hidden),
/// before the first `tray_fit` brings it forward.
#[cfg(target_os = "macos")]
pub fn prepare(window: &WebviewWindow) {
    let target = window.clone();
    let _ = window.run_on_main_thread(move || {
        with_ns_window(&target, configure_macos_popover);
    });
}

#[cfg(not(target_os = "macos"))]
pub fn prepare(_window: &WebviewWindow) {}

/// Shows the popover on the active Space and invokes `on_shown(was_active)` on
/// the main thread once it has been ordered front.
#[cfg(target_os = "macos")]
pub fn bring_forward(window: &WebviewWindow, on_shown: impl FnOnce(bool) + Send + 'static) {
    use objc2::MainThreadMarker;
    use objc2_app_kit::NSApplication;

    let target = window.clone();
    let _ = window.run_on_main_thread(move || {
        let was_active =
            MainThreadMarker::new().is_some_and(|m| NSApplication::sharedApplication(m).isActive());
        with_ns_window(&target, |w| {
            configure_macos_popover(w);
            w.orderFrontRegardless();
            w.makeKeyAndOrderFront(None);
        });
        let _ = target.set_focus();
        on_shown(was_active);
    });
}

#[cfg(not(target_os = "macos"))]
pub fn bring_forward(window: &WebviewWindow, on_shown: impl FnOnce(bool) + Send + 'static) {
    let _ = window.show();
    let _ = window.set_focus();
    on_shown(true);
}

/// Closes the popover; when `deactivate_app` is true on macOS, yields app
/// activation back before destroying the window so `AppKit` does not pull the
/// main window forward or switch Spaces.
#[cfg(target_os = "macos")]
pub fn dismiss(window: WebviewWindow, deactivate_app: bool) {
    use objc2::MainThreadMarker;
    use objc2_app_kit::NSApplication;

    let close = move |w: WebviewWindow| {
        if deactivate_app && let Some(main) = MainThreadMarker::new() {
            NSApplication::sharedApplication(main).deactivate();
        }
        let _ = w.destroy();
    };
    if MainThreadMarker::new().is_some() {
        close(window);
    } else {
        let target = window.clone();
        let _ = window.run_on_main_thread(move || close(target));
    }
}

#[cfg(not(target_os = "macos"))]
pub fn dismiss(window: WebviewWindow, _deactivate_app: bool) {
    let _ = window.destroy();
}
