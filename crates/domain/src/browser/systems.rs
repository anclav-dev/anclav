//! The systems a browser may claim (ADR 0013): Linux, what the machine is, or
//! Windows or macOS, whose fonts come from the person; and the WebGL pairs
//! recorded on each.

use serde::{Deserialize, Serialize};

use super::settings::SettingError;
use super::tables::webgl_pairs;

/// The system the browser says it runs on. «Auto» is Linux, what the machine
/// is; Windows and macOS are claims, each with its own user agent, screens,
/// WebGL pairs, fonts, voices and device names.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BrowserOs {
    #[default]
    Linux,
    Windows,
    #[serde(rename = "macos")]
    MacOs,
}

impl BrowserOs {
    pub const ALL: [Self; 3] = [Self::Linux, Self::Windows, Self::MacOs];

    /// As the command line and the stored files name it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Linux => "linux",
            Self::Windows => "windows",
            Self::MacOs => "macos",
        }
    }

    /// The system whose fonts the person gives; none for Linux, whose fonts the
    /// browser's layer carries.
    pub const fn fonts(self) -> Option<FontSystem> {
        match self {
            Self::Linux => None,
            Self::Windows => Some(FontSystem::Windows),
            Self::MacOs => Some(FontSystem::MacOs),
        }
    }
}

/// A system whose fonts come from the person: their own Windows fonts, or this
/// computer's when it is a Mac (ADR 0013). Never shipped, never fetched.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FontSystem {
    Windows,
    #[serde(rename = "macos")]
    MacOs,
}

impl FontSystem {
    pub const ALL: [Self; 2] = [Self::Windows, Self::MacOs];

    pub const fn os(self) -> BrowserOs {
        match self {
            Self::Windows => BrowserOs::Windows,
            Self::MacOs => BrowserOs::MacOs,
        }
    }

    pub const fn name(self) -> &'static str {
        self.os().name()
    }
}

/// A WebGL vendor and renderer, only as Firefox reports them on a machine
/// recorded for one of the systems.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "RawPair")]
pub struct WebGlPair {
    vendor: String,
    renderer: String,
}

#[derive(Deserialize)]
struct RawPair {
    vendor: String,
    renderer: String,
}

impl WebGlPair {
    pub fn new(vendor: &str, renderer: &str) -> Result<Self, SettingError> {
        if BrowserOs::ALL
            .iter()
            .any(|os| webgl_pairs(*os).any(|p| p == (vendor, renderer)))
        {
            Ok(Self {
                vendor: vendor.to_owned(),
                renderer: renderer.to_owned(),
            })
        } else {
            Err(SettingError::WebGl)
        }
    }

    pub fn vendor(&self) -> &str {
        &self.vendor
    }

    pub fn renderer(&self) -> &str {
        &self.renderer
    }

    /// Recorded for `os`.
    pub fn of(&self, os: BrowserOs) -> bool {
        webgl_pairs(os).any(|p| p == (self.vendor(), self.renderer()))
    }
}

impl TryFrom<RawPair> for WebGlPair {
    type Error = SettingError;
    fn try_from(r: RawPair) -> Result<Self, SettingError> {
        Self::new(&r.vendor, &r.renderer)
    }
}
