//! Each profile's browser in a window of its own (ADR 0009, 0010): opened by
//! the person (the profile's «Browser», a link in its terminal), which raises
//! and focuses it; closed by the person, which closes the browser in the
//! machine. A page a program in the machine opens goes into that window's
//! browser in the background, or waits for the person while it is closed: it
//! never opens, raises or focuses a window. The app asks for attention the
//! quiet way instead (`browser_attention`).

use std::collections::HashSet;
use std::time::Instant;

use anclav_domain::BrowserPage;
use anclav_store_fs::WindowSize;
use serde::Serialize;
use tauri::webview::PageLoadEvent;
use tauri::{
    AppHandle, Emitter, Manager, UserAttentionType, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
};

#[path = "browser_window_state.rs"]
mod state;

pub use self::state::BrowserWindows;

use crate::Shared;
use crate::browser::{self, BrowserState};
use crate::browser_shape;
use crate::error::{Code, CommandError, CommandResult};
use crate::off_main;
use crate::views::ProfileSummary;

/// A browser window's label is this and its profile's id.
const PREFIX: &str = "browser-";
/// The page a browser window loads (`web/browser.html`).
const PAGE: &str = "browser.html";
/// The window's profile changed (its name, whether its browser runs); carries
/// [`BrowserState`].
pub const STATE_EVENT: &str = "browser-state";
/// The person asked for a page in an open window: its page opens it.
pub const PAGE_EVENT: &str = "browser-page";
/// The main window hears that a profile's browser popped out to a standalone window.
pub const POPPED_OUT_EVENT: &str = "browser:popped-out";
/// The main window hears that a standalone browser window docked into the right panel.
pub const DOCK_EVENT: &str = "browser:dock";

#[derive(Debug, Clone, Serialize)]
struct BrowserHandoff {
    id: String,
}

pub fn label(id: &str) -> String {
    format!("{PREFIX}{id}")
}

/// The profile of a browser window's label; `None` for any other window.
pub fn profile_of(label: &str) -> Option<&str> {
    label.strip_prefix(PREFIX).filter(|id| !id.is_empty())
}

/// Closes an open standalone browser window for `id` without killing the guest
/// browser so the `main` window can take over its VNC view seamlessly.
pub(crate) fn close_standalone_for_dock(app: &AppHandle, shared: &Shared, id: &str) {
    if let Some(window) = app.get_webview_window(&label(id)) {
        shared.browsers.mark_docking(id);
        shared.views.close_owned(&browser::view_owner(window.label(), id));
        if window.close().is_err() {
            shared.browsers.take_docking(id);
        }
    }
}

/// The person's own action: opens the profile's browser window, or raises and
/// focuses the open one, with `url` when given. Detaches any embedded `main`
/// view for `id` first so only one VNC stream owns input and resolution.
#[tauri::command]
pub async fn browser_show(
    app: AppHandle,
    window: WebviewWindow,
    id: String,
    url: Option<String>,
) -> CommandResult<()> {
    // A terminal window opens its links in its own profile's browser only.
    crate::terminal_window::may_reach(window.label(), &id)?;
    off_main::run(app, move |app, shared| {
        let profile = shared.core.profile(&id)?;
        // A machine without the browser says so here, before a window opens.
        let core = &shared.core;
        core.browser_for(&profile).check(&profile.id)?;
        if let Some(url) = url {
            // A web address, or the browser's check page.
            let url = BrowserPage::try_from(url).map_err(|_| CommandError::new(Code::PageAddress))?;
            shared.browsers.put_page(id.clone(), url);
        }
        shared.browsers.set_embedded(&id, false);
        shared
            .views
            .close_owned(&browser::view_owner(crate::window::MAIN, &id));
        let _ = app.emit_to(
            crate::window::MAIN,
            POPPED_OUT_EVENT,
            BrowserHandoff { id: id.clone() },
        );
        if let Some(window) = app.get_webview_window(&label(&id)) {
            if shared.browsers.is_hiding(&id) {
                let _ = window.destroy();
            } else {
                let _ = app.emit_to(window.label(), PAGE_EVENT, ());
                if !crate::window::test_copy() {
                    let _ = window.unminimize();
                    let _ = window.show();
                    let _ = window.set_focus();
                }
                return Ok(());
            }
        }
        let shown = core
            .browser_for(&profile)
            .geometry(&profile.id, &mut rand::rng())?
            .outer;
        build(app, shared, &id, &profile.name, shown).map_err(CommandError::failed)?;
        Ok(())
    })
    .await
}

/// Docks a standalone browser window back into the `main` window's right panel:
/// closes the standalone window without killing the guest browser, focuses
/// `main`, and emits [`DOCK_EVENT`] so `WorkArea` attaches to the live view.
#[tauri::command]
pub async fn browser_dock(
    app: AppHandle,
    window: WebviewWindow,
    profile_id: Option<String>,
) -> CommandResult<()> {
    let (id, is_main) = browser::resolve_profile(window.label(), profile_id.as_deref())?;
    if is_main {
        return Err(CommandError::new(Code::Internal));
    }
    off_main::run(app, move |app, shared| {
        shared.browsers.set_embedded(&id, true);
        close_standalone_for_dock(app, shared, &id);
        if let Some(main) = app.get_webview_window(crate::window::MAIN)
            && !crate::window::test_copy()
        {
            let _ = main.unminimize();
            let _ = main.show();
            let _ = main.set_focus();
        }
        let _ = app.emit_to(crate::window::MAIN, DOCK_EVENT, BrowserHandoff { id });
        Ok(())
    })
    .await
}

/// Hides a standalone browser window without closing the guest browser in its machine.
#[tauri::command]
pub async fn browser_hide(app: AppHandle, window: WebviewWindow) -> CommandResult<()> {
    let id = profile_of(window.label())
        .ok_or_else(|| CommandError::new(Code::Internal))?
        .to_owned();
    let shared = app.state::<Shared>();
    shared.browsers.mark_hiding(&id);
    shared
        .views
        .close_owned(&browser::view_owner(window.label(), &id));
    if let Err(err) = window.close() {
        shared.browsers.take_hiding(&id);
        return Err(CommandError::failed(err));
    }
    Ok(())
}

/// Closes a standalone browser window normally, closing the guest browser in its machine.
#[tauri::command]
pub async fn browser_close_window(window: WebviewWindow) -> CommandResult<()> {
    if profile_of(window.label()).is_none() {
        return Err(CommandError::new(Code::Internal));
    }
    window.close().map_err(CommandError::failed)
}

fn build(
    app: &AppHandle,
    shared: &Shared,
    id: &str,
    name: &str,
    shown: (u16, u16),
) -> tauri::Result<WebviewWindow> {
    shared.browsers.take_docking(id);
    let last = shared.browsers.last_size();
    let saved = last
        .or_else(|| shared.core.settings().ok().and_then(|s| s.browser_window))
        .map(|size| (size.width, size.height));
    let builder = WebviewWindowBuilder::new(app, label(id), WebviewUrl::App(PAGE.into())).on_page_load(
        |window, payload| {
            // A page loaded anew has no screen: the streams it showed end.
            if payload.event() == PageLoadEvent::Started
                && let Some(id) = profile_of(window.label())
            {
                window
                    .state::<Shared>()
                    .views
                    .close_owned(&browser::view_owner(window.label(), id));
            }
        },
    );
    let (builder, size) = browser_shape::shaped(app, crate::window::guarded(app, builder), shown, saved);
    #[cfg(any(debug_assertions, feature = "test-hooks"))]
    let window = crate::test_hooks::place_browser(app, builder, id, name, size.height).build()?;
    #[cfg(not(any(debug_assertions, feature = "test-hooks")))]
    let window = {
        let _ = size;
        named(builder, name).center().focused(true).build()?
    };
    #[cfg(any(debug_assertions, feature = "test-hooks"))]
    crate::test_hooks::browser_built(app, id);
    Ok(window)
}

/// The page names the window: the profile's name and «Browser», in the
/// person's language.
pub fn named<'a>(
    builder: WebviewWindowBuilder<'a, tauri::Wry, AppHandle>,
    name: &str,
) -> WebviewWindowBuilder<'a, tauri::Wry, AppHandle> {
    builder.title(name).on_document_title_changed(|window, title| {
        let _ = window.set_title(&title);
    })
}

/// A browser window's events: the size the person gives it is kept; closing it
/// closes the browser in the machine (nothing of a browser runs unseen).
pub fn on_window_event(window: &tauri::Window, event: &tauri::WindowEvent) {
    let Some(id) = profile_of(window.label()) else {
        return;
    };
    let shared = window.state::<Shared>();
    match event {
        tauri::WindowEvent::Resized(size) => {
            if let Ok(scale) = window.scale_factor() {
                let points = size.to_logical::<f64>(scale);
                // Points fit in u32: a window is never that large.
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let size = WindowSize {
                    width: points.width.round() as u32,
                    height: points.height.round() as u32,
                };
                shared.browsers.set_last_size(size);
            }
        }
        tauri::WindowEvent::Destroyed => {
            shared.views.close_owned(&browser::view_owner(window.label(), id));
            shared.browsers.clear_page(id);
            let hiding = shared.browsers.take_hiding(id);
            let docked = shared.browsers.take_docking(id) && shared.browsers.is_embedded(id);
            if !hiding && !docked {
                browser::close_in_machine(window.app_handle(), id.to_owned());
            }
            keep_size(window.app_handle());
        }
        // The person looks at the window: what it shows is seen.
        tauri::WindowEvent::Focused(true) => republish(window.app_handle(), id),
        _ => {}
    }
}

/// The profile's row again, off the window's thread: whether a page waits
/// unseen changed with its window.
fn republish(app: &AppHandle, id: &str) {
    let (app, id) = (app.clone(), id.to_owned());
    std::thread::spawn(move || {
        let shared = app.state::<Shared>();
        shared
            .machines
            .publish(&app, &shared.core, &crate::profile_rows::Scope::one(id));
    });
}

/// Saves the size the person last gave a browser window, off the window's thread.
fn keep_size(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let shared = app.state::<Shared>();
        let Some(size) = shared.browsers.last_size() else {
            return;
        };
        if shared
            .core
            .settings()
            .is_ok_and(|s| s.browser_window != Some(size))
        {
            let _ = shared.core.settings.update(|s| s.browser_window = Some(size));
        }
    });
}

/// Closes every embedded browser view owned by `main` (reloaded or destroyed)
/// and closes their browsers in the machine unless a standalone window owns one.
pub fn close_embedded(app: &AppHandle) {
    let shared = app.state::<Shared>();
    shared
        .views
        .close_owned_prefix(&format!("{}:", crate::window::MAIN));
    for id in shared.browsers.take_all_embedded() {
        if app.get_webview_window(&label(&id)).is_none() {
            browser::close_in_machine(app, id);
        }
    }
}

/// Closes every browser window (the main window closed).
pub fn close_all(app: &AppHandle) {
    for (name, window) in app.webview_windows() {
        if profile_of(&name).is_some() {
            let _ = window.close();
        }
    }
}

/// Synchronously registers every open standalone and embedded browser as closing
/// in its machine, detaches embedded view streams, saves window size, and closes
/// standalone browser windows. Returns `true` when any browser is closing and
/// callers should wait on `shared.browsers.wait_all_closed()`.
pub fn begin_close_all(app: &AppHandle) -> bool {
    let shared = app.state::<Shared>();
    let standalone: Vec<String> = app
        .webview_windows()
        .keys()
        .filter_map(|name| profile_of(name).map(str::to_owned))
        .collect();
    let mut open: HashSet<String> = standalone.iter().cloned().collect();
    open.extend(shared.browsers.take_all_embedded());
    shared.views.close_all();
    if open.is_empty() && !shared.browsers.has_closing() {
        return false;
    }
    for id in &standalone {
        shared.browsers.mark_hiding(id);
    }
    for id in open {
        browser::close_in_machine(app, id);
    }
    keep_size(app);
    close_all(app);
    true
}

/// The person quits: the browsers still open, or closing, are closed in their
/// machines first, on a thread (each machine may take its control socket's
/// timeout to answer), and then the app exits. True when the exit waits for
/// that; nothing waits on the window's thread.
pub fn hold_exit(app: &AppHandle) -> bool {
    if !begin_close_all(app) {
        return false;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        app.state::<Shared>().browsers.wait_all_closed();
        app.exit(0);
    });
    true
}

/// After the page was told of a new profile list: each open browser window
/// (and embedded pane in `main`) hears its profile's state, and a page a
/// program opened asks for attention.
pub fn after_publish(app: &AppHandle, list: &[ProfileSummary]) {
    let shared = app.state::<Shared>();
    for p in list {
        let name = label(&p.id);
        let standalone = app.get_webview_window(&name).is_some();
        let embedded = shared.browsers.is_embedded(&p.id);
        if standalone || embedded {
            let state = BrowserState {
                id: p.id.clone(),
                name: p.name.clone(),
                run: p.browser.run,
                failed: p.browser.failed.clone(),
            };
            if standalone {
                let _ = app.emit_to(name.as_str(), STATE_EVENT, state.clone());
            }
            if embedded {
                let _ = app.emit_to(crate::window::MAIN, STATE_EVENT, state);
            }
        }
    }
    let counts = list.iter().map(|p| (p.id.as_str(), p.browser.opened));
    if shared.browsers.note_attention(counts, Instant::now())
        && let Some(main) = app.get_webview_window(crate::window::MAIN)
    {
        // The Dock icon bounces once; nothing when the app is in front.
        let _ = main.request_user_attention(Some(UserAttentionType::Informational));
    }
}

#[cfg(test)]
#[path = "browser_window_tests.rs"]
mod tests;
