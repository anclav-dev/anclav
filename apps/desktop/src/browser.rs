//! The profile's browser (ADR 0009, 0010) as its standalone window or embedded
//! work-area pane uses it: started through the same use case as `anclav browser`,
//! its screen streamed to the page as the terminal's output is (`bridge`): the
//! machine's `view.sock` to noVNC and back. A `browser-*` window acts strictly on
//! its own profile (ignoring/forbidding cross-profile arguments); the trusted `main`
//! window supplies an explicit `profile_id` for embedded tabs. Nothing listens anywhere.

use std::net::Shutdown;
use std::os::unix::net::UnixStream;

use anclav_app::{BrowserStatus, MachineRuntime, RuntimeStatus};
use anclav_domain::{BrowserChange, BrowserPage};
use anclav_vmm_client::agent_browser::{AgentBrowserStatus, pause_agent, read_state, resume_agent};
use serde::Serialize;
use tauri::ipc::{Channel, InvokeBody, Request};
use tauri::{AppHandle, Manager, WebviewWindow};

#[path = "browser_remote.rs"]
mod remote;
#[path = "browser_views.rs"]
mod views;

pub use self::views::{BrowserCap, BrowserState, BrowserView, ShownWindow, ViewEvent};

use crate::Shared;
use crate::bridge::{self, Input, WhenFull};
use crate::browser_window;
use crate::clipboard;
use crate::error::{Code, CommandError, CommandResult};
use crate::off_main;
use crate::views::profile_id as parse_profile_id;

const READ_CHUNK: usize = 64 * 1024;
/// `view_write`'s headers (its body is the bytes): the view, and the profile
/// the main window names.
const VIEW_HEADER: &str = "anclav-view";
const PROFILE_HEADER: &str = "anclav-profile";

/// Resolves which profile a browser command acts on and whether the caller is
/// the trusted `main` window.
///
/// Security invariant: a `browser-*` window ALWAYS derives its profile strictly
/// from its window label and forbids any mismatched `requested` argument. Only
/// the `main` window may supply an explicit `profile_id`.
pub(crate) fn resolve_profile(window_label: &str, requested: Option<&str>) -> CommandResult<(String, bool)> {
    if let Some(own) = browser_window::profile_of(window_label) {
        if let Some(req) = requested
            && req != own
        {
            return Err(CommandError::new(Code::Internal));
        }
        return Ok((own.to_owned(), false));
    }
    if window_label == crate::window::MAIN {
        return requested
            .filter(|id| !id.is_empty())
            .map(|id| (id.to_owned(), true))
            .ok_or_else(|| CommandError::new(Code::Internal));
    }
    Err(CommandError::new(Code::Internal))
}

/// Ensures the calling window is allowed to use browser clipboard commands
/// (`browser-*` or `main`).
pub(crate) fn ensure_browser_caller(window_label: &str) -> CommandResult<()> {
    if window_label == crate::window::MAIN || browser_window::profile_of(window_label).is_some() {
        Ok(())
    } else {
        Err(CommandError::new(Code::Internal))
    }
}

/// View stream ownership key scoping every VNC view to its `(window, profile)`.
pub(crate) fn view_owner(window_label: &str, profile_id: &str) -> String {
    format!("{window_label}:{profile_id}")
}

/// Opens the profile's browser, with the page asked for or, failing that, the
/// one a program in the machine left waiting. A stopped machine is started
/// first: one click on «Browser» does both.
#[tauri::command]
pub async fn browser_open(
    app: AppHandle,
    window: WebviewWindow,
    profile_id: Option<String>,
    url: Option<String>,
) -> CommandResult<ShownWindow> {
    let (id, is_main) = resolve_profile(window.label(), profile_id.as_deref())?;
    let requested_url = url
        .map(|u| BrowserPage::try_from(u).map_err(|_| CommandError::new(Code::PageAddress)))
        .transpose()?;
    off_main::run(app, move |app, shared| {
        let pid = parse_profile_id(&id)?;
        let core = &shared.core;
        // A window closed a moment ago closes its browser first.
        shared.browsers.wait_closed(&id);
        core.prepare_secrets();
        core.browser().check(&pid)?;
        if is_main {
            // Mark embedded before closing any standalone window so its Destroyed
            // handler sees both `docking` and `embedded` set and preserves the guest browser.
            shared.browsers.set_embedded(&id, true);
            browser_window::close_standalone_for_dock(app, shared, &id);
        }
        crate::machines::ensure_running(app, shared, &id)?;
        let url = requested_url
            .or_else(|| shared.browsers.take_page(&id))
            .or_else(|| match core.machines().reported_status(&pid) {
                Ok(RuntimeStatus::Running {
                    browser: Some(BrowserStatus::Wanted { url, .. }),
                    ..
                }) => Some(url.into()),
                _ => None,
            });
        let shown = core.browser().open(&pid, url, &mut rand::rng())?;
        if core.profile(&id).is_ok_and(|p| !p.location.is_local()) {
            remote::follow(app.clone(), id, pid);
        }
        Ok(shown.into())
    })
    .await
}

/// Closes an embedded profile browser when its work-area tab is closed (never
/// kills a browser that was popped out into its own standalone window).
#[tauri::command]
pub async fn browser_close(
    app: AppHandle,
    window: WebviewWindow,
    profile_id: Option<String>,
) -> CommandResult<()> {
    let (id, is_main) = resolve_profile(window.label(), profile_id.as_deref())?;
    if !is_main {
        return Err(CommandError::new(Code::Internal));
    }
    off_main::run(app, move |app, shared| {
        shared.browsers.set_embedded(&id, false);
        shared.views.close_owned(&view_owner(crate::window::MAIN, &id));
        if app.get_webview_window(&browser_window::label(&id)).is_none() {
            close_in_machine(app, id);
        }
        Ok(())
    })
    .await
}

/// The most text the clipboard passes between the computer and a browser.
const CLIPBOARD_LIMIT: usize = 1 << 20;

/// The computer's clipboard text for the browser: the person pressed ⌘V in it
/// (ADR 0009).
#[tauri::command]
pub async fn browser_paste(app: AppHandle, window: WebviewWindow) -> CommandResult<String> {
    ensure_browser_caller(window.label())?;
    off_main::run(app, |_, _| {
        let text = clipboard::read()?;
        if text.len() > CLIPBOARD_LIMIT {
            return Err(CommandError::new(Code::Clipboard));
        }
        Ok(text)
    })
    .await
}

/// What the browser copied right after the person pressed ⌘C or ⌘X in it, for
/// the computer's clipboard; the page passes nothing else the machine copies
/// (ADR 0009).
#[tauri::command]
pub async fn browser_copy(app: AppHandle, window: WebviewWindow, text: String) -> CommandResult<()> {
    ensure_browser_caller(window.label())?;
    if text.len() > CLIPBOARD_LIMIT {
        return Err(CommandError::new(Code::Clipboard));
    }
    off_main::run(app, move |_, _| clipboard::write(&text)).await
}

/// The profile's browser state; later changes come as
/// [`browser_window::STATE_EVENT`].
#[tauri::command]
pub async fn browser_state(
    app: AppHandle,
    window: WebviewWindow,
    profile_id: Option<String>,
) -> CommandResult<BrowserState> {
    let (id, _) = resolve_profile(window.label(), profile_id.as_deref())?;
    off_main::run(app, move |_, shared| {
        let profile = shared.core.profile(&id)?;
        let status = shared
            .core
            .runtime
            .reported_status_for(&profile)
            .map_err(|e| anclav_app::AppError::at("machine status", e))?;
        let view = BrowserView::of(&status);
        let restore_session = shared
            .core
            .browser()
            .persona(&profile.id, &mut rand::rng())
            .ok()
            .map(|(_, settings)| settings.restore_session());
        Ok(BrowserState {
            id,
            name: profile.name,
            run: view.run,
            failed: view.failed,
            restore_session,
            closed_idle: view.closed_idle,
        })
    })
    .await
}

/// Connects to the screen of the profile's browser, which runs (the page waits
/// for its state to say so); its bytes stream through `events`. Returns the
/// view's handle for `view_write` and `view_close`.
#[tauri::command]
pub async fn view_open(
    app: AppHandle,
    window: WebviewWindow,
    events: Channel,
    profile_id: Option<String>,
) -> CommandResult<u64> {
    let (id, _) = resolve_profile(window.label(), profile_id.as_deref())?;
    let owner = view_owner(window.label(), &id);
    off_main::run(app, move |app, shared| {
        let pid = parse_profile_id(&id)?;
        let socket = shared.core.runtime.view_socket(&pid);
        let stream = UnixStream::connect(&socket).map_err(CommandError::failed)?;
        let reader = stream.try_clone().map_err(CommandError::failed)?;
        let writer = stream.try_clone().map_err(CommandError::failed)?;
        let end = Box::new(move || {
            let _ = stream.shutdown(Shutdown::Both);
        });
        // A display server that stops reading closes the view rather than
        // piling up the page's input.
        let key = shared
            .views
            .add(&owner, Box::new(writer), None, end, WhenFull::Close)?;
        let lease = shared.viewer_leases.acquire_app(app, pid);
        let app = app.clone();
        std::thread::spawn(move || {
            let _lease = lease;
            bridge::pump(reader, READ_CHUNK, |data| {
                bridge::send_bytes(&events, data.to_vec())
            });
            bridge::send_event(&events, ViewEvent::Closed);
            Manager::state::<Shared>(&app).views.forget(key);
        });
        Ok(key)
    })
    .await
}

/// The page's bytes (keys, pointer, screen requests) as the request's raw body,
/// to a view owned by the calling window and profile: the view in the
/// `anclav-view` header, the profile (main window) in `anclav-profile`.
#[tauri::command]
pub async fn view_write(app: AppHandle, window: WebviewWindow, request: Request<'_>) -> CommandResult<()> {
    let header = |name: &str| request.headers().get(name).and_then(|v| v.to_str().ok());
    let view = header(VIEW_HEADER)
        .and_then(|v| v.parse::<u64>().ok())
        .ok_or_else(|| CommandError::new(Code::Internal))?;
    let InvokeBody::Raw(bytes) = request.body() else {
        return Err(CommandError::new(Code::Internal));
    };
    let (id, _) = resolve_profile(window.label(), header(PROFILE_HEADER))?;
    let owner = view_owner(window.label(), &id);
    let bytes = bytes.clone();
    off_main::run(app, move |_, shared| {
        shared.views.send_as(&owner, view, Input::Bytes(bytes))
    })
    .await
}

#[tauri::command]
pub async fn view_close(
    app: AppHandle,
    window: WebviewWindow,
    view: u64,
    profile_id: Option<String>,
) -> CommandResult<()> {
    let (id, _) = resolve_profile(window.label(), profile_id.as_deref())?;
    let owner = view_owner(window.label(), &id);
    off_main::run(app, move |_, shared| {
        shared.views.close_as(&owner, view);
        Ok(())
    })
    .await
}

/// Ephemeral single-use loopback binary `WebSocket` endpoint for zero-base64 VNC streaming.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewWsInfo {
    pub url: String,
    pub local: bool,
}

#[tauri::command]
pub async fn view_ws_open(
    app: AppHandle,
    window: WebviewWindow,
    profile_id: Option<String>,
) -> CommandResult<ViewWsInfo> {
    let (id, _) = resolve_profile(window.label(), profile_id.as_deref())?;
    let owner = view_owner(window.label(), &id);
    off_main::run(app, move |app, shared| {
        crate::browser_ws::open_tracked(app, shared, &owner, &id)
    })
    .await
}

#[tauri::command]
pub async fn browser_agent_status(
    app: AppHandle,
    window: WebviewWindow,
    profile_id: Option<String>,
) -> CommandResult<AgentBrowserStatus> {
    let (id, _) = resolve_profile(window.label(), profile_id.as_deref())?;
    off_main::run(app, move |_, shared| {
        let profile = shared.core.profile(&id)?;
        let enabled = profile
            .browser
            .as_ref()
            .is_some_and(anclav_domain::BrowserPersona::agent_control);
        let socket = shared.core.runtime.view_socket(&profile.id);
        Ok(read_state(&socket).into_status(enabled))
    })
    .await
}

#[tauri::command]
pub async fn browser_agent_stop(
    app: AppHandle,
    window: WebviewWindow,
    profile_id: Option<String>,
    disable: Option<bool>,
) -> CommandResult<AgentBrowserStatus> {
    let (id, _) = resolve_profile(window.label(), profile_id.as_deref())?;
    off_main::run(app, move |app, shared| {
        let profile = shared.core.profile(&id)?;
        let socket = shared.core.runtime.view_socket(&profile.id);
        let state = pause_agent(&socket).map_err(CommandError::failed)?;
        let enabled = if disable.unwrap_or(false) {
            let _ = shared.core.browser_for(&profile).change(
                &profile.id,
                BrowserChange::AgentControl(false),
                &mut rand::rng(),
            )?;
            crate::profiles::changed(app, shared, &profile.id);
            false
        } else {
            profile
                .browser
                .as_ref()
                .is_some_and(anclav_domain::BrowserPersona::agent_control)
        };
        Ok(state.into_status(enabled))
    })
    .await
}

#[tauri::command]
pub async fn browser_agent_resume(
    app: AppHandle,
    window: WebviewWindow,
    profile_id: Option<String>,
) -> CommandResult<AgentBrowserStatus> {
    let (id, _) = resolve_profile(window.label(), profile_id.as_deref())?;
    off_main::run(app, move |_, shared| {
        let profile = shared.core.profile(&id)?;
        let socket = shared.core.runtime.view_socket(&profile.id);
        let state = resume_agent(&socket).map_err(CommandError::failed)?;
        let enabled = profile
            .browser
            .as_ref()
            .is_some_and(anclav_domain::BrowserPersona::agent_control);
        Ok(state.into_status(enabled))
    })
    .await
}

/// Ends the browser of a window or embedded tab that closed, off the UI thread.
pub fn close_in_machine(app: &AppHandle, id: String) {
    Manager::state::<Shared>(app).browsers.closing(&id);
    let app = app.clone();
    std::thread::spawn(move || {
        let shared = Manager::state::<Shared>(&app);
        let core = &shared.core;
        core.prepare_secrets();
        if let Ok(pid) = parse_profile_id(&id) {
            let _ = core.browser().close(&pid);
        }
        shared.browsers.closed(&id);
    });
}

#[cfg(test)]
#[path = "browser_tests.rs"]
mod tests;
