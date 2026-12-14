//! Development and test builds only: hooks for an agent that measures or drives
//! the real app on data of its own. Release builds have none of them.
//!
//! - `ANCLAV_TEST_WINDOW=1` opens a test copy: a normal window that never takes
//!   focus or activates the app, placed all but a sliver past the right edge of
//!   the screen, on every desktop space and stage. The sliver keeps it visible,
//!   so `WebKit` goes on rendering (a window that is covered or on a space not
//!   shown is not painted), while the person's work stays uncovered. Its page
//!   is never throttled, so timers and driving scripts run even while another
//!   app's full-screen space hides every normal window. Its window number goes
//!   to `test-window` in the data directory, for
//!   `screencapture -x -o -l "$(cat "$ANCLAV_HOME/test-window")"`: window
//!   titles are hidden from processes without the Screen Recording permission.
//!   A profile's browser window in a test copy is treated the same, with a
//!   title of its own; its number goes to `test-window-<profile id>`, and a
//!   profile's terminal window's to `test-window-terminal-<profile id>`.
//! - `ANCLAV_DRIVE=<script.js>` runs a script in the page once it has loaded
//!   (the main window's, and each terminal window's: `location.pathname` tells
//!   them apart);
//!   `anclavDrive.report(value)` in it appends `value` as one JSON line to
//!   `drive.log` in the data directory, `anclavDrive.browsers()` appends the
//!   profiles whose browser window is open (`{"browsers":[…]}`), and
//!   `anclavDrive.closeBrowser(id)` closes one, as the person would.

use std::io::Write;
use std::path::Path;

use tauri::ipc::CapabilityBuilder;
use tauri::utils::config::BackgroundThrottlingPolicy;
use tauri::{AppHandle, Listener, LogicalPosition, Manager, WebviewWindow, WebviewWindowBuilder, Wry};

const TEST_WINDOW_ENV: &str = "ANCLAV_TEST_WINDOW";
const TEST_TITLE: &str = "anclav — test copy (agent data)";
/// Where the test copy's window number is, in the data directory.
const WINDOW_FILE: &str = "test-window";
/// How much of the test copy stays on the screen, in points.
const SLIVER: f64 = 2.0;

const DRIVE_ENV: &str = "ANCLAV_DRIVE";
/// The event the driving script's reports arrive with, and where they go.
const REPORT_EVENT: &str = "drive-report";
const REPORT_FILE: &str = "drive.log";
/// Asks for the open browser windows; they arrive in `drive.log`.
const BROWSERS_EVENT: &str = "drive-browsers";
/// Closes a profile's browser window (the payload: its id).
const CLOSE_BROWSER_EVENT: &str = "drive-close-browser";
/// Opens the menu bar window, as a click on the icon would.
const OPEN_TRAY_EVENT: &str = "drive-open-tray";
const TRAY_TITLE: &str = "anclav — test copy (agent data) — menu bar";
/// Defined before the driving script runs: its ways to say something back and
/// to act on the browser windows.
const DRIVE_PRELUDE: &str = "{ const emit = (event, payload) => \
     window.__TAURI_INTERNALS__.invoke('plugin:event|emit', { event, payload });\n\
     window.anclavDrive = { report: value => emit('drive-report', value), \
     browsers: () => emit('drive-browsers', null), closeBrowser: id => emit('drive-close-browser', id), \
     openTray: () => emit('drive-open-tray', null) }; }\n";

/// Whether this run is a test copy.
pub fn test_copy() -> bool {
    std::env::var_os(TEST_WINDOW_ENV).is_some_and(|v| v == "1")
}

/// Where the window opens: a test copy's titled as such, never focused, all but
/// a sliver off the screen and never throttled; the person's in the middle.
pub fn place<'a>(
    app: &AppHandle,
    builder: WebviewWindowBuilder<'a, Wry, AppHandle>,
    height: f64,
) -> WebviewWindowBuilder<'a, Wry, AppHandle> {
    if test_copy() {
        sliver(app, builder.title(TEST_TITLE), height)
    } else {
        builder.center()
    }
}

/// Where a profile's browser window opens: a test copy's as its main window,
/// under a title of its own the page does not change (it is found by it); the
/// person's in the middle, taking the keys, named by its page.
pub fn place_browser<'a>(
    app: &AppHandle,
    builder: WebviewWindowBuilder<'a, Wry, AppHandle>,
    id: &str,
    name: &str,
    height: f64,
) -> WebviewWindowBuilder<'a, Wry, AppHandle> {
    if test_copy() {
        sliver(app, builder.title(browser_title(id)), height)
    } else {
        crate::browser_window::named(builder, name).center().focused(true)
    }
}

fn browser_title(id: &str) -> String {
    format!("{TEST_TITLE} — browser {id}")
}

fn terminal_title(id: &str) -> String {
    format!("{TEST_TITLE} — terminal {id}")
}

/// Where a profile's terminal window opens: as a browser window does.
pub fn place_terminal<'a>(
    app: &AppHandle,
    builder: WebviewWindowBuilder<'a, Wry, AppHandle>,
    id: &str,
    name: &str,
    height: f64,
) -> WebviewWindowBuilder<'a, Wry, AppHandle> {
    if test_copy() {
        sliver(app, builder.title(terminal_title(id)), height)
    } else {
        crate::terminal_window::named(builder, name)
            .center()
            .focused(true)
    }
}

/// A test copy's new browser window joins every space and says its number, as
/// the main window does.
pub fn browser_built(app: &AppHandle, id: &str) {
    record(app, browser_title(id), format!("{WINDOW_FILE}-{id}"));
}

/// A test copy's new terminal window, as a browser window.
pub fn terminal_built(app: &AppHandle, id: &str) {
    record(app, terminal_title(id), format!("{WINDOW_FILE}-terminal-{id}"));
}

/// The test copy's window titled `title` joins every space and its number goes
/// to `file`; on the main thread, where the windows live.
fn record(app: &AppHandle, title: String, file: String) {
    if !test_copy() {
        return;
    }
    let home = app.state::<crate::Shared>().core.layout.home().to_owned();
    let _ = app.run_on_main_thread(move || match every_space(&title) {
        Some(number) => {
            if let Err(e) = std::fs::write(home.join(&file), format!("{number}\n")) {
                eprintln!("anclav: {file}: {e}");
            }
        }
        None => eprintln!("anclav: the test copy's window «{title}» was not found"),
    });
}

/// Never focused, all but a sliver off the screen, never throttled.
fn sliver<'a>(
    app: &AppHandle,
    builder: WebviewWindowBuilder<'a, Wry, AppHandle>,
    height: f64,
) -> WebviewWindowBuilder<'a, Wry, AppHandle> {
    let builder = builder
        .focused(false)
        .background_throttling(BackgroundThrottlingPolicy::Disabled);
    let Some(screen) = app.primary_monitor().ok().flatten() else {
        return builder;
    };
    let scale = screen.scale_factor();
    let origin: LogicalPosition<f64> = screen.position().to_logical(scale);
    let size = screen.size().to_logical::<f64>(scale);
    let at = sliver_position(origin, (size.width, size.height), height);
    builder.position(at.x, at.y)
}

/// The window's top-left corner: `SLIVER` points from the screen's right edge,
/// centred vertically.
fn sliver_position(origin: LogicalPosition<f64>, screen: (f64, f64), height: f64) -> LogicalPosition<f64> {
    LogicalPosition::new(
        origin.x + screen.0 - SLIVER,
        origin.y + ((screen.1 - height) / 2.0).max(0.0),
    )
}

/// Once the main window is made: the test copy's window joins every space and
/// says its number; the driving script gets its way to report.
pub fn setup(app: &AppHandle) {
    let home = app.state::<crate::Shared>().core.layout.home().to_owned();
    if test_copy() {
        match every_space(TEST_TITLE) {
            Some(number) => {
                if let Err(e) = std::fs::write(home.join(WINDOW_FILE), format!("{number}\n")) {
                    eprintln!("anclav: {WINDOW_FILE}: {e}");
                }
            }
            None => eprintln!("anclav: the test copy's window was not found"),
        }
    }
    if std::env::var_os(DRIVE_ENV).is_none() {
        return;
    }
    let reports = CapabilityBuilder::new("drive")
        .window(crate::window::MAIN)
        .window("terminal-*")
        .permission("core:event:allow-emit");
    if let Err(e) = app.add_capability(reports) {
        eprintln!("anclav: {DRIVE_ENV}: reports are off: {e}");
    }
    let log = home.join(REPORT_FILE);
    let reports = log.clone();
    app.listen_any(REPORT_EVENT, move |event| {
        if let Err(e) = append_line(&reports, event.payload()) {
            eprintln!("anclav: {REPORT_FILE}: {e}");
        }
    });
    let windows = app.clone();
    app.listen_any(BROWSERS_EVENT, move |_| {
        let open: Vec<String> = windows
            .webview_windows()
            .keys()
            .filter_map(|label| crate::browser_window::profile_of(label).map(str::to_owned))
            .collect();
        let line = serde_json::json!({ "browsers": open }).to_string();
        if let Err(e) = append_line(&log, &line) {
            eprintln!("anclav: {REPORT_FILE}: {e}");
        }
    });
    let handle = app.clone();
    app.listen_any(OPEN_TRAY_EVENT, move |_| {
        let app = handle.clone();
        let _ = handle.run_on_main_thread(move || open_tray(&app));
    });
    let windows = app.clone();
    app.listen_any(CLOSE_BROWSER_EVENT, move |event| {
        let Ok(id) = serde_json::from_str::<String>(event.payload()) else {
            return;
        };
        if let Some(window) = windows.get_webview_window(&crate::browser_window::label(&id)) {
            let _ = window.close();
        }
    });
}

/// Puts the test copy's window on every desktop space and stage (a window on
/// one not shown is not painted), and gives its number. Called on the main
/// thread, where the app's windows live.
#[cfg(target_os = "macos")]
fn every_space(title: &str) -> Option<isize> {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSApplication, NSWindowCollectionBehavior};
    use objc2_foundation::NSString;

    let app = NSApplication::sharedApplication(MainThreadMarker::new()?);
    let title = NSString::from_str(title);
    let window = app.windows().iter().find(|w| w.title().isEqualToString(&title))?;
    // On every desktop space; Stage Manager keeps an inactive app's windows
    // off the stage unless they join every app's set.
    window.setCollectionBehavior(
        window.collectionBehavior()
            | NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::Auxiliary
            | NSWindowCollectionBehavior::CanJoinAllApplications,
    );
    // In front of the normal windows, though the app is not active.
    window.orderFrontRegardless();
    Some(window.windowNumber())
}

#[cfg(not(target_os = "macos"))]
fn every_space(_title: &str) -> Option<isize> {
    None
}

/// The menu bar window of a test copy: under a made-up icon, then moved all
/// but a sliver off the screen, never focused.
fn open_tray(app: &AppHandle) {
    let Some(screen) = app.primary_monitor().ok().flatten() else {
        return;
    };
    let icon = tauri::Rect {
        position: tauri::PhysicalPosition::new(0, 0).into(),
        size: tauri::PhysicalSize::new(1, 1).into(),
    };
    if let Err(e) = crate::tray::open(app, icon) {
        eprintln!("anclav: the test copy's menu bar window: {e}");
        return;
    }
    let scale = screen.scale_factor();
    let origin: LogicalPosition<f64> = screen.position().to_logical(scale);
    let size = screen.size().to_logical::<f64>(scale);
    let at = sliver_position(origin, (size.width, size.height), MENU_BAR_HEIGHT);
    crate::tray::place_corner(app, at.to_physical(scale));
}

/// What the menu bar window is placed for, in points.
const MENU_BAR_HEIGHT: f64 = 400.0;

/// The test copy's menu bar window shows without focus and says its number.
pub fn tray_shown(window: &WebviewWindow) {
    let _ = window.set_title(TRAY_TITLE);
    let _ = window.show();
    record(
        window.app_handle(),
        TRAY_TITLE.to_owned(),
        format!("{WINDOW_FILE}-tray"),
    );
}

fn append_line(path: &Path, line: &str) -> std::io::Result<()> {
    let mut file = std::fs::OpenOptions::new().create(true).append(true).open(path)?;
    writeln!(file, "{line}")
}

/// Runs the driving script, if one is given, in the page that just loaded.
pub fn on_load(webview: &WebviewWindow) {
    let Some(path) = std::env::var_os(DRIVE_ENV) else {
        return;
    };
    match std::fs::read_to_string(&path) {
        Ok(script) => {
            let _ = webview.eval(format!("{DRIVE_PRELUDE}{script}"));
        }
        Err(e) => eprintln!("anclav: {DRIVE_ENV}: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_test_copy_shows_a_sliver_at_the_right_edge() {
        let at = sliver_position(LogicalPosition::new(0.0, 0.0), (1512.0, 982.0), 720.0);
        assert!((at.x - (1512.0 - SLIVER)).abs() < f64::EPSILON);
        assert!((at.y - 131.0).abs() < f64::EPSILON);
        // A screen lower than the window: its top stays on the screen.
        let low = sliver_position(LogicalPosition::new(100.0, 50.0), (800.0, 600.0), 720.0);
        assert!((low.y - 50.0).abs() < f64::EPSILON);
    }

    #[test]
    fn a_report_is_one_line_appended() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join(REPORT_FILE);
        append_line(&log, r#"{"step":1}"#).unwrap();
        append_line(&log, r#""done""#).unwrap();
        assert_eq!(std::fs::read_to_string(&log).unwrap(), "{\"step\":1}\n\"done\"\n");
        for event in [REPORT_EVENT, BROWSERS_EVENT, CLOSE_BROWSER_EVENT] {
            assert!(DRIVE_PRELUDE.contains(event), "{event}");
        }
    }
}
