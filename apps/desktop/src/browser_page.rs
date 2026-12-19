//! Opening an installed browser at its extensions page, in the way it takes.
//!
//! - Firefox family on macOS: `open -a <app> about:debugging#/…` turns the `#`
//!   into `%23` on the way (`open` makes a URL of the text), and the browser
//!   shows «That address doesn't look right». The page is sent as an Apple
//!   «open location» event instead, which carries the text as it is; macOS
//!   lets any program send it without asking.
//! - Chromium family: an internal page (`chrome://`, `brave://`…) given from
//!   outside, by `open` or on the command line, is dropped and the browser
//!   opens empty. A browser that speaks Chromium's scripting dictionary is told
//!   to open a tab at the page; macOS asks the person once to let anclav
//!   control it. Without the dictionary, or when the person says no, only the
//!   browser opens and the page says to paste the address.
//! - Neither script brings the browser forward: since macOS 14 an app comes to
//!   the front only when the one in front lets it, and a script's `activate`
//!   (or a browser launched by a script) stays behind anclav, so the page
//!   opened out of sight. After the script works, `open -a` brings the browser
//!   forward (`LaunchServices` does let it).
//! - Linux: a Firefox-family browser takes the page as its argument as it is; a
//!   Chromium one would drop it, so it only opens.
//!
//! The program and the page come from our own table (`native_host::BROWSER_APPS`)
//! and the found install; the scripts are fixed text and get both as arguments.

use std::path::Path;
use std::process::Command;
#[cfg(target_os = "macos")]
use std::time::Duration;

use anclav_store_fs::native_host::{BrowserApp, BrowserKind};
use serde::Serialize;

use crate::error::{CommandError, CommandResult};

/// How far the browser got opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Opened {
    /// At its extensions page.
    Page,
    /// Only the browser: the person pastes the page's address.
    Browser,
}

/// The way a browser is opened at its page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    /// macOS «open location» (Firefox family).
    #[cfg(target_os = "macos")]
    Location,
    /// macOS: a new tab through Chromium's scripting dictionary.
    #[cfg(target_os = "macos")]
    ChromiumTab,
    /// The browser's program with the page as its argument (Linux Firefox family).
    #[cfg(not(target_os = "macos"))]
    Argument,
    /// Only the browser.
    AppOnly,
}

#[cfg(target_os = "macos")]
const OSASCRIPT: &str = "/usr/bin/osascript";
#[cfg(target_os = "macos")]
const OPEN: &str = "/usr/bin/open";
/// How long an `AppleScript` may take, the person's answer to macOS's prompt included.
#[cfg(target_os = "macos")]
const SCRIPT_DEADLINE: Duration = Duration::from_secs(20);
/// Upper bound for bringing the browser forward or falling back to `open -a`.
#[cfg(target_os = "macos")]
const OPEN_DEADLINE: Duration = Duration::from_secs(15);
#[cfg(target_os = "macos")]
const SCRIPT_STDERR_CAP: usize = 64 * 1024;
/// Largest scripting dictionary read when looking for Chromium's tab class.
#[cfg(target_os = "macos")]
const MAX_SDEF_BYTES: u64 = 512 * 1024;
/// Chromium's tab class and its `URL` property in a scripting dictionary.
#[cfg(target_os = "macos")]
const CHROMIUM_TAB_MARKS: [&str; 2] = ["code=\"CrTb\"", "code=\"URL \""];

/// «open location» of item 2 sent to the application at item 1.
#[cfg(target_os = "macos")]
const LOCATION_SCRIPT: [&str; 5] = [
    "on run argv",
    "with timeout of 15 seconds",
    "tell application (item 1 of argv) to open location (item 2 of argv)",
    "end timeout",
    "end run",
];

/// A new tab at item 2 in the front window of the Chromium browser at item 1,
/// or a new window at it when none is open; that window is then put in front
/// of the browser's others. The window is held by its id, never as «window 1»,
/// which a window the browser restores meanwhile would become. Raw codes: the
/// dictionary is not needed to compile it, and the application is only known
/// when it runs.
#[cfg(target_os = "macos")]
const CHROMIUM_TAB_SCRIPT: [&str; 14] = [
    "on run argv",
    "with timeout of 15 seconds",
    "tell application (item 1 of argv)",
    "if (count of every «class cwin») is 0 then",
    "set w to make new «class cwin»",
    "set «class URL » of «class acTa» of w to (item 2 of argv)",
    "else",
    "set w to «class cwin» id («class ID  » of «class cwin» 1)",
    "make new «class CrTb» at end of every «class CrTb» of w with properties {«class URL »:(item 2 of argv)}",
    "end if",
    "set «class pidx» of w to 1",
    "end tell",
    "end timeout",
    "end run",
];

/// Whether the application at `installed` speaks Chromium's scripting
/// dictionary (a tab class with a `URL`).
#[cfg(target_os = "macos")]
fn speaks_chromium_tabs(installed: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(installed.join("Contents/Resources")) else {
        return false;
    };
    entries.flatten().any(|entry| {
        let path = entry.path();
        path.extension().is_some_and(|e| e == "sdef")
            && entry
                .metadata()
                .is_ok_and(|m| m.is_file() && m.len() <= MAX_SDEF_BYTES)
            && std::fs::read_to_string(&path)
                .is_ok_and(|text| CHROMIUM_TAB_MARKS.iter().all(|m| text.contains(m)))
    })
}

fn is_firefox(app: &BrowserApp) -> bool {
    app.target().is_some_and(|t| t.kind == BrowserKind::Firefox)
}

#[cfg(target_os = "macos")]
fn way(app: &BrowserApp, installed: &Path) -> Way {
    if is_firefox(app) {
        Way::Location
    } else if speaks_chromium_tabs(installed) {
        Way::ChromiumTab
    } else {
        Way::AppOnly
    }
}

#[cfg(not(target_os = "macos"))]
fn way(app: &BrowserApp, _installed: &Path) -> Way {
    if is_firefox(app) {
        Way::Argument
    } else {
        Way::AppOnly
    }
}

/// The command for `way`, and how far it opens the browser when it works.
#[cfg(target_os = "macos")]
fn command(way: Way, app: &BrowserApp, installed: &Path) -> (Command, Opened) {
    let script = |lines: &[&str]| {
        let mut cmd = Command::new(OSASCRIPT);
        for line in lines {
            cmd.arg("-e").arg(line);
        }
        cmd.arg(installed).arg(app.page);
        cmd
    };
    match way {
        Way::Location => (script(&LOCATION_SCRIPT), Opened::Page),
        Way::ChromiumTab => (script(&CHROMIUM_TAB_SCRIPT), Opened::Page),
        Way::AppOnly => (app_only(installed), Opened::Browser),
    }
}

/// The command for `way`, and how far it opens the browser when it works.
#[cfg(not(target_os = "macos"))]
fn command(way: Way, app: &BrowserApp, installed: &Path) -> (Command, Opened) {
    let mut cmd = crate::host_program::command(installed);
    match way {
        Way::Argument => {
            cmd.arg(app.page);
            (cmd, Opened::Page)
        }
        Way::AppOnly => (cmd, Opened::Browser),
    }
}

/// The command that only opens the application at `installed`.
#[cfg(target_os = "macos")]
fn app_only(installed: &Path) -> Command {
    let mut open = Command::new(OPEN);
    open.arg("-a").arg(installed);
    open
}

/// Outcome of running an `AppleScript` to open the browser's extensions page.
#[cfg(target_os = "macos")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ScriptOutcome {
    /// The script succeeded and opened the extensions page.
    Worked,
    /// Automation permission denied (`-1743`) or unsupported scripting; safe to
    /// fall back to `open -a` so the person can paste the address.
    FallbackToApp,
    /// User cancelled (e.g. Gatekeeper / `AppleEvent` `-128`), timed out, or the
    /// browser refused to launch; never re-trigger Gatekeeper via `open -a`.
    CancelledOrTimedOut,
}

/// Classifies non-zero `osascript` stderr into fallback vs cancel/timeout.
#[cfg(target_os = "macos")]
fn classify_script_stderr(stderr: &str) -> ScriptOutcome {
    let lower = stderr.to_ascii_lowercase();
    if stderr.contains("-128")
        || lower.contains("user cancel")
        || stderr.contains("-1712")
        || lower.contains("timed out")
    {
        return ScriptOutcome::CancelledOrTimedOut;
    }
    let fallback = stderr.contains("-1743")
        || lower.contains("not authorized")
        || lower.contains("not permitted to send apple events")
        || stderr.contains("-1708")
        || lower.contains("doesn't understand")
        || stderr.contains("-1728")
        || stderr.contains("-10006")
        || stderr.contains("-1700")
        || stderr.contains("-2740")
        || stderr.contains("-2741");
    if fallback {
        ScriptOutcome::FallbackToApp
    } else {
        ScriptOutcome::CancelledOrTimedOut
    }
}

/// Runs a script to its end within `deadline`, distinguishing success,
/// automation/scripting fallback, and user cancel or timeout.
#[cfg(target_os = "macos")]
fn run_script_with_deadline(mut cmd: Command, deadline: Duration) -> ScriptOutcome {
    let limits = anclav_host_program::RunLimits::new(deadline, 0, SCRIPT_STDERR_CAP);
    match anclav_host_program::run_bounded(&mut cmd, limits) {
        Ok(out) if out.status.success() => ScriptOutcome::Worked,
        Ok(out) => {
            let said = String::from_utf8_lossy(&out.stderr);
            eprintln!("anclav: the browser did not take the page: {}", said.trim());
            classify_script_stderr(&said)
        }
        Err(anclav_host_program::RunError::TimedOut) => {
            eprintln!("anclav: the browser did not take the page: timed out");
            ScriptOutcome::CancelledOrTimedOut
        }
        Err(err) => {
            eprintln!("anclav: the browser did not take the page: {err}");
            ScriptOutcome::FallbackToApp
        }
    }
}

/// Runs a script within [`SCRIPT_DEADLINE`].
#[cfg(target_os = "macos")]
fn run_script(cmd: Command) -> ScriptOutcome {
    run_script_with_deadline(cmd, SCRIPT_DEADLINE)
}

/// Opens `app`, installed at `installed`, at its extensions page if it can be
/// told to, else only the browser. «Page» only when the script that opens it
/// there worked.
pub fn open(app: &BrowserApp, installed: &Path, failed: impl Fn() -> CommandError) -> CommandResult<Opened> {
    let way = way(app, installed);
    let (cmd, opened) = command(way, app, installed);
    #[cfg(target_os = "macos")]
    if way != Way::AppOnly {
        let outcome = run_script(cmd);
        if outcome == ScriptOutcome::CancelledOrTimedOut {
            return Err(failed());
        }
        // Forward only when the script worked or hit an automation/scripting
        // fallback — never after Gatekeeper cancel or timeout.
        let forward = crate::host_program::launch_bounded(app_only(installed), OPEN_DEADLINE, &failed);
        return settle(opened, outcome, forward);
    }
    crate::host_program::launch(cmd, failed)?;
    Ok(opened)
}

/// How far the browser got opened, from the script outcome and whether bounded
/// `open -a` then brought it forward. The page is open once the script worked,
/// so a browser left behind is not a failure; on scripting fallback, opening
/// the browser alone succeeds or surfaces the error; cancel/timeout always
/// fails without falling back.
#[cfg(target_os = "macos")]
fn settle(opened: Opened, outcome: ScriptOutcome, forward: CommandResult<()>) -> CommandResult<Opened> {
    match (outcome, forward) {
        (ScriptOutcome::Worked, _) => Ok(opened),
        (ScriptOutcome::FallbackToApp, Ok(())) => Ok(Opened::Browser),
        (ScriptOutcome::FallbackToApp | ScriptOutcome::CancelledOrTimedOut, Err(e)) => Err(e),
        (ScriptOutcome::CancelledOrTimedOut, Ok(())) => {
            Err(CommandError::failed("browser launch cancelled or timed out"))
        }
    }
}

#[cfg(test)]
#[path = "browser_page_tests.rs"]
mod tests;
