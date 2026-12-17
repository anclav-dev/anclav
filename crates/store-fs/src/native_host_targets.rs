//! The browsers the session-transfer extension works in. A *target* is one
//! `NativeMessagingHosts` folder (a browser family reads its own, some read
//! another's: Opera reads Chrome's, Firefox's editions and Zen read Mozilla's);
//! a *browser* is an application the person has, its target, where it is
//! installed and its extensions page. Only browsers whose folder is known to be
//! read are listed (Chromium forks read `<user data dir>/NativeMessagingHosts`;
//! the rest as their projects document it). Left out: Floorp and Mullvad
//! Browser (no documented folder), Orion (no native messaging), Sidekick (gone).

/// Browser manifest schema flavour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowserKind {
    Chrome,
    Firefox,
}

/// One `NativeMessagingHosts` folder, relative to `$HOME`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HostTarget {
    pub id: &'static str,
    pub label: &'static str,
    pub kind: BrowserKind,
    pub rel_dir: &'static str,
    /// Written on every install; the others only when their browser is on
    /// this computer (its data folder exists, or the app asks for it).
    pub always: bool,
}

/// A target written only when its browser is here.
const fn tgt(id: &'static str, label: &'static str, kind: BrowserKind, rel_dir: &'static str) -> HostTarget {
    HostTarget {
        id,
        label,
        kind,
        rel_dir,
        always: false,
    }
}

/// A target written on every install (the four the helper always had).
const fn core(id: &'static str, label: &'static str, kind: BrowserKind, rel_dir: &'static str) -> HostTarget {
    HostTarget {
        always: true,
        ..tgt(id, label, kind, rel_dir)
    }
}

use BrowserKind::{Chrome as C, Firefox as F};

/// The folders browsers read, in display order (macOS).
#[cfg(target_os = "macos")]
pub const TARGETS: &[HostTarget] = &[
    core(
        "chrome",
        "Google Chrome",
        C,
        "Library/Application Support/Google/Chrome/NativeMessagingHosts",
    ),
    core(
        "brave",
        "Brave",
        C,
        "Library/Application Support/BraveSoftware/Brave-Browser/NativeMessagingHosts",
    ),
    core(
        "chromium",
        "Chromium",
        C,
        "Library/Application Support/Chromium/NativeMessagingHosts",
    ),
    core(
        "firefox",
        "Firefox",
        F,
        "Library/Application Support/Mozilla/NativeMessagingHosts",
    ),
    tgt(
        "chrome-beta",
        "Google Chrome Beta",
        C,
        "Library/Application Support/Google/Chrome Beta/NativeMessagingHosts",
    ),
    tgt(
        "chrome-dev",
        "Google Chrome Dev",
        C,
        "Library/Application Support/Google/Chrome Dev/NativeMessagingHosts",
    ),
    tgt(
        "chrome-canary",
        "Google Chrome Canary",
        C,
        "Library/Application Support/Google/Chrome Canary/NativeMessagingHosts",
    ),
    tgt(
        "edge",
        "Microsoft Edge",
        C,
        "Library/Application Support/Microsoft Edge/NativeMessagingHosts",
    ),
    tgt(
        "vivaldi",
        "Vivaldi",
        C,
        "Library/Application Support/Vivaldi/NativeMessagingHosts",
    ),
    tgt(
        "arc",
        "Arc",
        C,
        "Library/Application Support/Arc/User Data/NativeMessagingHosts",
    ),
    tgt(
        "thorium",
        "Thorium",
        C,
        "Library/Application Support/Thorium/NativeMessagingHosts",
    ),
    tgt(
        "librewolf",
        "LibreWolf",
        F,
        "Library/Application Support/LibreWolf/NativeMessagingHosts",
    ),
    tgt(
        "tor",
        "Tor Browser",
        F,
        "Library/Application Support/TorBrowser-Data/Browser/Mozilla/NativeMessagingHosts",
    ),
];

/// The folders browsers read, in display order (Linux).
#[cfg(not(target_os = "macos"))]
pub const TARGETS: &[HostTarget] = &[
    core(
        "chrome",
        "Google Chrome",
        C,
        ".config/google-chrome/NativeMessagingHosts",
    ),
    core(
        "brave",
        "Brave",
        C,
        ".config/BraveSoftware/Brave-Browser/NativeMessagingHosts",
    ),
    core("chromium", "Chromium", C, ".config/chromium/NativeMessagingHosts"),
    core("firefox", "Firefox", F, ".mozilla/native-messaging-hosts"),
    tgt(
        "chrome-beta",
        "Google Chrome Beta",
        C,
        ".config/google-chrome-beta/NativeMessagingHosts",
    ),
    tgt(
        "chrome-dev",
        "Google Chrome Dev",
        C,
        ".config/google-chrome-unstable/NativeMessagingHosts",
    ),
    tgt(
        "edge",
        "Microsoft Edge",
        C,
        ".config/microsoft-edge/NativeMessagingHosts",
    ),
    tgt("vivaldi", "Vivaldi", C, ".config/vivaldi/NativeMessagingHosts"),
    tgt("thorium", "Thorium", C, ".config/thorium/NativeMessagingHosts"),
    tgt("librewolf", "LibreWolf", F, ".librewolf/native-messaging-hosts"),
    tgt("waterfox", "Waterfox", F, ".waterfox/native-messaging-hosts"),
];

#[cfg(test)]
#[path = "native_host_targets_tests.rs"]
mod tests;
