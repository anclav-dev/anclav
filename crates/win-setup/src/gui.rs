//! Frameless dark Carbon (`#141414`) `tao` + `wry` installer window and IPC bridge.

use crate::state::SetupContext;

#[cfg(not(windows))]
#[allow(clippy::needless_pass_by_value, clippy::unnecessary_wraps)]
pub fn run_gui(_initial: SetupContext) -> Result<(), String> {
    Err("GUI installer is only supported on Windows".into())
}

#[cfg(windows)]
pub fn run_gui(initial: SetupContext) -> Result<(), String> {
    imp::run_gui(initial)
}

#[cfg(windows)]
mod imp {
    use std::path::{Path, PathBuf};
    use std::time::{Duration, SystemTime, UNIX_EPOCH};
    use std::{fs, io, thread};

    use serde::Deserialize;
    use tao::dpi::{LogicalSize, PhysicalPosition};
    use tao::event::{Event, WindowEvent};
    use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
    use tao::platform::run_return::EventLoopExtRunReturn;
    use tao::platform::windows::WindowExtWindows;
    use tao::window::{Window, WindowBuilder};
    use wry::{WebContext, WebView, WebViewBuilder};

    use crate::state::{InstallOptions, PathCheck, ProgressEvent, SetupContext, UninstallOptions};
    use crate::{i18n, ops, paths, ui, win32};

    const WINDOW_WIDTH: f64 = 500.0;
    const INITIAL_HEIGHT: f64 = 340.0;
    const MIN_HEIGHT: u32 = 220;
    const MAX_HEIGHT: u32 = 620;

    #[derive(Debug)]
    enum UserEvent {
        Ipc(String),
        PathChecked { check: PathCheck, picked_raw: Option<String>, seq: u64 },
        BrowseFinished { check: Option<PathCheck>, picked_raw: Option<String> },
        Progress(ProgressEvent),
        InstallDone(Result<PathBuf, String>),
        UninstallDone(Result<(), String>),
    }

    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "camelCase")]
    enum IpcCommand {
        Ready,
        Drag,
        Minimize,
        Close,
        Resize { height: u32 },
        Browse { current: String },
        CheckPath { path: String, seq: u64 },
        SetLang { lang: String },
        Launch,
        Install { options: InstallOptions },
        Uninstall { options: UninstallOptions },
    }

    struct AppState {
        installed_dir: Option<String>,
        required_bytes: u64,
        busy: bool,
        browsing: bool,
        shown: bool,
        latest_check_seq: u64,
    }

    pub(super) fn run_gui(initial: SetupContext) -> Result<(), String> {
        let html = ui::render_html(&initial);
        let wv_dir = create_ephemeral_wv_dir()?;
        let mut event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
        let proxy = event_loop.create_proxy();

        let window = match WindowBuilder::new()
            .with_title("anclav")
            .with_decorations(false)
            .with_resizable(false)
            .with_inner_size(LogicalSize::new(WINDOW_WIDTH, INITIAL_HEIGHT))
            .with_visible(false)
            .build(&event_loop)
        {
            Ok(w) => w,
            Err(e) => {
                let _ = fs::remove_dir_all(&wv_dir);
                return Err(format!("create window: {e}"));
            }
        };

        win32::apply_dark_frame(window.hwnd());
        center_window(&window);

        let mut web_ctx = WebContext::new(Some(wv_dir.clone()));
        let ipc_proxy = proxy.clone();
        let webview = match WebViewBuilder::new_with_web_context(&mut web_ctx)
            .with_background_color((20, 20, 20, 255))
            .with_html(html)
            .with_devtools(false)
            .with_ipc_handler(move |req| {
                let _ = ipc_proxy.send_event(UserEvent::Ipc(req.body().clone()));
            })
            .build(&window)
        {
            Ok(wv) => wv,
            Err(e) => {
                drop(web_ctx);
                drop(window);
                cleanup_ephemeral_dir(&wv_dir);
                return Err(format!("create webview: {e}"));
            }
        };

        let mut app = AppState {
            installed_dir: initial.installed_dir,
            required_bytes: initial.required_bytes,
            busy: false,
            browsing: false,
            shown: false,
            latest_check_seq: 0,
        };

        let _ = event_loop.run_return(|event, _, control_flow| {
            *control_flow = ControlFlow::Wait;
            match event {
                Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                    if !app.busy {
                        *control_flow = ControlFlow::Exit;
                    }
                }
                Event::UserEvent(ue) => {
                    handle_user_event(ue, &mut app, &window, &webview, &proxy, control_flow);
                }
                _ => {}
            }
        });

        drop(webview);
        drop(web_ctx);
        drop(window);
        cleanup_ephemeral_dir(&wv_dir);
        Ok(())
    }

    fn create_ephemeral_wv_dir() -> Result<PathBuf, String> {
        let base = std::env::temp_dir();
        let pid = std::process::id();
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        for attempt in 0u32..16 {
            let name = if attempt == 0 {
                format!("anclav-setup-wv2-{pid}-{nanos}")
            } else {
                format!("anclav-setup-wv2-{pid}-{nanos}-{attempt}")
            };
            let dir = base.join(name);
            match fs::create_dir(&dir) {
                Ok(()) => return Ok(dir),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(format!("create WebView2 temp dir: {e}")),
            }
        }
        Err("create WebView2 temp dir: exhausted attempts".into())
    }

    fn cleanup_ephemeral_dir(dir: &Path) {
        for _ in 0..4 {
            if fs::remove_dir_all(dir).is_ok() || !dir.exists() {
                break;
            }
            thread::sleep(Duration::from_millis(50));
        }
    }

    fn send_path_check(
        webview: &WebView,
        check: &PathCheck,
        picked_raw: Option<&str>,
        seq: Option<u64>,
    ) {
        let check_json = ui::safe_inline_json(check);
        let raw_json = ui::safe_inline_json(&picked_raw);
        let seq_json = ui::safe_inline_json(&seq);
        let _ = webview.evaluate_script(&format!(
            "window.__onPathCheck({check_json},{raw_json},{seq_json});"
        ));
    }

    fn handle_user_event(
        ue: UserEvent,
        app: &mut AppState,
        window: &Window,
        webview: &WebView,
        proxy: &EventLoopProxy<UserEvent>,
        control_flow: &mut ControlFlow,
    ) {
        match ue {
            UserEvent::Ipc(raw) => {
                if let Ok(cmd) = serde_json::from_str::<IpcCommand>(&raw) {
                    handle_ipc(cmd, app, window, webview, proxy, control_flow);
                }
            }
            UserEvent::PathChecked { check, picked_raw, seq } => {
                if seq >= app.latest_check_seq {
                    send_path_check(webview, &check, picked_raw.as_deref(), Some(seq));
                }
            }
            UserEvent::BrowseFinished { check, picked_raw } => {
                app.browsing = false;
                if let (Some(check), Some(raw)) = (check, picked_raw) {
                    send_path_check(webview, &check, Some(&raw), None);
                }
            }
            UserEvent::Progress(ev) => {
                let json = ui::safe_inline_json(&ev);
                let _ = webview.evaluate_script(&format!("window.__onProgress({json});"));
            }
            UserEvent::InstallDone(res) => {
                app.busy = false;
                let payload = match res {
                    Ok(dir) => {
                        let s = dir.to_string_lossy().into_owned();
                        app.installed_dir = Some(s.clone());
                        serde_json::json!({ "ok": true, "installDir": s })
                    }
                    Err(e) => serde_json::json!({ "ok": false, "error": e }),
                };
                let json = ui::safe_inline_json(&payload);
                let _ = webview.evaluate_script(&format!("window.__onInstallDone({json});"));
            }
            UserEvent::UninstallDone(res) => {
                app.busy = false;
                let payload = match res {
                    Ok(()) => {
                        app.installed_dir = None;
                        serde_json::json!({ "ok": true })
                    }
                    Err(e) => serde_json::json!({ "ok": false, "error": e }),
                };
                let json = ui::safe_inline_json(&payload);
                let _ = webview.evaluate_script(&format!("window.__onUninstallDone({json});"));
            }
        }
    }

    fn handle_ipc(
        cmd: IpcCommand,
        app: &mut AppState,
        window: &Window,
        webview: &WebView,
        proxy: &EventLoopProxy<UserEvent>,
        control_flow: &mut ControlFlow,
    ) {
        match cmd {
            IpcCommand::Ready => {
                if !app.shown {
                    app.shown = true;
                    center_window(window);
                    window.set_visible(true);
                }
            }
            IpcCommand::Drag => {
                let _ = window.drag_window();
            }
            IpcCommand::Minimize => window.set_minimized(true),
            IpcCommand::Close => {
                if !app.busy {
                    *control_flow = ControlFlow::Exit;
                }
            }
            IpcCommand::Resize { height } => {
                let clamped = height.clamp(MIN_HEIGHT, MAX_HEIGHT);
                window.set_inner_size(LogicalSize::new(WINDOW_WIDTH, f64::from(clamped)));
            }
            IpcCommand::Browse { current } => {
                if app.busy || app.browsing {
                    return;
                }
                app.browsing = true;
                spawn_browse(current, app.installed_dir.clone(), app.required_bytes, proxy.clone());
            }
            IpcCommand::CheckPath { path, seq } => {
                if seq < app.latest_check_seq {
                    return;
                }
                app.latest_check_seq = seq;
                spawn_path_check(path, seq, app.installed_dir.clone(), app.required_bytes, proxy.clone());
            }
            IpcCommand::SetLang { lang } => {
                let code = i18n::normalize_lang(&lang);
                let code_json = ui::safe_inline_json(&code);
                let strings = ui::safe_inline_json(&i18n::strings_value(code));
                let _ = webview.evaluate_script(&format!("window.__onStrings({code_json},{strings});"));
            }
            IpcCommand::Launch => {
                if let Err(err) = ops::launch_installed_app() {
                    let payload = ui::safe_inline_json(&serde_json::json!({ "ok": false, "error": err }));
                    let _ = webview.evaluate_script(&format!("window.__onInstallDone({payload});"));
                } else {
                    *control_flow = ControlFlow::Exit;
                }
            }
            IpcCommand::Install { options } => {
                if !app.busy {
                    app.busy = true;
                    let worker_proxy = proxy.clone();
                    thread::spawn(move || {
                        let res = ops::run_install(&options, &mut |ev| {
                            let _ = worker_proxy.send_event(UserEvent::Progress(ev));
                        });
                        let _ = worker_proxy.send_event(UserEvent::InstallDone(res));
                    });
                }
            }
            IpcCommand::Uninstall { options } => {
                if !app.busy {
                    app.busy = true;
                    let worker_proxy = proxy.clone();
                    thread::spawn(move || {
                        let res = ops::run_uninstall(&options, &mut |ev| {
                            let _ = worker_proxy.send_event(UserEvent::Progress(ev));
                        });
                        let _ = worker_proxy.send_event(UserEvent::UninstallDone(res));
                    });
                }
            }
        }
    }

    fn spawn_browse(
        current: String,
        installed_dir: Option<String>,
        required_bytes: u64,
        proxy: EventLoopProxy<UserEvent>,
    ) {
        thread::spawn(move || {
            let mut dlg = rfd::FileDialog::new();
            if let Some(dir) = existing_ancestor(&current) {
                dlg = dlg.set_directory(dir);
            }
            let event = if let Some(picked) = dlg.pick_folder() {
                let raw = picked.to_string_lossy().into_owned();
                let check = paths::inspect_install_path(&raw, installed_dir.as_deref(), required_bytes);
                UserEvent::BrowseFinished { check: Some(check), picked_raw: Some(raw) }
            } else {
                UserEvent::BrowseFinished { check: None, picked_raw: None }
            };
            let _ = proxy.send_event(event);
        });
    }

    fn spawn_path_check(
        path: String,
        seq: u64,
        installed_dir: Option<String>,
        required_bytes: u64,
        proxy: EventLoopProxy<UserEvent>,
    ) {
        thread::spawn(move || {
            let check = paths::inspect_install_path(&path, installed_dir.as_deref(), required_bytes);
            let _ = proxy.send_event(UserEvent::PathChecked { check, picked_raw: None, seq });
        });
    }

    fn existing_ancestor(raw: &str) -> Option<PathBuf> {
        Path::new(raw.trim()).ancestors().find(|p| p.is_dir()).map(Path::to_path_buf)
    }

    fn center_window(window: &Window) {
        let Some(mon) = window.current_monitor() else { return };
        let m_pos = mon.position();
        let m_sz = mon.size();
        let w_sz = window.outer_size();
        let dx = i32::try_from(m_sz.width.saturating_sub(w_sz.width) / 2).unwrap_or(0);
        let dy = i32::try_from(m_sz.height.saturating_sub(w_sz.height) / 2).unwrap_or(0);
        window.set_outer_position(PhysicalPosition::new(m_pos.x + dx, m_pos.y + dy));
    }
}
