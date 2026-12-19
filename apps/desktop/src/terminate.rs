//! SIGTERM (a logout, a restart of the computer, `kill`) quits the way the
//! person does: the browsers still open close in their machines first, then the
//! app exits. Without this the system's default ended the app at once and left
//! them running.

use tauri::AppHandle;
use tokio::signal::unix::{SignalKind, signal};

use crate::browser_window;

/// Hears SIGTERM on Tauri's runtime for as long as the app runs.
pub fn quit_on_terminate(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let Ok(mut term) = signal(SignalKind::terminate()) else {
            return;
        };
        if term.recv().await.is_some() {
            crate::quit_guard::approve();
            if !browser_window::hold_exit(&app) {
                app.exit(0);
            }
        }
    });
}
