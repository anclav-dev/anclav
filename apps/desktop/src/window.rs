//! The main window, and what every window of the app shares ([`guarded`]). On
//! macOS the main window has no title bar: the window buttons sit over the page in a 44 px header row of its
//! own (`web/src/styles/desktop.css`), and the page learns about full screen
//! from a `data-fullscreen` mark only the window can set. On Linux the window
//! keeps the system frame.

use anclav_store_fs::Layout;
use tauri::webview::{NewWindowResponse, PageLoadEvent};
use tauri::window::Color;
use tauri::{
    AppHandle, Manager, Theme, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder, Window, WindowEvent, Wry,
};

/// The main window's label; `capabilities/main.json` grants commands to it.
pub const MAIN: &str = "main";

const TITLE: &str = "anclav";
const WIDTH: f64 = 1100.0;
const HEIGHT: f64 = 720.0;
const MIN_WIDTH: f64 = 720.0;
const MIN_HEIGHT: f64 = 480.0;
/// The window's tone (`--app-chrome-background`), shown before the first frame.
const BACKGROUND: Color = Color(13, 13, 13, 255);
/// Whether this run is a test copy (`crate::test_hooks`); a release build never is.
#[cfg(any(debug_assertions, feature = "test-hooks"))]
pub fn test_copy() -> bool {
    crate::test_hooks::test_copy()
}

#[cfg(not(any(debug_assertions, feature = "test-hooks")))]
pub const fn test_copy() -> bool {
    false
}

/// Unminimizes, shows, and focuses the main window on the UI thread (no-op in test copies).
pub fn show_main(app: &AppHandle) {
    if test_copy() {
        return;
    }
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(main) = handle.get_webview_window(MAIN) {
            let _ = main.unminimize();
            let _ = main.show();
            let _ = main.set_focus();
        }
    });
}

/// Opens the main window over the UI (`index.html`, or the dev server under
/// `tauri dev`).
pub fn build_main(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    let builder = WebviewWindowBuilder::new(app, MAIN, WebviewUrl::App("index.html".into()))
        .title(TITLE)
        .inner_size(WIDTH, HEIGHT)
        .min_inner_size(MIN_WIDTH, MIN_HEIGHT)
        .on_page_load(|window, payload| {
            // The page keeps its terminals' screens (and their link to the
            // shells' output) in its memory: a page loaded anew (a reload)
            // has none, so the shells it showed end rather than run on unseen.
            if payload.event() == PageLoadEvent::Started {
                crate::terminal::page_loaded(&window);
                crate::processes::page_loaded(&window);
                crate::browser_window::close_embedded(window.app_handle());
            }
            // A reload in full screen sends no resize event: mark it now.
            if payload.event() == PageLoadEvent::Finished
                && let Ok(full) = window.is_fullscreen()
            {
                let _ = window.eval(fullscreen_js(full));
            }
            #[cfg(any(debug_assertions, feature = "test-hooks"))]
            if payload.event() == PageLoadEvent::Finished {
                crate::test_hooks::on_load(&window);
            }
        });
    let builder = guarded(app, builder);
    #[cfg(any(debug_assertions, feature = "test-hooks"))]
    let builder = crate::test_hooks::place(app, builder, HEIGHT);
    #[cfg(not(any(debug_assertions, feature = "test-hooks")))]
    let builder = builder.center();
    frame(builder).build()
}

/// What every window of the app is: one dark look, only the app's own page, no
/// window it opens itself, the app's own web data.
pub fn guarded<'a>(
    app: &AppHandle,
    builder: WebviewWindowBuilder<'a, Wry, AppHandle>,
) -> WebviewWindowBuilder<'a, Wry, AppHandle> {
    // One look, dark: the frame, native menus and controls are dark whatever
    // the system theme.
    let builder = builder
        .theme(Some(Theme::Dark))
        .background_color(BACKGROUND)
        .on_navigation(own_page)
        .on_new_window(|_, _| NewWindowResponse::Deny);
    #[cfg(target_os = "macos")]
    let builder = match web_store(&app.state::<crate::Shared>().core.layout) {
        Some(store) => builder.data_store_identifier(store),
        None => builder,
    };
    #[cfg(not(target_os = "macos"))]
    let builder = {
        let layout = &app.state::<crate::Shared>().core.layout;
        if layout.is_platform_default() {
            builder
        } else {
            builder.data_directory(layout.home().join("web-data"))
        }
    };
    builder
}

/// The page's web data (its storage: the sidebar's state and width) for a data
/// directory: the system's usual place for the platform's own, a place of its own
/// for any other, so a test copy shares nothing with the person's app. Named by
/// the directory's path (FNV-1a, two 64-bit halves). macOS 14 and later; macOS
/// 13 keeps one place for all.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn web_store(layout: &Layout) -> Option<[u8; 16]> {
    if layout.is_platform_default() {
        return None;
    }
    let path = layout
        .home()
        .canonicalize()
        .unwrap_or_else(|_| layout.home().to_owned());
    let bytes = path.as_os_str().as_encoded_bytes();
    let hash = |start: u64| {
        bytes
            .iter()
            .fold(start, |h, b| (h ^ u64::from(*b)).wrapping_mul(FNV_PRIME))
    };
    let mut id = [0u8; 16];
    id[..8].copy_from_slice(&hash(FNV_OFFSET).to_be_bytes());
    id[8..].copy_from_slice(&hash(FNV_OFFSET_SECOND).to_be_bytes());
    Some(id)
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
const FNV_PRIME: u64 = 0x0100_0000_01b3;
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
/// Another start for the second half, so the two halves differ.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
const FNV_OFFSET_SECOND: u64 = 0x8422_2325_cbf2_9ce4;

/// Only the app's own page loads in the window: a link the page follows or opens
/// in a new window never reaches the network from the computer (pages belong in
/// a profile's browser, ADR 0010).
fn own_page(url: &Url) -> bool {
    match url.scheme() {
        "tauri" => url.host_str() == Some("localhost"),
        // `tauri dev` serves the page from Vite on this computer.
        "http" if cfg!(debug_assertions) => url.host_str() == Some("localhost"),
        _ => false,
    }
}

/// Keeps the page's full-screen mark in step with the window; the browser and
/// terminal windows go with the main one. The main window or the tray coming
/// to the front asks the servers about their machines again.
pub fn on_window_event(window: &Window, event: &WindowEvent) {
    if let WindowEvent::Focused(true) = event
        && (window.label() == MAIN || window.label() == crate::tray::LABEL)
    {
        crate::server_poll::on_focus(window.app_handle());
    }
    if window.label() == crate::tray::LABEL {
        crate::tray::on_window_event(window, event);
        return;
    }
    if window.label() != MAIN {
        if !crate::terminal_window::on_window_event(window, event)
            && !crate::process_window::on_window_event(window, event)
        {
            crate::browser_window::on_window_event(window, event);
        }
        return;
    }
    if let WindowEvent::CloseRequested { api, .. } = event {
        if crate::tray::is_stopping_all(window.app_handle()) {
            api.prevent_close();
            return;
        }
        if !crate::quit_guard::is_approved() && !test_copy() {
            api.prevent_close();
            crate::quit_guard::request_quit(window.app_handle());
            return;
        }
    }
    if let WindowEvent::Destroyed = event {
        // The menu bar window is kept hidden between opens; with the main
        // window gone it goes too, so the app quits as it did.
        crate::tray::free(window.app_handle());
        crate::browser_window::end_all(window.app_handle());
        crate::browser_window::close_embedded(window.app_handle());
        crate::terminal_window::close_all(window.app_handle());
        crate::process_window::close_all(window.app_handle());
    }
    if let WindowEvent::Resized(_) = event
        && let (Ok(full), Some(webview)) = (
            window.is_fullscreen(),
            window.app_handle().get_webview_window(MAIN),
        )
    {
        let _ = webview.eval(fullscreen_js(full));
    }
}

/// The script that sets or clears the page's full-screen mark.
pub(crate) fn fullscreen_js(full: bool) -> &'static str {
    if full {
        "document.documentElement.setAttribute('data-fullscreen', '')"
    } else {
        "document.documentElement.removeAttribute('data-fullscreen')"
    }
}

/// macOS: the window buttons' offset from the window's top-left corner,
/// centred in a page's 44 px header row (the main window's header).
#[cfg(target_os = "macos")]
pub const TRAFFIC_LIGHTS: tauri::LogicalPosition<f64> = tauri::LogicalPosition::new(16.0, 22.0);
/// macOS: compact 34 px detached-window titlebar offset (`14 + 20 = 34 pt` on
/// macOS 14/15; matches macOS 26/27 native 16.25 pt button center within 1 pt).
#[cfg(target_os = "macos")]
pub const TRAFFIC_LIGHTS_COMPACT: tauri::LogicalPosition<f64> = tauri::LogicalPosition::new(14.0, 20.0);

/// macOS: no title bar and no title; the window buttons centred in the page's
/// 44 px header row.
#[cfg(target_os = "macos")]
fn frame(builder: WebviewWindowBuilder<'_, Wry, AppHandle>) -> WebviewWindowBuilder<'_, Wry, AppHandle> {
    builder
        .title_bar_style(tauri::TitleBarStyle::Overlay)
        .hidden_title(true)
        .traffic_light_position(TRAFFIC_LIGHTS)
}

/// Linux: the system's usual frame; the page adds no strip.
#[cfg(not(target_os = "macos"))]
fn frame(builder: WebviewWindowBuilder<'_, Wry, AppHandle>) -> WebviewWindowBuilder<'_, Wry, AppHandle> {
    builder
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_data_directory_has_web_data_of_its_own() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        let store = |dir: &tempfile::TempDir| web_store(&Layout::new(dir.path()));
        assert_eq!(store(&a), store(&a));
        assert_ne!(store(&a), store(&b));
        assert!(store(&a).is_some());
        assert_eq!(web_store(&Layout::platform_default()), None);
    }

    #[test]
    fn the_window_loads_only_the_apps_own_page() {
        let url = |s: &str| Url::parse(s).unwrap();
        assert!(own_page(&url("tauri://localhost/index.html")));
        for other in [
            "https://claude.ai/login",
            "http://example.com/",
            "file:///etc/passwd",
            "tauri://evil/",
        ] {
            assert!(!own_page(&url(other)), "{other}");
        }
    }

    #[test]
    fn fullscreen_mark_is_set_and_cleared() {
        assert!(fullscreen_js(true).contains("setAttribute('data-fullscreen'"));
        assert!(fullscreen_js(false).contains("removeAttribute('data-fullscreen')"));
    }
}
