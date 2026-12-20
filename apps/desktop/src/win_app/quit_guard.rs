//! Windows app quit confirmation guard (`ExitRequested` and tray Quit; window close
//! minimizes to the system tray instead of exiting).
//!
//! Inspects active local/remote profiles and open browser views before exiting so
//! running local WSL2 machines are never killed silently; falls back to an immediate
//! clean exit on a second unacknowledged quit within 3 seconds or before `main` loads.

use std::sync::PoisonError;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager};

use crate::win_app::project_ops::stop_running_local_profiles;
use crate::win_app::{MAIN_WINDOW, WinAppState, focus_main, win32_clipboard};

pub const QUIT_REQUESTED_EVENT: &str = "quit-requested";

const REPEAT_QUIT_FALLBACK: Duration = Duration::from_secs(3);
const QUIT_INFO_TIMEOUT: Duration = Duration::from_secs(2);

/// Context emitted with `quit-requested` for `web/src/app/QuitGuard.tsx`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuitRequestInfo {
    pub running_local: usize,
    pub running_remote: usize,
    pub open_browsers: usize,
}

fn should_fallback_on_repeat(last_prompt: &mut Option<Instant>, now: Instant) -> bool {
    if let Some(prev) = *last_prompt
        && now.saturating_duration_since(prev) <= REPEAT_QUIT_FALLBACK
    {
        *last_prompt = None;
        return true;
    }
    *last_prompt = Some(now);
    false
}

/// Guards window close, OS exit, and tray quit requests.
pub(crate) fn request_quit(app: &AppHandle) {
    let state = app.state::<WinAppState>();
    if state.stopping_for_quit.load(Ordering::Acquire) {
        return;
    }
    if state.quit_approved.load(Ordering::Acquire)
        || !state.main_loaded.load(Ordering::Acquire)
        || app.get_webview_window(MAIN_WINDOW).is_none()
    {
        approve_and_exit_now(app);
        return;
    }
    let repeat_fallback = {
        let mut last = state
            .last_unacked_quit
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        should_fallback_on_repeat(&mut last, Instant::now())
    };
    if repeat_fallback {
        approve_and_exit_now(app);
        return;
    }

    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        let info = collect_quit_info(&handle).await;
        if info.running_local == 0 && info.running_remote == 0 && info.open_browsers == 0 {
            finish_app_quit(&handle, &handle.state::<WinAppState>(), false).await;
            return;
        }
        if handle.state::<WinAppState>().stopping_for_quit.load(Ordering::Acquire) {
            return;
        }
        focus_main(&handle);
        let _ = handle.emit_to(MAIN_WINDOW, QUIT_REQUESTED_EVENT, info);
    });
}

async fn collect_quit_info(app: &AppHandle) -> QuitRequestInfo {
    let state = app.state::<WinAppState>();
    let open_browsers = state.shell.open_view_count();
    let Some(client) = state.shell.client() else {
        return QuitRequestInfo {
            open_browsers,
            ..QuitRequestInfo::default()
        };
    };
    let Ok(Ok(Value::Array(profiles))) = tokio::time::timeout(
        QUIT_INFO_TIMEOUT,
        client.call("list_profiles", json!({}), vec![]),
    )
    .await
    else {
        return QuitRequestInfo {
            open_browsers,
            ..QuitRequestInfo::default()
        };
    };

    let mut running_local = 0usize;
    let mut running_remote = 0usize;
    for p in profiles {
        if matches!(p["state"].as_str(), Some("running" | "starting")) {
            if p["location"].as_str() == Some("local") {
                running_local += 1;
            } else {
                running_remote += 1;
            }
        }
    }
    QuitRequestInfo {
        running_local,
        running_remote,
        open_browsers,
    }
}

fn clear_unacked_quit(last_prompt: &mut Option<Instant>) {
    *last_prompt = None;
}

/// Clears the repeat-quit fallback timer when the user cancels the quit modal
/// (Cancel / Esc) so a subsequent quit within 3 seconds still prompts cleanly.
pub fn cancel_quit(app: &AppHandle) {
    let state = app.state::<WinAppState>();
    let mut last = state
        .last_unacked_quit
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    clear_unacked_quit(&mut last);
}

fn approve_and_exit_now(app: &AppHandle) {
    let state = app.state::<WinAppState>();
    state.quit_approved.store(true, Ordering::Release);
    state.app_exiting.store(true, Ordering::Release);
    state.invalidate_daemon_epoch();
    app.exit(0);
}

/// Completes a user-confirmed quit, optionally stopping running local WSL2 machines first.
pub(crate) async fn finish_app_quit(app: &AppHandle, state: &WinAppState, stop_machines: bool) {
    if state.stopping_for_quit.swap(true, Ordering::AcqRel) {
        return;
    }
    state.app_exiting.store(true, Ordering::Release);
    state.invalidate_daemon_epoch();
    let _ = tokio::task::spawn_blocking(win32_clipboard::clear_ephemeral_now).await;
    if stop_machines {
        stop_running_local_profiles(state).await;
    }
    state.terminals.close_all();
    state.stop_daemon_graceful().await;
    state.quit_approved.store(true, Ordering::Release);
    app.exit(0);
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn quit_request_info_serializes_with_camel_case_fields() {
        let val = serde_json::to_value(QuitRequestInfo {
            running_local: 2,
            running_remote: 1,
            open_browsers: 3,
        })
        .expect("serialize");
        assert_eq!(val["runningLocal"], 2);
        assert_eq!(val["runningRemote"], 1);
        assert_eq!(val["openBrowsers"], 3);
    }

    #[test]
    fn repeat_quit_within_window_triggers_fallback() {
        let mut last = None;
        let t0 = Instant::now();
        assert!(!should_fallback_on_repeat(&mut last, t0));
        assert!(should_fallback_on_repeat(&mut last, t0 + Duration::from_secs(2)));
        assert!(last.is_none());
        assert!(!should_fallback_on_repeat(&mut last, t0 + Duration::from_secs(6)));
    }

    #[test]
    fn cancel_quit_clears_unacked_timer_preventing_force_exit() {
        let mut last = None;
        let t0 = Instant::now();
        assert!(!should_fallback_on_repeat(&mut last, t0));
        clear_unacked_quit(&mut last);
        assert!(!should_fallback_on_repeat(&mut last, t0 + Duration::from_secs(1)));
    }
}
