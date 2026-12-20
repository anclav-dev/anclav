//! App quit confirmation guard: intercepts ⌘Q, menu Quit, main-window close,
//! and OS exit requests so running local machines and open sessions are never
//! killed unexpectedly. Quitting from the tray menu, confirming in the modal,
//! or receiving `SIGTERM` approves the exit cleanly.

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use anclav_app::{MachineRuntime, RuntimeStatus};
use serde::Serialize;
use tauri::{Emitter, Manager};
use crate::AppHandle;

use crate::Shared;

static APPROVED: AtomicBool = AtomicBool::new(false);
static MAIN_WEBVIEW_LOADED: AtomicBool = AtomicBool::new(false);
static LAST_UNACKED_QUIT: Mutex<Option<Instant>> = Mutex::new(None);

/// If a second `Cmd+Q` / quit request arrives within this window while the
/// previous prompt is still unacknowledged, fall back to clean exit so a
/// wedged or crashed frontend can never trap the app.
const REPEAT_QUIT_FALLBACK: Duration = Duration::from_secs(3);

/// Event emitted to the `main` window when the user asks to quit `anclav`.
pub const QUIT_REQUESTED_EVENT: &str = "quit-requested";

/// Context shown in the quit confirmation modal.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuitRequestInfo {
    pub running_local: usize,
    pub running_remote: usize,
    pub open_browsers: usize,
}

/// Whether an explicit quit has already been approved (modal confirm, tray quit, or `SIGTERM`).
#[must_use]
pub fn is_approved() -> bool {
    APPROVED.load(Ordering::Acquire)
}

/// Marks the process as approved to exit without re-prompting.
pub fn approve() {
    APPROVED.store(true, Ordering::Release);
    *LAST_UNACKED_QUIT.lock().unwrap_or_else(PoisonError::into_inner) = None;
}

/// Tracks whether the `main` webview has finished loading its page.
pub fn set_main_loaded(loaded: bool) {
    MAIN_WEBVIEW_LOADED.store(loaded, Ordering::Release);
    if !loaded {
        *LAST_UNACKED_QUIT.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }
}

/// Returns `true` after `main` emits `PageLoadEvent::Finished`.
#[must_use]
pub fn is_main_loaded() -> bool {
    MAIN_WEBVIEW_LOADED.load(Ordering::Acquire)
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

/// Brings the `main` window forward if it exists; returns `false` if it is gone.
pub fn focus_main(app: &AppHandle) -> bool {
    let Some(main) = app.get_webview_window(crate::window::MAIN) else {
        return false;
    };
    if !crate::window::test_copy() {
        let _ = main.unminimize();
        let _ = main.show();
        let _ = main.set_focus();
    }
    true
}

fn count_open_browsers<'a>(
    standalone: impl IntoIterator<Item = &'a str>,
    embedded: impl IntoIterator<Item = String>,
) -> usize {
    let mut ids: HashSet<String> = standalone.into_iter().map(str::to_owned).collect();
    ids.extend(embedded);
    ids.len()
}

fn collect_info(app: &AppHandle) -> QuitRequestInfo {
    let shared = app.state::<Shared>();
    let profiles = shared.core.profile_service().list().unwrap_or_default();
    let mut running_local = 0usize;
    let mut running_remote = 0usize;
    for profile in &profiles {
        let starting = shared.machines.doing(profile.id.as_str()) == Some(crate::views::Doing::Starting);
        let running = starting
            || matches!(
                shared.core.runtime.reported_status_for(profile),
                Ok(RuntimeStatus::Running { .. })
            );
        if running {
            if profile.location.is_local() {
                running_local += 1;
            } else {
                running_remote += 1;
            }
        }
    }
    let windows = app.webview_windows();
    let standalone = windows
        .keys()
        .filter_map(|label| crate::browser_window::profile_of(label));
    let open_browsers = count_open_browsers(standalone, shared.browsers.embedded_ids());
    QuitRequestInfo {
        running_local,
        running_remote,
        open_browsers,
    }
}

/// Requests user confirmation in the `main` window before quitting.
/// Falls back to an immediate clean quit if already approved, running as a
/// test copy, before `main` finishes loading, on a 2nd unacknowledged `Cmd+Q`
/// within 3s, or if `main` is gone. Never cuts short an in-flight
/// «Quit & stop machines» shutdown.
pub fn request_quit(app: &AppHandle) {
    if crate::tray::is_stopping_all(app) {
        return;
    }
    if crate::window::test_copy() || is_approved() || !is_main_loaded() || !focus_main(app) {
        crate::tray::quit_now(app.clone(), false);
        return;
    }
    let repeat_fallback = {
        let mut last = LAST_UNACKED_QUIT.lock().unwrap_or_else(PoisonError::into_inner);
        should_fallback_on_repeat(&mut last, Instant::now())
    };
    if repeat_fallback {
        crate::tray::quit_now(app.clone(), false);
        return;
    }
    let handle = app.clone();
    let _ = std::thread::Builder::new()
        .name("quit-guard".into())
        .spawn(move || {
            let info = collect_info(&handle);
            let _ = handle.emit_to(crate::window::MAIN, QUIT_REQUESTED_EVENT, info);
        });
}

/// Decision for `RunEvent::ExitRequested { code: None, .. }`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExitDisposition {
    PreventForStop,
    PromptUser,
    Proceed,
}

pub(crate) const fn exit_disposition(
    stopping_all: bool,
    skip_prompt: bool,
    has_main: bool,
) -> ExitDisposition {
    if stopping_all {
        ExitDisposition::PreventForStop
    } else if !skip_prompt && has_main {
        ExitDisposition::PromptUser
    } else {
        ExitDisposition::Proceed
    }
}

/// Confirms quitting `anclav` from the quit confirmation modal.
#[tauri::command]
pub fn confirm_app_quit(app: AppHandle, stop_machines: bool) {
    crate::tray::quit_now(app, stop_machines);
}

/// Cancels a pending quit modal so subsequent quit attempts never trigger the
/// rapid-repeat unresponsive-frontend fallback.
#[tauri::command]
pub fn cancel_app_quit() {
    let mut last = LAST_UNACKED_QUIT.lock().unwrap_or_else(PoisonError::into_inner);
    *last = None;
}

/// Closes open browser windows, stops all running/starting local virtual machines
/// in parallel, and exits the app cleanly.
pub(crate) fn stop_local_machines_and_exit(app: AppHandle) {
    crate::browser_window::begin_close_all(&app);
    let handle = app.clone();
    std::thread::spawn(move || {
        let shared = handle.state::<Shared>();
        let _ = shared
            .browsers
            .wait_all_closed_timeout(crate::browser_window::EXIT_CLOSE_TIMEOUT);
        let to_stop: Vec<_> = shared
            .core
            .profile_service()
            .list()
            .unwrap_or_default()
            .into_iter()
            .filter(|p| {
                p.location.is_local()
                    && (shared.machines.doing(p.id.as_str()) == Some(crate::views::Doing::Starting)
                        || matches!(
                            shared.core.runtime.status(&p.id),
                            Ok(RuntimeStatus::Running { .. })
                        ))
            })
            .map(|p| p.id)
            .collect();
        std::thread::scope(|s| {
            for id in &to_stop {
                let shared = &shared;
                s.spawn(move || {
                    let wait_until = Instant::now() + Duration::from_secs(10);
                    while shared.machines.doing(id.as_str()) == Some(crate::views::Doing::Starting)
                        && Instant::now() < wait_until
                    {
                        std::thread::sleep(Duration::from_millis(100));
                    }
                    let _ = shared.core.machines().stop(id);
                });
            }
        });
        handle.exit(0);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quit_request_info_serializes_with_camel_case_fields() {
        let info = QuitRequestInfo {
            running_local: 2,
            running_remote: 1,
            open_browsers: 3,
        };
        let value = serde_json::to_value(info).unwrap();
        assert_eq!(value["runningLocal"], 2);
        assert_eq!(value["runningRemote"], 1);
        assert_eq!(value["openBrowsers"], 3);
    }

    #[test]
    fn open_browser_count_deduplicates_standalone_and_embedded() {
        assert_eq!(
            count_open_browsers(["alpha", "beta"], vec!["beta".into(), "gamma".into()]),
            3
        );
        assert_eq!(count_open_browsers(std::iter::empty(), Vec::new()), 0);
    }

    #[test]
    fn stopping_all_prevents_premature_exit_even_after_approval() {
        assert_eq!(
            exit_disposition(true, true, true),
            ExitDisposition::PreventForStop
        );
        assert_eq!(
            exit_disposition(true, true, false),
            ExitDisposition::PreventForStop
        );
        assert_eq!(exit_disposition(false, false, true), ExitDisposition::PromptUser);
        assert_eq!(exit_disposition(false, true, true), ExitDisposition::Proceed);
    }

    #[test]
    fn repeat_quit_within_window_falls_back_to_immediate_exit() {
        let mut last = None;
        let t0 = Instant::now();
        assert!(!should_fallback_on_repeat(&mut last, t0));
        assert!(should_fallback_on_repeat(&mut last, t0 + Duration::from_secs(2)));
        assert!(last.is_none());
        assert!(!should_fallback_on_repeat(&mut last, t0 + Duration::from_secs(3)));
        assert!(!should_fallback_on_repeat(&mut last, t0 + Duration::from_secs(7)));
    }
}
