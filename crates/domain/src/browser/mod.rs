//! The profile's browser (ADR 0009, 0013): the device it shows (`persona`, its
//! settings and what it resolves to on a machine), the pages it opens, and the
//! cookies that go in and out of it.

mod addons;
mod cookie_bundle;
mod cookies;
mod data;
mod draws;
mod fonts;
mod geometry;
mod persona;
mod persona_ops;
mod place;
mod resolve;
mod resolve_place;
mod resolve_system;
mod settings;
mod systems;
mod tab_list;
mod tab_sleeper;
mod tables;
mod tabs;
mod webgl;
mod xpi;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::files::{FileError, GuestPath};

pub use addons::{
    ADDON_BYTES_MAX, ADDON_CHUNK_BYTES, ADDON_FILES_MAX, ADDON_UNPACKED_MAX, ADDONS_MAX, AddonAnswer,
    AddonAsk, AddonError, AddonId, AddonManifest, BROWSER_ADDONS_DIR, BUNDLED_UBLOCK_DIR, BrowserAddon,
    is_sha256_hex, manifest_gecko_id, parse_amo_slug, parse_manifest, sha256_hex,
    validate_archive_entry_path,
};
pub use cookie_bundle::{
    BrowserDeviceSnapshot, COOKIE_DOMAINS_SUMMARY_MAX, CookieDomainCount, CookieExportFormat,
    CookieImportFormat, ImportedFingerprint, ParsedCookieImport, SESSION_BUNDLE_VERSION,
    count_expired_cookies, exclude_cookies_by_domains, filter_cookies_by_domains, format_cookie_export,
    format_device_snapshot_json, normalize_cookie_domain, parse_cookie_import, summarize_cookie_domains,
    summarize_cookie_domains_full,
};
pub use cookies::{
    COOKIE_BYTES_MAX, COOKIES_MAX, Cookie, CookieError, CookieFileError, CookieFormat, Cookies, SameSite,
    cookie_file, parse_cookies,
};
pub use data::{ClearKind, DataAnswer, DataAsk, DataRefusal};
pub use fonts::{FontStatus, font_families, shown_on};
pub use geometry::{Density, Desktop, Geometry};
pub use persona::{
    BrowserChange, BrowserPersona, PERSONA_RESOLVER, PersonaError, SCREENS, ScreenError, screens_of,
};
pub use place::{
    GEO_JITTER_MAX_KM, jitter_place, place_for_country, primary_locale_for_country,
    primary_timezone_for_country,
};
pub use resolve::{BrowserFinding, BrowserSetting, Finding, Level, Resolution};
pub use settings::{
    BrowserOs, BrowserTheme, CORES_MAX, FontGroups, FontSystem, GeoPoint, LANGUAGES_MAX, LanguageTag,
    Languages, MEDIA_MAX, Media, Noise, NoisePreset, START_PAGES_MAX, Setting, SettingError, Voices,
    WebGlPair, WebRtc,
};
pub use tab_list::{
    TAB_LIST_FILES, TAB_LIST_HOST, TAB_LIST_HOST_DIRS, TAB_LIST_HOST_FILE, TAB_LIST_HOST_PATH, TAB_LIST_ID,
    TAB_LIST_REL_DIR, tab_list_background_js, tab_list_host_json, tab_list_manifest_json,
};
pub use tab_sleeper::{
    DISCARDED_TAB_USER_CHROME_CSS, LEGACY_TAB_SLEEPER_REL_DIR, TAB_SLEEPER_FILES, TAB_SLEEPER_REL_DIR,
    TAB_SLEEPER_USER_CHROME_PREF, tab_sleeper_background_js, tab_sleeper_manifest_json,
};
pub use tables::{WEBGL_PAIRS, webgl_pairs, zone_place};
pub use tabs::{
    BrowserTab, BrowserTabs, ICON_KEY_LEN, IconKey, SentTab, TAB_ICON_MAX, TAB_ICONS_MAX, TAB_TITLE_MAX,
    TAB_URL_MAX, TABS_MAX, TABS_TOTAL_MAX, TabIcon, TabIconError, TabsReceiver, TabsSender, TabsUpdate,
};
pub use xpi::{extract_xpi, inspect_xpi};

#[derive(Debug, Error, PartialEq, Eq)]
#[error("a page to open must be an http or https address of at most 8000 plain characters")]
pub struct UrlError;

const URL_MAX: usize = 8000;

/// A page for the browser to open (an agent's sign-in link): http or https, no
/// spaces or control characters, so it is one argument and never an option.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct BrowserUrl(String);

impl BrowserUrl {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for BrowserUrl {
    type Error = UrlError;
    fn try_from(s: String) -> Result<Self, UrlError> {
        let scheme_ok = ["http://", "https://"].iter().any(|p| {
            s.len() > p.len() && s.is_char_boundary(p.len()) && s[..p.len()].eq_ignore_ascii_case(p)
        });
        let plain = s.bytes().all(|b| b.is_ascii_graphic());
        if scheme_ok && plain && s.len() <= URL_MAX {
            Ok(Self(s))
        } else {
            Err(UrlError)
        }
    }
}

impl From<BrowserUrl> for String {
    fn from(u: BrowserUrl) -> Self {
        u.0
    }
}

/// What the browser is asked to show: a web page, or the machine's own page
/// that lays what the browser shows of itself beside what the persona says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum BrowserPage {
    Web(BrowserUrl),
    Check,
}

/// How [`BrowserPage::Check`] is named: never a web address.
const CHECK_PAGE: &str = "check";

impl TryFrom<String> for BrowserPage {
    type Error = UrlError;
    fn try_from(s: String) -> Result<Self, UrlError> {
        if s == CHECK_PAGE {
            Ok(Self::Check)
        } else {
            BrowserUrl::try_from(s).map(Self::Web)
        }
    }
}

impl From<BrowserPage> for String {
    fn from(p: BrowserPage) -> Self {
        match p {
            BrowserPage::Web(u) => u.into(),
            BrowserPage::Check => CHECK_PAGE.to_owned(),
        }
    }
}

impl From<BrowserUrl> for BrowserPage {
    fn from(u: BrowserUrl) -> Self {
        Self::Web(u)
    }
}

/// Why the browser failed, as a code: its own words may quote a page.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BrowserFault {
    /// It failed or stopped as it started (its words say how).
    #[default]
    Failed,
    /// It did not start, or take pages, within its limit.
    TimedOut,
    /// The machine started without the browser's layer (ADR 0018).
    NotInstalled,
}

/// What every session's `BROWSER` names: the machine's page opener, which hands a
/// page to the profile's browser (installed by the image).
pub const BROWSER_OPENER: &str = "/usr/local/bin/x-www-browser";

/// The browser's data in the machine (its profile: sign-ins, cookies, history),
/// under the user's home.
pub const BROWSER_DATA_DIR: &str = ".local/share/browser";

/// [`BROWSER_DATA_DIR`] in `home`.
pub fn browser_data_in(home: &GuestPath) -> Result<GuestPath, FileError> {
    GuestPath::try_from(format!(
        "{}/{BROWSER_DATA_DIR}",
        home.as_str().trim_end_matches('/')
    ))
}

/// The X display of the profile's browser (its display server, while it runs).
pub const BROWSER_DISPLAY: &str = ":1";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_web_addresses_are_opened() {
        for ok in ["https://claude.ai/oauth?x=1&y=%20", "HTTP://localhost:1455/cb"] {
            assert!(BrowserUrl::try_from(ok.to_owned()).is_ok(), "{ok}");
        }
        for bad in [
            "--profile=/x",
            "file:///etc/passwd",
            "https://a b",
            "https://",
            "javascript:alert(1)",
        ] {
            assert_eq!(BrowserUrl::try_from(bad.to_owned()), Err(UrlError), "{bad}");
        }
    }

    #[test]
    fn a_page_is_a_web_address_or_the_check_page() {
        let web: BrowserPage = serde_json::from_str("\"https://x.example/\"").unwrap();
        assert!(matches!(web, BrowserPage::Web(_)));
        let check: BrowserPage = serde_json::from_str("\"check\"").unwrap();
        assert_eq!(check, BrowserPage::Check);
        assert_eq!(serde_json::to_string(&check).unwrap(), "\"check\"");
        assert!(serde_json::from_str::<BrowserPage>("\"file:///x\"").is_err());
    }
}
