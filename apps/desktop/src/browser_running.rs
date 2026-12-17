//! When an installed browser was started, if it runs now: its extension talks
//! to anclav at the browser's start and hourly after, so a browser that has
//! run a while without a word has lost it, while one that has not run is only
//! unused (`browser_transfer::SeenView`).
//!
//! macOS: the workspace's running applications, matched by bundle path.
//! Elsewhere it is not known (`None`): Flatpak and Snap run a browser under
//! other programs, so its process says little about the install found.

use std::path::Path;

/// The start of the running copy of the browser installed at `installed`, in
/// Unix seconds; `None` when it does not run, or it is not known.
#[cfg(target_os = "macos")]
pub fn started_unix(installed: &Path) -> Option<u64> {
    use std::time::Duration;

    use objc2_app_kit::NSWorkspace;

    let want = installed.canonicalize().ok()?;
    NSWorkspace::sharedWorkspace()
        .runningApplications()
        .iter()
        .filter(|app| !app.isTerminated())
        .filter(|app| {
            app.bundleURL().and_then(|url| url.path()).is_some_and(|path| {
                Path::new(&path.to_string())
                    .canonicalize()
                    .is_ok_and(|p| p == want)
            })
        })
        .filter_map(|app| app.launchDate())
        // A date before 1970 or past reckoning is no start to go by.
        .filter_map(|date| Duration::try_from_secs_f64(date.timeIntervalSince1970()).ok())
        // The earliest copy; whole seconds are enough here.
        .map(|start| start.as_secs())
        .min()
}

/// Not known off macOS (module notes).
#[cfg(not(target_os = "macos"))]
pub fn started_unix(_installed: &Path) -> Option<u64> {
    None
}

/// How often the extension talks while its browser runs (`update.js`).
const TALKS_EVERY_SECS: u64 = 60 * 60;
/// Room for a talk that comes late: a computer asleep holds the hourly one
/// back until it wakes.
const LATE_TALK_SECS: u64 = 60 * 60;
/// How long a browser just started is given to say it is there.
const START_GRACE_SECS: u64 = 10 * 60;

/// A browser installed here, and since when it runs if it does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Found {
    pub installed: bool,
    pub started_unix: Option<u64>,
}

impl Found {
    /// The browser installed at `installed`, with its running copy's start.
    pub fn at(installed: &Path) -> Self {
        Self {
            installed: true,
            started_unix: started_unix(installed),
        }
    }
}

/// Whether the extension, last heard at `seen_unix` (kept at most
/// `CONTACT_REFRESH_SECS` stale), stayed silent while its browser ran: it was
/// due at the browser's start and every hour since. A browser that does not
/// run, or is not known to, never counts: it is only unused.
pub fn silent_while_open(seen_unix: u64, started_unix: Option<u64>, now_unix: u64) -> bool {
    use anclav_store_fs::native_host::CONTACT_REFRESH_SECS;

    started_unix.is_some_and(|start| {
        let due = start.max(now_unix.saturating_sub(TALKS_EVERY_SECS + LATE_TALK_SECS));
        now_unix.saturating_sub(start) >= START_GRACE_SECS
            && seen_unix.saturating_add(CONTACT_REFRESH_SECS) < due
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_800_000_000;
    const HOUR: u64 = 60 * 60;

    #[test]
    fn a_browser_that_does_not_run_is_only_unused() {
        assert!(!silent_while_open(NOW - 30 * 24 * HOUR, None, NOW));
    }

    #[test]
    fn a_browser_open_a_while_without_a_word_has_lost_its_extension() {
        // Started two days after the last word, open for an hour: no word at its start.
        assert!(silent_while_open(NOW - 2 * 24 * HOUR, Some(NOW - HOUR), NOW));
        // Open for a day, last word four hours ago: the hourly ones stopped.
        assert!(silent_while_open(NOW - 4 * HOUR, Some(NOW - 24 * HOUR), NOW));
        // Firefox drops a temporary add-on when it quits: the same after a restart.
        assert!(silent_while_open(NOW - 3 * HOUR, Some(NOW - 20 * 60), NOW));
    }

    #[test]
    fn a_browser_whose_extension_talks_as_it_should_is_not_silent() {
        // Just started: its first word may not be in yet.
        assert!(!silent_while_open(NOW - 2 * 24 * HOUR, Some(NOW - 5 * 60), NOW));
        // Talked at its start, the kept time an hour stale at most.
        assert!(!silent_while_open(NOW - 2 * HOUR + 60, Some(NOW - HOUR), NOW));
        // Open for days: the kept time up to two hours old, one late talk on top.
        assert!(!silent_while_open(NOW - 3 * HOUR, Some(NOW - 5 * 24 * HOUR), NOW));
    }
}
