//! Thin Windows Tauri 2 desktop shell (`anclav-desktop.exe`).

pub mod browser_transfer;
pub mod commands;
pub mod dpapi;
pub mod engine;
pub mod external_apps;
pub mod host_actions;
pub mod host_probe;
pub mod mcp_clients;
pub mod os_ops;
pub mod port_ops;
pub mod project_ops;
pub mod pty;
pub mod pty_io;
pub mod quit_guard;
pub mod ssh_config;
pub mod win32_clipboard;
pub mod win32_ffi;
pub mod win32_fs;
pub mod win_doctor;

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use anclav_win_host::{ProjectWatcher, WinShellState, WslReadiness};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::webview::{NewWindowResponse, PageLoadEvent};
use tauri::window::Color;
use tauri::{
    AppHandle, Emitter, Manager, RunEvent, Theme, Url, WebviewUrl, WebviewWindowBuilder,
    WindowEvent,
};

pub use crate::win_app::engine::bootstrap_engine;
pub use crate::win_app::port_ops::ForwardRegistry;
use crate::win_app::pty::WinTerminals;

pub const MAIN_WINDOW: &str = "main";
pub const WIN_ENGINE_STATUS_EVENT: &str = "win-engine-status";

const WINDOW_BG_DARK: Color = Color(20, 20, 20, 255);

#[cfg(target_os = "windows")]
pub(crate) const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Full Windows Tauri managed state.
#[derive(Debug)]
pub struct WinAppState {
    pub shell: WinShellState,
    pub watcher: Mutex<Option<Arc<ProjectWatcher>>>,
    pub terminals: Arc<WinTerminals>,
    pub daemon_child: Mutex<Option<tokio::process::Child>>,
    pub vault_ready_mutex: Mutex<Option<win32_fs::VaultReadyMutex>>,
    pub forwards: Mutex<ForwardRegistry>,
    pub bootstrap_lock: tokio::sync::Mutex<()>,
    /// Serializes daemon lifecycle commits/teardowns (epoch + client + watcher + child + readiness).
    /// NEVER held across `.await`; strictly outer to `watcher`/`vault_ready_mutex`/`shell`/`forwards`/`daemon_child`.
    pub(crate) lifecycle_lock: Mutex<()>,
    /// Serializes `WIN_ENGINE_STATUS_EVENT` reads + emissions (lock order: `status_emit_lock` -> `shell.readiness`).
    /// NEVER held across `.await` or while holding `lifecycle_lock`.
    pub(crate) status_emit_lock: Mutex<()>,
    pub quit_approved: AtomicBool,
    pub app_exiting: AtomicBool,
    pub tray_ready: AtomicBool,
    pub daemon_epoch: Arc<AtomicU64>,
    pub(crate) ssh_sync_epoch: Arc<AtomicU64>,
    pub(crate) stopping_for_quit: AtomicBool,
    pub main_loaded: AtomicBool,
    pub last_unacked_quit: Mutex<Option<Instant>>,
}

impl Default for WinAppState {
    fn default() -> Self {
        Self {
            shell: WinShellState::new(WslReadiness::Checking),
            watcher: Mutex::new(None),
            terminals: Arc::new(WinTerminals::default()),
            daemon_child: Mutex::new(None),
            vault_ready_mutex: Mutex::new(None),
            forwards: Mutex::new(ForwardRegistry::default()),
            bootstrap_lock: tokio::sync::Mutex::new(()),
            lifecycle_lock: Mutex::new(()),
            status_emit_lock: Mutex::new(()),
            quit_approved: AtomicBool::new(false),
            app_exiting: AtomicBool::new(false),
            tray_ready: AtomicBool::new(false),
            daemon_epoch: Arc::new(AtomicU64::new(0)),
            ssh_sync_epoch: Arc::new(AtomicU64::new(0)),
            stopping_for_quit: AtomicBool::new(false),
            main_loaded: AtomicBool::new(false),
            last_unacked_quit: Mutex::new(None),
        }
    }
}

impl WinAppState {
    /// Clones the active `ProjectWatcher` handle and immediately releases the mutex.
    pub(crate) fn watcher(&self) -> Option<Arc<ProjectWatcher>> {
        self.watcher.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Advances and returns the monotonic daemon lifecycle epoch.
    pub fn bump_daemon_epoch(&self) -> u64 {
        self.daemon_epoch.fetch_add(1, Ordering::AcqRel).wrapping_add(1)
    }

    /// Acquires `lifecycle_lock` and advances the daemon lifecycle epoch so no
    /// concurrent epoch-checked teardown or reconnect can race with this invalidation.
    pub(crate) fn invalidate_daemon_epoch(&self) -> u64 {
        let _life = self.lifecycle_lock.lock().unwrap_or_else(PoisonError::into_inner);
        self.bump_daemon_epoch()
    }

    /// Advances and returns the monotonic Windows SSH sync epoch.
    pub(crate) fn bump_ssh_sync_epoch(&self) -> u64 {
        self.ssh_sync_epoch.fetch_add(1, Ordering::AcqRel).wrapping_add(1)
    }

    /// Offloads a potentially blocking `ProjectWatcher` drop onto Tokio's blocking pool.
    pub(crate) fn drop_watcher_async(old: Option<Arc<ProjectWatcher>>) {
        if let Some(old) = old {
            drop(tokio::task::spawn_blocking(move || drop(old)));
        }
    }

    /// Clears watcher, vault-ready mutex, bridge client/views, loopback forwards, and
    /// daemon child while the caller holds `self.lifecycle_lock`.
    /// Returns any prior watcher and child so callers can drop/wait outside the lock.
    pub(crate) fn teardown_daemon_locked(&self) -> (Option<Arc<ProjectWatcher>>, Option<tokio::process::Child>) {
        let old_watcher = self.watcher.lock().unwrap_or_else(PoisonError::into_inner).take();
        *self.vault_ready_mutex.lock().unwrap_or_else(PoisonError::into_inner) = None;
        self.shell.clear_client();
        self.close_all_forwards();
        let child = self.daemon_child.lock().unwrap_or_else(PoisonError::into_inner).take();
        (old_watcher, child)
    }

    /// Invalidates the active daemon epoch (suppressing auto-reconnect) and tears down
    /// the watcher, loopback forwards, bridge client, and daemon child synchronously.
    pub fn stop_daemon(&self) {
        let (old_watcher, child) = {
            let _life = self.lifecycle_lock.lock().unwrap_or_else(PoisonError::into_inner);
            self.bump_daemon_epoch();
            self.teardown_daemon_locked()
        };
        drop(child);
        drop(old_watcher);
    }

    /// Drops a detached `ProjectWatcher` off the Tokio worker and waits up to 250ms for
    /// `anclav-daemon` to zeroize RAM and unlink `vault-key.sock` before force-killing.
    pub(crate) async fn finish_graceful_teardown(
        old_watcher: Option<Arc<ProjectWatcher>>,
        child: Option<tokio::process::Child>,
    ) {
        if let Some(old) = old_watcher {
            let _ = tokio::task::spawn_blocking(move || drop(old)).await;
        }
        if let Some(mut child) = child
            && tokio::time::timeout(Duration::from_millis(250), child.wait()).await.is_err()
        {
            let _ = child.kill().await;
            let _ = child.wait().await;
        }
    }

    /// Returns `true` when the app is exiting or `expected_epoch` no longer matches `daemon_epoch`.
    pub(crate) fn is_bootstrap_stale(&self, expected_epoch: u64) -> bool {
        self.app_exiting.load(Ordering::Acquire)
            || self.daemon_epoch.load(Ordering::Acquire) != expected_epoch
    }

    /// Gracefully stops the daemon and optionally commits `next_readiness` atomically
    /// under `lifecycle_lock` before finishing teardown outside the lock.
    pub(crate) async fn stop_daemon_graceful_with_readiness(&self, next_readiness: Option<WslReadiness>) {
        let (old_watcher, child) = {
            let _life = self.lifecycle_lock.lock().unwrap_or_else(PoisonError::into_inner);
            self.bump_daemon_epoch();
            let torn = self.teardown_daemon_locked();
            if let Some(next) = next_readiness { self.shell.set_readiness(next); }
            torn
        };
        Self::finish_graceful_teardown(old_watcher, child).await;
    }

    /// Gracefully stops any live daemon and commits `next_readiness` under `lifecycle_lock`
    /// only if not exiting and `expected_epoch` still matches `daemon_epoch`.
    /// Only bumps `daemon_epoch` when a live daemon (`client` or `daemon_child`) is torn down.
    pub(crate) async fn stop_daemon_graceful_if_current(
        &self, expected_epoch: u64, next_readiness: Option<WslReadiness>,
    ) -> bool {
        let (old_watcher, child) = {
            let _life = self.lifecycle_lock.lock().unwrap_or_else(PoisonError::into_inner);
            if self.is_bootstrap_stale(expected_epoch) { return false; }
            let live = self.shell.client().is_some()
                || self.daemon_child.lock().unwrap_or_else(PoisonError::into_inner).is_some();
            let torn = if live { self.bump_daemon_epoch(); self.teardown_daemon_locked() } else { (None, None) };
            if let Some(next) = next_readiness { self.shell.set_readiness(next); }
            torn
        };
        Self::finish_graceful_teardown(old_watcher, child).await;
        true
    }

    /// Gracefully stops the daemon: invalidates the epoch, closes watcher/forwards/views,
    /// drops `BridgeClient` to send stdin EOF, and finishes teardown outside `lifecycle_lock`.
    pub async fn stop_daemon_graceful(&self) {
        self.stop_daemon_graceful_with_readiness(None).await;
    }
}

/// Only the app's own bundled `WebView2` origin (or Vite dev server in debug builds)
/// may navigate inside the shell; all external URLs are blocked.
pub(crate) fn is_allowed_navigation(url: &Url) -> bool {
    match url.scheme() {
        "tauri" => url.host_str() == Some("localhost"),
        "http" | "https" if url.host_str() == Some("tauri.localhost") => true,
        "http" if cfg!(debug_assertions) => {
            url.host_str() == Some("localhost") && url.port() == Some(5173)
        }
        _ => false,
    }
}

/// Entry point for `anclav-desktop.exe` on Windows.
pub fn run() -> tauri::Result<()> {
    let app = tauri::Builder::default()
        .manage(WinAppState::default())
        .setup(setup_windows_app)
        .on_window_event(on_window_event)
        .invoke_handler(commands::handler())
        .build(tauri::generate_context!())?;

    app.run(|app, event| match event {
        RunEvent::ExitRequested { code: None, api, .. } => {
            let state = app.state::<WinAppState>();
            if !state.quit_approved.load(Ordering::Acquire) {
                if state.stopping_for_quit.load(Ordering::Acquire) {
                    api.prevent_exit();
                } else if state.main_loaded.load(Ordering::Acquire)
                    && app.get_webview_window(MAIN_WINDOW).is_some()
                {
                    api.prevent_exit();
                    quit_guard::request_quit(app);
                }
            }
        }
        RunEvent::Exit => {
            let state = app.state::<WinAppState>();
            state.app_exiting.store(true, Ordering::Release);
            win32_clipboard::clear_ephemeral_now();
            win32_clipboard::clear_tmp_paste_dir();
            state.shell.close_all_views();
            state.terminals.close_all_blocking();
            state.close_all_forwards();
            state.stop_daemon();
        }
        _ => {}
    });
    Ok(())
}

fn setup_windows_app(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    // Clear stale tmp-paste screenshots on startup; `vault.locked` clears only after daemon unlock.
    win32_clipboard::clear_tmp_paste_dir();

    let win = WebviewWindowBuilder::new(app, MAIN_WINDOW, WebviewUrl::App("index.html".into()))
        .title("anclav")
        .decorations(false)
        .inner_size(1240.0, 820.0)
        .min_inner_size(960.0, 620.0)
        .center()
        .theme(Some(Theme::Dark))
        .background_color(WINDOW_BG_DARK)
        .on_navigation(is_allowed_navigation)
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .on_page_load(|window, payload| {
            if window.label() != MAIN_WINDOW { return; }
            let state = window.state::<WinAppState>();
            match payload.event() {
                PageLoadEvent::Started => {
                    state.main_loaded.store(false, Ordering::Release);
                    *state.last_unacked_quit.lock().unwrap_or_else(PoisonError::into_inner) = None;
                    state.shell.close_all_views();
                    state.terminals.close_all();
                    let handle = window.app_handle().clone();
                    tauri::async_runtime::spawn(async move {
                        let _ = handle.state::<WinAppState>().shell
                            .internal_daemon_call("__win_main_reloaded".into(), serde_json::json!({})).await;
                    });
                }
                PageLoadEvent::Finished => state.main_loaded.store(true, Ordering::Release),
            }
        })
        .build()?;
    if let Ok(hwnd) = win.hwnd() {
        win32_ffi::apply_dark_window_frame(hwnd.0.expose_provenance().cast_signed());
    }

    let tray_ok = build_tray(app.handle()).is_ok();
    app.state::<WinAppState>().tray_ready.store(tray_ok, Ordering::Release);

    let handle = app.handle().clone();
    tauri::async_runtime::spawn(async move {
        let _ = bootstrap_engine(&handle).await;
    });
    Ok(())
}

fn on_window_event(window: &tauri::Window, event: &WindowEvent) {
    if window.label() != MAIN_WINDOW { return; }
    if let WindowEvent::CloseRequested { api, .. } = event {
        let state = window.state::<WinAppState>();
        if !state.quit_approved.load(Ordering::Acquire) {
            api.prevent_close();
            if state.tray_ready.load(Ordering::Acquire) {
                hide_main(window.app_handle());
            } else {
                quit_guard::request_quit(window.app_handle());
            }
        }
    }
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open anclav", true, None::<&str>)?;
    let hide = MenuItem::with_id(app, "hide", "Minimize to tray", true, None::<&str>)?;
    let settings = MenuItem::with_id(app, "settings", "Settings", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &hide, &settings, &quit])?;

    let mut builder = TrayIconBuilder::with_id("anclav")
        .menu(&menu)
        .tooltip("anclav")
        .on_menu_event(|app, ev| match ev.id().as_ref() {
            "open" => focus_main(app),
            "hide" => hide_main(app),
            "settings" => {
                focus_main(app);
                let _ = app.emit("open-settings", ());
            }
            "quit" => quit_guard::request_quit(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, ev| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = ev {
                focus_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    let _ = builder.build(app)?;
    Ok(())
}

pub fn focus_main(app: &AppHandle) {
    if let Some(win) = app.get_webview_window(MAIN_WINDOW) {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
    }
}

pub fn hide_main(app: &AppHandle) {
    if let Some(win) = app.get_webview_window(MAIN_WINDOW) {
        let _ = win.hide();
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn navigation_guard_allows_only_bundled_app_origin() {
        let u = |s: &str| Url::parse(s).expect("url");
        assert!(is_allowed_navigation(&u("http://tauri.localhost/index.html")));
        assert!(is_allowed_navigation(&u("https://tauri.localhost/index.html")));
        assert!(is_allowed_navigation(&u("tauri://localhost/index.html")));
        for blocked in [
            "https://example.com/",
            "http://tauri.localhost.evil.com/",
            "http://127.0.0.1:8080/",
            "file:///C:/Windows/win.ini",
            "javascript:alert(1)",
        ] {
            assert!(!is_allowed_navigation(&u(blocked)), "{blocked}");
        }
    }
}
