//! A standalone browser window's initial sizing (ADR 0009, 0013): opens near
//! the profile's comfortable initial viewport or restores the person's last
//! saved window size, fitting inside the display while staying free to resize
//! edge-to-edge in any direction (live VNC session resizing fills the window).

use tauri::{AppHandle, LogicalSize, Manager, WebviewWindow, WebviewWindowBuilder, Wry};

/// A window's default width, in points, before the person resizes one.
const DEFAULT_WIDTH: f64 = 1280.0;
const MIN_WIDTH: f64 = 480.0;
const MIN_HEIGHT: f64 = 360.0;
/// Room left around a window as large as the display allows (its title bar
/// included), in points.
const MARGIN: f64 = 48.0;

/// A new standalone browser window, restoring `saved` when present or sizing
/// from `shown` on the main window's display. Returns the builder and the
/// window's initial content size.
pub fn shaped<'a>(
    app: &AppHandle,
    builder: WebviewWindowBuilder<'a, Wry, AppHandle>,
    shown: (u16, u16),
    saved: Option<(u32, u32)>,
) -> (WebviewWindowBuilder<'a, Wry, AppHandle>, LogicalSize<f64>) {
    let room = app
        .get_webview_window(crate::window::MAIN)
        .and_then(|main| room(&main));
    let size = initial_size(shown, saved, room);
    let builder = frame(builder)
        .inner_size(size.width, size.height)
        .min_inner_size(MIN_WIDTH, MIN_HEIGHT);
    (builder, size)
}

/// Restores a saved standalone window size (clamped to display `room` and min
/// bounds), or falls back to a comfortable initial size derived from `shown`.
fn initial_size(
    shown: (u16, u16),
    saved: Option<(u32, u32)>,
    room: Option<LogicalSize<f64>>,
) -> LogicalSize<f64> {
    if let Some((w, h)) = saved
        && w > 0
        && h > 0
    {
        let width = room
            .map_or(f64::from(w), |r| f64::from(w).min(r.width))
            .max(MIN_WIDTH);
        let height = room
            .map_or(f64::from(h), |r| f64::from(h).min(r.height))
            .max(MIN_HEIGHT);
        return LogicalSize::new(width, height);
    }
    fitted(shown, DEFAULT_WIDTH, room)
}

/// The initial size, in points, derived from `shown`'s aspect ratio at `width`,
/// bounded by the display's free area (`room`).
fn fitted(shown: (u16, u16), width: f64, room: Option<LogicalSize<f64>>) -> LogicalSize<f64> {
    let shape = f64::from(shown.1) / f64::from(shown.0);
    let width = room
        .map_or(width, |room| width.min(room.width).min(room.height / shape))
        .max(MIN_WIDTH);
    LogicalSize::new(width, (width * shape).max(MIN_HEIGHT))
}

/// The free area of the display `window` is on, in points, less a margin.
fn room(window: &WebviewWindow) -> Option<LogicalSize<f64>> {
    let monitor = window.current_monitor().ok()??;
    let area = monitor.work_area().size.to_logical::<f64>(monitor.scale_factor());
    Some(LogicalSize::new(area.width - MARGIN, area.height - MARGIN))
}

/// macOS: no system title bar over the page; the page's own compact 34 px bar is the
/// window's title bar (its name, the window controls), with the system's
/// buttons over its left end — one header, not two.
#[cfg(target_os = "macos")]
fn frame(builder: WebviewWindowBuilder<'_, Wry, AppHandle>) -> WebviewWindowBuilder<'_, Wry, AppHandle> {
    builder
        .title_bar_style(tauri::TitleBarStyle::Overlay)
        .hidden_title(true)
        .traffic_light_position(crate::window::TRAFFIC_LIGHTS_COMPACT)
}

#[cfg(not(target_os = "macos"))]
fn frame(builder: WebviewWindowBuilder<'_, Wry, AppHandle>) -> WebviewWindowBuilder<'_, Wry, AppHandle> {
    builder
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_starts_fitted_or_restores_saved_size_within_display_room() {
        let size = |s: LogicalSize<f64>| (s.width.round(), s.height.round());
        assert_eq!(size(fitted((1440, 900), 1280.0, None)), (1280.0, 800.0));
        assert_eq!(size(fitted((1920, 1080), 1280.0, None)), (1280.0, 720.0));
        let display = Some(LogicalSize::new(1600.0, 800.0));
        assert_eq!(size(fitted((1920, 1080), 2000.0, display)), (1422.0, 800.0));
        assert_eq!(size(fitted((1440, 900), 100.0, display)), (MIN_WIDTH, MIN_HEIGHT));
        assert_eq!(
            size(initial_size((1440, 900), Some((900, 750)), display)),
            (900.0, 750.0)
        );
        assert_eq!(
            size(initial_size((1440, 900), Some((2400, 1200)), display)),
            (1600.0, 800.0)
        );
    }
}
