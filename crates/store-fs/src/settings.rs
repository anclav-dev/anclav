//! The person's settings (`settings.json` in the data directory): how long
//! connection logs are kept, whether agent apps get ssh `Host` entries, the app's language, the shortcuts the person rebound, the
//! terminal's settings, the sizes they gave the browser's and the terminal's
//! windows, and whether harnesses update on their own.
//! Missing fields read as their defaults and unknown ones are ignored, so an
//! older file keeps working.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

use anclav_domain::EntryRoute;
use serde::{Deserialize, Serialize};

use crate::json;
use crate::layout::Layout;
pub use crate::settings_file::SettingsUnreadable;
pub use crate::settings_idle::IdleSettings;
use crate::store_settings::SecretStoreSettings;
use crate::telemetry_settings::TelemetrySettings;
use crate::terminal_settings::TerminalSettings;

type Result<T> = std::result::Result<T, anclav_app::AdapterError>;

const SETTINGS_FILE: &str = "settings.json";
/// Held while the settings change (`FsSettings::update`).
const LOCK_FILE: &str = "settings.lock";
/// A week of connections: enough to look back on, not a history.
const DEFAULT_LOG_DAYS: u32 = 7;
/// Default per-file connection log rotation limit in MiB (two files per stream = 10 MiB).
pub const DEFAULT_LOG_FILE_MIB: u32 = 5;
/// Smallest configurable per-file connection log limit in MiB.
pub const MIN_LOG_FILE_MIB: u32 = 1;
/// Largest configurable per-file connection log limit in MiB.
pub const MAX_LOG_FILE_MIB: u32 = 250;

/// Clamps a per-file connection log limit in MiB into the supported range (`1..=250`).
#[must_use]
pub const fn normalize_log_file_mib(mib: u32) -> u32 {
    if mib < MIN_LOG_FILE_MIB {
        MIN_LOG_FILE_MIB
    } else if mib > MAX_LOG_FILE_MIB {
        MAX_LOG_FILE_MIB
    } else {
        mib
    }
}

const fn default_log_file_mib() -> u32 {
    DEFAULT_LOG_FILE_MIB
}
/// Default root interface font size in pixels (+1pt over the browser's 16 px).
pub const DEFAULT_UI_SIZE: u8 = 17;
/// Smallest root interface font size offered in Settings → Appearance.
pub const UI_SIZE_MIN: u8 = 14;
/// Largest root interface font size offered in Settings → Appearance.
pub const UI_SIZE_MAX: u8 = 20;

/// Clamps an interface font size into the supported range (`14..=20`).
#[must_use]
pub const fn normalize_ui_size(size: u8) -> u8 {
    if size < UI_SIZE_MIN {
        UI_SIZE_MIN
    } else if size > UI_SIZE_MAX {
        UI_SIZE_MAX
    } else {
        size
    }
}

const fn default_ui_size() -> u8 {
    DEFAULT_UI_SIZE
}

/// The app's interface language.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    En,
    Ru,
    Zh,
    Ja,
    Ko,
    Es,
}

/// Returned when a string is not one of [`Language::ALL`].
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unsupported interface language: {0:?}")]
pub struct ParseLanguageError(String);

impl Language {
    /// Every interface language the app supports.
    pub const ALL: [Self; 6] = [Self::En, Self::Ru, Self::Zh, Self::Ja, Self::Ko, Self::Es];

    /// The lowercase ISO 639-1 code stored in `settings.json` and sent over IPC.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Ru => "ru",
            Self::Zh => "zh",
            Self::Ja => "ja",
            Self::Ko => "ko",
            Self::Es => "es",
        }
    }
}

impl std::fmt::Display for Language {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl std::str::FromStr for Language {
    type Err = ParseLanguageError;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|lang| lang.as_str() == s)
            .ok_or_else(|| ParseLanguageError(s.to_owned()))
    }
}

/// Where the guest image is downloaded from (ADR 0027): an address of the
/// person's, or none for the one built into the app; `proxy` carries the
/// downloads when set (no page offers it yet: they go direct).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ImageSource {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proxy: Option<String>,
}

/// How `anclav` alerts the person when an agent asks for a computer tool.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ToolAskAlert {
    #[default]
    Notify,
    Focus,
    Both,
}

/// A window's size, in points.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowSize {
    pub width: u32,
    pub height: u32,
}

/// A window's size and where its top left corner is on the screens, in points.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowFrame {
    pub width: u32,
    pub height: u32,
    pub x: i32,
    pub y: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "the person's independent switches, as the settings file keeps them"
)]
pub struct Settings {
    /// Connection logs last written longer ago than this are removed.
    pub connection_log_days: u32,
    /// Per-file connection log rotation limit in MiB (`1..=250`, default `5`).
    #[serde(default = "default_log_file_mib")]
    pub connection_log_file_mib: u32,
    /// Agent apps reach the machines by name: a `Host` entry per profile in a file
    /// the person's ssh config includes.
    pub ssh_config: bool,
    /// Keep stopped local machines off when an SSH client connects via `anclav proxy`;
    /// OFF by default (existing wake-on-SSH behavior).
    #[serde(default)]
    pub ssh_no_autostart: bool,
    /// The app's language as the person picked it; none: English.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<Language>,
    /// Keyboard shortcuts the person rebound: an action's id → its shortcut.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub keybindings: BTreeMap<String, String>,
    /// Root interface font size in pixels (`14..=20`, default `17`).
    #[serde(default = "default_ui_size")]
    pub ui_size: u8,
    /// Images nothing needs any more are removed after an import (and at the
    /// app's start).
    pub remove_old_images: bool,
    /// What machines nobody uses do.
    pub idle: IdleSettings,
    /// The size the person last gave a profile's browser window.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub browser_window: Option<WindowSize>,
    pub terminal: TerminalSettings,
    /// The size the person last gave a profile's terminal window.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub terminal_window: Option<WindowSize>,
    /// Where the person last left a profile's process monitor window, and its size.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub process_window: Option<WindowFrame>,
    /// Where the profiles' secrets are kept (ADR 0021).
    pub secrets: SecretStoreSettings,
    /// After a machine starts, its harnesses the catalog has newer are updated
    /// (ADR 0011).
    pub update_harnesses: bool,
    /// Where the guest image is downloaded from (ADR 0027).
    pub image_source: ImageSource,
    /// The app's icon in the menu bar, with the machines' load when opened.
    pub menu_bar_icon: bool,
    /// Global default entry hop hiding this computer's IP from exit proxy providers (ADR 0029); OFF by default.
    #[serde(default, skip_serializing_if = "EntryRoute::is_off")]
    pub default_entry: EntryRoute,
    /// Strips EXIF, PNG text/time, and Office author metadata from supported files
    /// uploaded into a machine; OFF by default.
    pub strip_upload_metadata: bool,
    /// Opt-in host-side MCP server (`anclav mcp`) over stdio; OFF by default and
    /// never exposed inside guest VMs.
    #[serde(default)]
    pub mcp_enabled: bool,
    /// Automatically download newer local guest images when found.
    #[serde(default)]
    pub auto_update_images: bool,
    /// Automatically install newer server parts on ready remote servers when checked.
    #[serde(default)]
    pub auto_update_server_parts: bool,
    /// Opt-in anonymous usage telemetry (strictly OFF by default).
    #[serde(default)]
    pub telemetry: TelemetrySettings,
    /// How `anclav` alerts the person when an agent asks for a computer tool.
    #[serde(default)]
    pub tool_ask_alert: ToolAskAlert,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            connection_log_days: DEFAULT_LOG_DAYS,
            connection_log_file_mib: DEFAULT_LOG_FILE_MIB,
            ssh_config: false,
            ssh_no_autostart: false,
            language: None,
            keybindings: BTreeMap::new(),
            ui_size: DEFAULT_UI_SIZE,
            remove_old_images: true,
            idle: IdleSettings::default(),
            browser_window: None,
            terminal: TerminalSettings::default(),
            terminal_window: None,
            process_window: None,
            secrets: SecretStoreSettings::default(),
            update_harnesses: true,
            menu_bar_icon: true,
            image_source: ImageSource::default(),
            default_entry: EntryRoute::Off,
            strip_upload_metadata: false,
            mcp_enabled: false,
            auto_update_images: false,
            auto_update_server_parts: false,
            telemetry: TelemetrySettings::default(),
            tool_ask_alert: ToolAskAlert::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct FileStamp {
    dev: u64,
    ino: u64,
    len: u64,
    modified: Option<SystemTime>,
}

impl FileStamp {
    fn of(meta: &std::fs::Metadata) -> Self {
        use std::os::unix::fs::MetadataExt;
        Self {
            dev: meta.dev(),
            ino: meta.ino(),
            len: meta.len(),
            modified: meta.modified().ok(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct FsSettings {
    layout: Layout,
    cache: Arc<Mutex<Option<(FileStamp, Settings)>>>,
}

impl FsSettings {
    pub fn new(layout: Layout) -> Self {
        Self {
            layout,
            cache: Arc::new(Mutex::new(None)),
        }
    }

    /// The saved settings, or the defaults before anything was saved.
    /// Reuses an in-memory copy while `(dev, ino, len, mtime)` is unchanged,
    /// so external writes (e.g. from the CLI) are observed immediately.
    /// A file that exists but cannot be read or parsed is
    /// [`SettingsUnreadable`], never the defaults (which have no entry hop).
    pub fn load(&self) -> Result<Settings> {
        let path = self.path();
        let meta = match std::fs::metadata(&path) {
            Ok(meta) => meta,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                *self.cache.lock().unwrap_or_else(PoisonError::into_inner) = None;
                let mut s = Settings::default();
                s.terminal = s.terminal.normalized();
                return Ok(s);
            }
            Err(e) => return Err(Box::new(SettingsUnreadable::io(&path, &e))),
        };
        let stamp = FileStamp::of(&meta);
        if let Some((cached_stamp, cached)) =
            self.cache.lock().unwrap_or_else(PoisonError::into_inner).as_ref()
            && *cached_stamp == stamp
        {
            return Ok(cached.clone());
        }
        let bytes = std::fs::read(&path).map_err(|e| SettingsUnreadable::io(&path, &e))?;
        let mut s: Settings = match serde_json::from_slice(&bytes) {
            Ok(s) => s,
            // A newer anclav's settings (a value this copy does not know) are
            // not damaged: say so, never suggest removing them.
            Err(e) => match crate::data_format::newer(self.layout.home()) {
                Some(newer) => return Err(Box::new(newer)),
                None => return Err(Box::new(SettingsUnreadable::damaged(&path, &bytes, &e))),
            },
        };
        s.terminal = s.terminal.normalized();
        s.ui_size = normalize_ui_size(s.ui_size);
        *self.cache.lock().unwrap_or_else(PoisonError::into_inner) = Some((stamp, s.clone()));
        Ok(s)
    }

    /// The settings file, for those that follow its changes.
    pub fn path(&self) -> std::path::PathBuf {
        self.layout.home().join(SETTINGS_FILE)
    }

    /// Changes the settings under a lock the app and the command line both take:
    /// only `change` applies, over what the other saved meanwhile.
    pub fn update(&self, change: impl FnOnce(&mut Settings)) -> Result<Settings> {
        let _held = json::hold(&self.layout.home().join(LOCK_FILE), false)?;
        let mut s = self.load()?;
        crate::data_format::admit(self.layout.home())?;

        change(&mut s);
        s.ui_size = normalize_ui_size(s.ui_size);
        let path = self.path();
        json::write(&path, &s)?;
        // On the disk before anything relies on it (a move removes old copies next).
        std::fs::File::open(self.layout.home())?.sync_all()?;
        let cached = std::fs::metadata(&path).ok().map(|meta| {
            let mut norm = s.clone();
            norm.terminal = norm.terminal.normalized();
            (FileStamp::of(&meta), norm)
        });
        *self.cache.lock().unwrap_or_else(PoisonError::into_inner) = cached;
        Ok(s)
    }
}

#[cfg(test)]
#[path = "settings_tests.rs"]
mod tests;
