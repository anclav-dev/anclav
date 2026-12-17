//! The browser applications the session-transfer extension works in: each
//! one's target (`native_host_targets.rs`), where it is installed, how its
//! executable is told apart and its extensions page.

use std::path::{Component, Path};

use super::targets::{HostTarget, TARGETS};

/// One browser application.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BrowserApp {
    pub id: &'static str,
    pub label: &'static str,
    /// Its target on macOS and on Linux (`""`: not on that system).
    targets: (&'static str, &'static str),
    /// Application bundles in `/Applications` or `~/Applications`.
    pub mac_bundles: &'static [&'static str],
    /// Program names on `PATH` (Linux).
    pub programs: &'static [&'static str],
    /// Its `.desktop` entries, for its icon (Linux).
    pub desktop_entries: &'static [&'static str],
    /// Folder or file names in its executable's path that tell it apart (Linux).
    pub exe_marks: &'static [&'static str],
    /// Its extensions page.
    pub page: &'static str,
}

impl BrowserApp {
    /// Its target on this system (`None`: it does not run here).
    #[must_use]
    pub fn target(&self) -> Option<&'static HostTarget> {
        let id = if cfg!(target_os = "macos") {
            self.targets.0
        } else {
            self.targets.1
        };
        TARGETS.iter().find(|t| !id.is_empty() && t.id == id)
    }
}

const CHROME_PAGE: &str = "chrome://extensions";
const FIREFOX_PAGE: &str = "about:debugging#/runtime/this-firefox";

type Names = &'static [&'static str];

/// Where a browser is on Linux: its programs, `.desktop` entries and the names
/// in its executable's path.
const fn lx(programs: Names, desktop_entries: Names, exe_marks: Names) -> (Names, Names, Names) {
    (programs, desktop_entries, exe_marks)
}

const NOT_ON_LINUX: (Names, Names, Names) = (&[], &[], &[]);

const fn app(
    id: &'static str,
    label: &'static str,
    targets: (&'static str, &'static str),
    mac_bundles: Names,
    linux: (Names, Names, Names),
    page: &'static str,
) -> BrowserApp {
    BrowserApp {
        id,
        label,
        targets,
        mac_bundles,
        programs: linux.0,
        desktop_entries: linux.1,
        exe_marks: linux.2,
        page,
    }
}

/// Every browser, in display order. An executable's path is matched in this
/// order, so a more specific one comes first (Chrome Beta before Chrome).
pub const BROWSER_APPS: &[BrowserApp] = &[
    app(
        "chrome-beta",
        "Google Chrome Beta",
        ("chrome-beta", "chrome-beta"),
        &["Google Chrome Beta.app"],
        lx(&["google-chrome-beta"], &["google-chrome-beta"], &["chrome-beta"]),
        CHROME_PAGE,
    ),
    app(
        "chrome-dev",
        "Google Chrome Dev",
        ("chrome-dev", "chrome-dev"),
        &["Google Chrome Dev.app"],
        lx(
            &["google-chrome-unstable"],
            &["google-chrome-unstable"],
            &["chrome-unstable"],
        ),
        CHROME_PAGE,
    ),
    app(
        "chrome-canary",
        "Google Chrome Canary",
        ("chrome-canary", ""),
        &["Google Chrome Canary.app"],
        NOT_ON_LINUX,
        CHROME_PAGE,
    ),
    app(
        "chrome",
        "Google Chrome",
        ("chrome", "chrome"),
        &["Google Chrome.app"],
        lx(
            &["google-chrome", "google-chrome-stable"],
            &["google-chrome"],
            &["chrome"],
        ),
        CHROME_PAGE,
    ),
    app(
        "brave",
        "Brave",
        ("brave", "brave"),
        &["Brave Browser.app"],
        lx(
            &["brave-browser", "brave"],
            &["brave-browser", "com.brave.Browser"],
            &["brave", "brave-browser"],
        ),
        "brave://extensions",
    ),
    app(
        "chromium",
        "Chromium",
        ("chromium", "chromium"),
        &["Chromium.app"],
        lx(
            &["chromium", "chromium-browser", "ungoogled-chromium"],
            &["chromium", "chromium-browser"],
            &["chromium", "chromium-browser"],
        ),
        CHROME_PAGE,
    ),
    app(
        "edge",
        "Microsoft Edge",
        ("edge", "edge"),
        &["Microsoft Edge.app"],
        lx(
            &["microsoft-edge", "microsoft-edge-stable"],
            &["microsoft-edge"],
            &["msedge"],
        ),
        "edge://extensions",
    ),
    app(
        "vivaldi",
        "Vivaldi",
        ("vivaldi", "vivaldi"),
        &["Vivaldi.app"],
        lx(
            &["vivaldi", "vivaldi-stable"],
            &["vivaldi-stable"],
            &["vivaldi", "vivaldi-bin"],
        ),
        "vivaldi://extensions",
    ),
    app(
        "opera",
        "Opera",
        ("chrome", ""),
        &["Opera.app"],
        NOT_ON_LINUX,
        "opera://extensions",
    ),
    app(
        "opera-gx",
        "Opera GX",
        ("chrome", ""),
        &["Opera GX.app"],
        NOT_ON_LINUX,
        "opera://extensions",
    ),
    app(
        "arc",
        "Arc",
        ("arc", ""),
        &["Arc.app"],
        NOT_ON_LINUX,
        "arc://extensions",
    ),
    app(
        "thorium",
        "Thorium",
        ("thorium", "thorium"),
        &["Thorium.app"],
        lx(
            &["thorium-browser", "thorium"],
            &["thorium-browser"],
            &["thorium"],
        ),
        CHROME_PAGE,
    ),
    app(
        "firefox-dev",
        "Firefox Developer Edition",
        ("firefox", "firefox"),
        &["Firefox Developer Edition.app"],
        lx(
            &["firefox-developer-edition"],
            &["firefox-developer-edition"],
            &["firefox-developer-edition"],
        ),
        FIREFOX_PAGE,
    ),
    app(
        "firefox-nightly",
        "Firefox Nightly",
        ("firefox", "firefox"),
        &["Firefox Nightly.app"],
        lx(&["firefox-nightly"], &["firefox-nightly"], &["firefox-nightly"]),
        FIREFOX_PAGE,
    ),
    app(
        "firefox",
        "Firefox",
        ("firefox", "firefox"),
        &["Firefox.app"],
        lx(&["firefox"], &["firefox", "org.mozilla.firefox"], &["firefox"]),
        FIREFOX_PAGE,
    ),
    app(
        "zen",
        "Zen",
        ("firefox", "firefox"),
        &["Zen.app", "Zen Browser.app"],
        lx(
            &["zen-browser", "zen"],
            &["zen", "zen-browser", "app.zen_browser.zen"],
            &["zen-browser", "zen"],
        ),
        FIREFOX_PAGE,
    ),
    app(
        "librewolf",
        "LibreWolf",
        ("librewolf", "librewolf"),
        &["LibreWolf.app"],
        lx(
            &["librewolf"],
            &["librewolf", "io.gitlab.librewolf-community"],
            &["librewolf"],
        ),
        FIREFOX_PAGE,
    ),
    app(
        "waterfox",
        "Waterfox",
        ("firefox", "waterfox"),
        &["Waterfox.app"],
        lx(&["waterfox"], &["waterfox"], &["waterfox"]),
        FIREFOX_PAGE,
    ),
    app(
        "tor",
        "Tor Browser",
        ("tor", ""),
        &["Tor Browser.app"],
        NOT_ON_LINUX,
        FIREFOX_PAGE,
    ),
];

/// The browser `id`, when it runs on this system.
#[must_use]
pub fn browser_app(id: &str) -> Option<&'static BrowserApp> {
    BROWSER_APPS.iter().find(|a| a.id == id && a.target().is_some())
}

/// The browser whose executable is at `exe` (the native host's parent), told
/// by a whole name in its path: the bundle on macOS, a folder or file on Linux.
#[must_use]
pub fn browser_of_exe(exe: &Path) -> Option<&'static BrowserApp> {
    let names: Vec<&str> = exe
        .components()
        .filter_map(|c| match c {
            Component::Normal(n) => n.to_str(),
            _ => None,
        })
        .collect();
    BROWSER_APPS.iter().filter(|a| a.target().is_some()).find(|a| {
        let marks = if cfg!(target_os = "macos") {
            a.mac_bundles
        } else {
            a.exe_marks
        };
        marks.iter().any(|m| names.contains(m))
    })
}
