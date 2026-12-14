//! The menu bar window's frame. On macOS it is a titled window whose title
//! bar is out of sight and whose buttons are hidden: the system then gives
//! it a menu's rounded corners, edge and shadow, which a borderless window
//! lacks. It is made key and main before the app comes forward, so that only
//! it comes forward, not the main window behind other apps.

use tauri::{AppHandle, WebviewWindow, WebviewWindowBuilder, Wry};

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
pub fn bring_forward(window: &WebviewWindow) {
    use objc2::MainThreadMarker;
    use objc2::rc::Retained;
    use objc2_app_kit::{NSApplication, NSWindowButton};

    let target = window.clone();
    let _ = window.run_on_main_thread(move || {
        if let (Some(main), Ok(ns_window)) = (MainThreadMarker::new(), target.ns_window()) {
            // Found among the app's windows by its address: no `unsafe` cast.
            let windows = NSApplication::sharedApplication(main).windows();
            if let Some(w) = windows
                .iter()
                .find(|w| Retained::as_ptr(w).addr() == ns_window.addr())
            {
                for b in [
                    NSWindowButton::CloseButton,
                    NSWindowButton::MiniaturizeButton,
                    NSWindowButton::ZoomButton,
                ] {
                    if let Some(button) = w.standardWindowButton(b) {
                        button.setHidden(true);
                    }
                }
                w.makeKeyAndOrderFront(None);
                w.makeMainWindow();
            }
        }
        let _ = target.set_focus();
    });
}

#[cfg(not(target_os = "macos"))]
pub fn bring_forward(window: &WebviewWindow) {
    let _ = window.show();
    let _ = window.set_focus();
}
