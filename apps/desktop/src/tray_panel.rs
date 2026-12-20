//! macOS: the menu bar window as a non-activating panel. Since macOS 10.14 an
//! ordinary window of an app with a Dock icon may not float over another
//! app's full-screen Space, whatever its collection behavior, and making it
//! key meant activating the app, which pulled the app's own Space forward. A
//! panel with `NonactivatingPanel` takes clicks and keys without activating
//! the app: it opens on whatever Space is shown, full-screen ones included,
//! and leaves the app in front where it was. Only the window's actions («Open
//! anclav», Settings, a profile) bring the app forward.
//!
//! The panel is the same Tauri window with its class changed to an `NSPanel`
//! subclass by `tauri-nspanel`, which holds the Objective-C runtime calls; the
//! change is made once, the panel is kept and ordered in and out, and the
//! class goes back to the window's own before Tauri destroys it.

use objc2::MainThreadMarker;
use objc2_app_kit::{
    NSPopUpMenuWindowLevel, NSWindowAnimationBehavior, NSWindowButton, NSWindowCollectionBehavior,
    NSWindowStyleMask,
};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use tauri::{LogicalSize, Manager};
use crate::{Webview, WebviewWindow};
use tauri_nspanel::{ManagerExt, WebviewWindowExt};

mod class {
    // Key (the page takes clicks and keys) on show, never main: the app's main
    // window stays the main one.
    tauri_nspanel::tauri_panel! {
        AnclavTrayPanel {
            config: {
                can_become_key_window: true,
                can_become_main_window: false,
                becomes_key_only_if_needed: false
            }
        }
    }
}

/// Runs `f` on the main thread: now if this is it, else next there, after
/// what was asked before.
fn on_main(window: &WebviewWindow, f: impl FnOnce(WebviewWindow) + Send + 'static) {
    if MainThreadMarker::new().is_some() {
        f(window.clone());
    } else {
        let target = window.clone();
        let _ = window.run_on_main_thread(move || f(target));
    }
}

/// Makes the new, still hidden window the panel: it activates nothing, joins
/// every Space and full-screen Space, sits at a menu's level, appears and
/// goes at once as a menu does (no window animation) and hides the title
/// bar's buttons (the title bar itself is out of sight, so the system still
/// draws a menu's rounded corners, edge and shadow).
pub fn prepare(window: &WebviewWindow) {
    let target = window.clone();
    let _ = window.run_on_main_thread(move || {
        let panel = match target.to_panel::<class::AnclavTrayPanel>() {
            Ok(panel) => panel,
            Err(e) => {
                eprintln!("anclav: the menu bar window did not become a panel: {e}");
                return;
            }
        };
        if let Err(e) = panel.add_style_mask(NSWindowStyleMask::NonactivatingPanel) {
            eprintln!("anclav: the menu bar window: {e}");
        }
        let w = panel.as_panel();
        for b in [
            NSWindowButton::CloseButton,
            NSWindowButton::MiniaturizeButton,
            NSWindowButton::ZoomButton,
        ] {
            if let Some(button) = w.standardWindowButton(b) {
                button.setHidden(true);
            }
        }
        // CanJoinAllSpaces excludes MoveToActiveSpace, and FullScreenAuxiliary
        // excludes FullScreenPrimary: the behavior is set whole.
        w.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::Transient
                | NSWindowCollectionBehavior::IgnoresCycle,
        );
        w.setLevel(NSPopUpMenuWindowLevel);
        w.setHidesOnDeactivate(false);
        w.setAnimationBehavior(NSWindowAnimationBehavior::None);
    });
}

/// Shows the panel on the Space in view and makes it key, its page the first
/// responder, without activating the app; then calls `on_shown` on the main
/// thread.
pub fn bring_forward(window: &WebviewWindow, on_shown: impl FnOnce() + Send + 'static) {
    on_main(window, move |target| {
        if let Ok(panel) = target.app_handle().get_webview_panel(target.label()) {
            panel.show_and_make_key();
        } else {
            // Not a panel (`prepare` failed): an ordinary window, which
            // activates the app.
            let _ = target.show();
            let _ = target.set_focus();
        }
        // The page's view, not the window: `WebviewWindow::set_focus` would
        // activate the app.
        let _ = AsRef::<Webview>::as_ref(&target).set_focus();
        on_shown();
    });
}

/// Gives the panel the page's height (points) with its top edge where it is,
/// in one frame change: shown, it grows or shrinks downwards without a jump.
pub fn set_height(window: &WebviewWindow, width: f64, height: f64) {
    on_main(window, move |target| {
        let Ok(panel) = target.app_handle().get_webview_panel(target.label()) else {
            let _ = target.set_size(LogicalSize::new(width, height));
            return;
        };
        let w = panel.as_panel();
        // AppKit's frames grow upwards from the bottom-left corner.
        let content = w.contentRectForFrameRect(w.frame());
        let top = content.origin.y + content.size.height;
        let next = NSRect::new(
            NSPoint::new(content.origin.x, top - height),
            NSSize::new(width, height),
        );
        w.setFrame_display(w.frameRectForContentRect(next), true);
    });
}

/// Orders the panel out; it stays made, with its page, for the next open.
pub fn hide(window: &WebviewWindow) {
    on_main(window, |target| {
        if let Ok(panel) = target.app_handle().get_webview_panel(target.label()) {
            panel.hide();
        } else {
            let _ = target.hide();
        }
    });
}

/// Gives the window its own class back and destroys it, on the main thread.
pub fn free(window: WebviewWindow) {
    on_main(&window, |w| {
        if let Ok(panel) = w.app_handle().get_webview_panel(w.label()) {
            let _ = panel.to_window();
        }
        let _ = w.destroy();
    });
}

/// Drops the panel's handle once its window is gone by another way (the app
/// quitting), so the window is not kept alive.
pub fn forget(app: &crate::AppHandle, label: &str) {
    drop(app.remove_webview_panel(label));
}
