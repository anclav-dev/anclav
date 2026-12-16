//! A command the page may not call fails before it runs, with no word of the
//! core: Tauri refuses it unless `build.rs` lists it and a capability grants
//! it. The lists are kept by hand; this keeps them equal, and keeps a browser
//! or terminal window's page to its own few commands.

use std::collections::BTreeSet;

const HANDLERS: &str = include_str!("commands.rs");
const BUILD: &str = include_str!("../build.rs");
const MAIN: &str = include_str!("../capabilities/main.json");
const BROWSER: &str = include_str!("../capabilities/browser.json");
const TERMINAL: &str = include_str!("../capabilities/terminal.json");
const TRAY: &str = include_str!("../capabilities/tray.json");

/// The commands a capability grants.
fn granted(capability: &str) -> BTreeSet<String> {
    let caps: serde_json::Value = serde_json::from_str(capability).unwrap();
    caps["permissions"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|p| p.as_str()?.strip_prefix("allow-"))
        .map(|c| c.replace('-', "_"))
        .collect()
}

/// The words between `start` and the next `end`, split on commas.
fn listed<'a>(text: &'a str, start: &str, end: &str) -> Vec<&'a str> {
    let from = text.find(start).map_or(text, |i| &text[i + start.len()..]);
    let body = from.split(end).next().unwrap_or_default();
    body.split(',')
        .map(str::trim)
        .filter(|w| !w.is_empty() && !w.starts_with("//") && !w.starts_with('#'))
        .collect()
}

#[test]
fn every_command_is_listed_and_granted() {
    let handlers: BTreeSet<String> = listed(HANDLERS, "generate_handler![", "]")
        .into_iter()
        .map(|path| path.rsplit("::").next().unwrap_or(path).to_owned())
        .collect();
    let built: BTreeSet<String> = listed(BUILD, "COMMANDS: &[&str] = &[", "]")
        .into_iter()
        .map(|w| w.trim_matches('"').to_owned())
        .collect();
    let (main, browser) = (granted(MAIN), granted(BROWSER));
    assert!(handlers.len() > 10, "the handler list was not found");
    assert_eq!(handlers, built, "generate_handler! and build.rs differ");
    let all: BTreeSet<String> = main
        .union(&browser)
        .chain(&granted(TERMINAL))
        .chain(&granted(TRAY))
        .cloned()
        .collect();
    assert_eq!(handlers, all, "generate_handler! and capabilities/ differ");
}

#[test]
fn a_browser_window_reaches_only_its_browser() {
    let browser = granted(BROWSER);
    let own = [
        "browser_open",
        "browser_dock",
        "browser_hide",
        "browser_close_window",
        "browser_state",
        "browser_paste",
        "browser_copy",
        "view_open",
        "view_write",
        "view_close",
        "view_ws_open",
        "browser_agent_status",
        "browser_agent_stop",
        "browser_agent_resume",
        "list_vault_entries",
        "add_vault_entry",
        "vault_totp_code",
        "copy_vault_field",
        "paste_vault_field_to_browser",
        "clipboard_write",
        "ui_settings",
    ];
    assert_eq!(
        browser,
        own.map(String::from).into(),
        "the browser window's commands"
    );
    // The main window hosts embedded browser views, but never docks, hides, or closes a standalone browser window.
    let main = granted(MAIN);
    for standalone_only in ["browser_dock", "browser_hide", "browser_close_window"] {
        assert!(
            !main.contains(standalone_only),
            "only a standalone browser window calls {standalone_only}"
        );
    }
    for embedded in [
        "browser_open",
        "browser_close",
        "browser_state",
        "browser_paste",
        "browser_copy",
        "view_open",
        "view_write",
        "view_close",
    ] {
        assert!(
            main.contains(embedded),
            "main hosts embedded browser views: {embedded}"
        );
    }
}

#[test]
fn a_terminal_window_reaches_only_its_shell() {
    let own = [
        "terminal_profile",
        "terminal_open",
        "terminal_write",
        "terminal_drawn",
        "terminal_resize",
        "terminal_close",
        "terminal_settings",
        "browser_show",
        "clipboard_text",
        "clipboard_write",
        "ui_settings",
    ];
    assert_eq!(
        granted(TERMINAL),
        own.map(String::from).into(),
        "the terminal window's commands"
    );
    // Only its window asks who it belongs to.
    assert!(!granted(MAIN).contains("terminal_profile"));
}

#[test]
fn the_menu_bar_window_reaches_only_its_few_commands() {
    let own = [
        "list_profiles",
        "usage",
        "start_machine",
        "stop_machine",
        "panic_lock_all",
        "ui_settings",
        "tray_fit",
        "tray_open_main",
        "tray_open_settings",
        "tray_open_profile",
        "tray_quit",
    ];
    assert_eq!(
        granted(TRAY),
        own.map(String::from).into(),
        "the menu bar window's commands"
    );
    // The main window neither sizes nor quits through it.
    for only_there in ["tray_fit", "tray_open_settings", "tray_quit"] {
        assert!(!granted(MAIN).contains(only_there), "{only_there}");
    }
}
