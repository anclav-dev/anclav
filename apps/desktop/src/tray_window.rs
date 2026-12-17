//! The menu bar window's frame and place. On macOS it is a titled window whose
//! title bar is out of sight: the system then gives it a menu's rounded
//! corners, edge and shadow, which a borderless window lacks; it is shown as a
//! non-activating panel (`tray_panel.rs`), so it opens over any Space or
//! full-screen app without pulling the main window forward. Elsewhere it is a
//! plain undecorated window shown and hidden the same way.

use tauri::{
    AppHandle, LogicalPosition, Monitor, PhysicalPosition, Rect, WebviewWindow, WebviewWindowBuilder, Wry,
};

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

    /// Whether the point `at`, in points (global, top-down), is on this
    /// screen: its pixels are its points times its own scale.
    fn contains_points(self, at: LogicalPosition<f64>) -> bool {
        let left = f64::from(self.x) / self.scale;
        let top = f64::from(self.y) / self.scale;
        let right = left + f64::from(self.width) / self.scale;
        let bottom = top + f64::from(self.height) / self.scale;
        at.x >= left && at.x < right && at.y >= top && at.y < bottom
    }

    fn contains(self, pos: PhysicalPosition<f64>) -> bool {
        let left = f64::from(self.x);
        let top = f64::from(self.y);
        let right = left + f64::from(self.width);
        let bottom = top + f64::from(self.height);
        pos.x >= left && pos.x < right && pos.y >= top && pos.y < bottom
    }
}

/// Where the window's top-left corner goes, in points of the icon's screen.
/// tray-icon gives the icon's rect as points times that screen's scale, and
/// each screen's bounds are its points times its own scale, so with screens of
/// different scales the pixels alone can match the wrong one. The screen is
/// the one under the pointer (`cursor`, in points: the click was on the icon),
/// else the one whose pixels hold the icon's centre, else `fallback`. The place
/// is worked out in that screen's pixels and given back in points, so it does
/// not depend on the screen the hidden window was last on (tao turns pixels
/// into points with that screen's scale: a window last shown on a 2x laptop
/// would open at half the distance on a 1x display).
pub(crate) fn popover_corner(
    icon: Rect,
    width_logical: f64,
    monitors: &[MonitorBounds],
    cursor: Option<LogicalPosition<f64>>,
    fallback: Option<MonitorBounds>,
    default_scale: f64,
) -> LogicalPosition<f64> {
    let icon_center = |m: MonitorBounds| {
        let p = icon.position.to_physical::<f64>(m.scale);
        let s = icon.size.to_physical::<f64>(m.scale);
        PhysicalPosition::new(p.x + s.width / 2.0, p.y + s.height / 2.0)
    };
    let under_cursor = cursor.and_then(|c| monitors.iter().copied().find(|m| m.contains_points(c)));
    let screen = under_cursor
        .or_else(|| monitors.iter().copied().find(|m| m.contains(icon_center(*m))))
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
    PhysicalPosition::new(x, at.y + size.height + GAP * scale).to_logical(scale)
}

pub fn corner_for_icon(
    window: &WebviewWindow,
    icon: Rect,
    width_logical: f64,
) -> tauri::Result<LogicalPosition<f64>> {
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
    // tao gives the pointer as points times the main screen's scale.
    let cursor = window
        .primary_monitor()
        .ok()
        .flatten()
        .zip(window.cursor_position().ok())
        .map(|(main, at)| at.to_logical(main.scale_factor()));
    Ok(popover_corner(
        icon,
        width_logical,
        &monitors,
        cursor,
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
pub use crate::tray_panel::{bring_forward, forget, free, hide, prepare, set_height};

#[cfg(not(target_os = "macos"))]
pub fn prepare(_window: &WebviewWindow) {}

#[cfg(not(target_os = "macos"))]
pub fn bring_forward(window: &WebviewWindow, on_shown: impl FnOnce() + Send + 'static) {
    let _ = window.show();
    let _ = window.set_focus();
    on_shown();
}

#[cfg(not(target_os = "macos"))]
pub fn set_height(window: &WebviewWindow, width: f64, height: f64) {
    let _ = window.set_size(tauri::LogicalSize::new(width, height));
}

#[cfg(not(target_os = "macos"))]
pub fn hide(window: &WebviewWindow) {
    let _ = window.hide();
}

#[cfg(not(target_os = "macos"))]
pub fn free(window: WebviewWindow) {
    let _ = window.destroy();
}

#[cfg(not(target_os = "macos"))]
pub fn forget(_app: &AppHandle, _label: &str) {}
