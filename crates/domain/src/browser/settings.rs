//! The browser's settings (ADR 0013): each one «Auto», derived from the machine,
//! or a value chosen from what is real for the system the browser claims. Every
//! value is checked when it is made, so a stored persona never holds one the
//! browser could not show.

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use super::systems::{BrowserOs, FontSystem, WebGlPair};

#[path = "settings_values.rs"]
mod values;

pub use values::{FontGroups, GeoPoint, LanguageTag, Languages, Media};

#[derive(Debug, Error, PartialEq, Eq)]
pub enum SettingError {
    #[error("a language must be one the machine has (de, de-DE…), at most {LANGUAGES_MAX}, none twice")]
    Language,
    #[error("a position is a latitude within ±90 and a longitude within ±180 degrees")]
    Position,
    #[error("a WebGL vendor and renderer must be a pair Firefox reports on a recorded machine")]
    WebGl,
    #[error("font groups must be ones a machine installs, each once")]
    Fonts,
    #[error("at most {MEDIA_MAX} devices of each kind")]
    Media,
    #[error("cores must be between 1 and {CORES_MAX}")]
    Cores,
    #[error("at most {START_PAGES_MAX} start pages")]
    StartPages,
}

pub const LANGUAGES_MAX: usize = 5;
pub const MEDIA_MAX: u8 = 4;
pub const CORES_MAX: u8 = 64;
pub const START_PAGES_MAX: usize = 10;

/// A setting that follows the machine, or a value the person chose.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Setting<T> {
    #[default]
    Auto,
    Custom(T),
}

impl<T> Setting<T> {
    pub const fn custom(&self) -> Option<&T> {
        match self {
            Self::Auto => None,
            Self::Custom(v) => Some(v),
        }
    }
}

/// WebRTC: «Auto» offers no address of the machine or the computer (only what
/// the exit shows, through it); or the API is off, which is rarer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WebRtc {
    #[default]
    Auto,
    Off,
}

/// How the browser looks, its own frame and what pages are told the person
/// prefers (`prefers-color-scheme`): dark unless chosen otherwise. Both are
/// common, so neither marks the browser out.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BrowserTheme {
    #[default]
    Dark,
    Light,
}

/// High-level noise mode: `Standard` enables per-profile canvas, audio and text
/// noise; `Off` turns all three off (honest Linux output without injected noise).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoisePreset {
    Standard,
    Off,
}

/// The persona's own variations of what a page draws, plays and measures: on,
/// every profile shows its own; off, every profile on this browser shows the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Noise {
    pub canvas: bool,
    pub audio: bool,
    /// Text metrics (glyph spacing): what `measureText` and `getClientRects` see.
    pub text: bool,
}

impl Noise {
    pub const STANDARD: Self = Self {
        canvas: true,
        audio: true,
        text: true,
    };
    pub const OFF: Self = Self {
        canvas: false,
        audio: false,
        text: false,
    };

    pub const fn from_preset(preset: NoisePreset) -> Self {
        match preset {
            NoisePreset::Standard => Self::STANDARD,
            NoisePreset::Off => Self::OFF,
        }
    }

    pub const fn preset(self) -> Option<NoisePreset> {
        if self.canvas && self.audio && self.text {
            Some(NoisePreset::Standard)
        } else if !self.canvas && !self.audio && !self.text {
            Some(NoisePreset::Off)
        } else {
            None
        }
    }
}

impl Default for Noise {
    fn default() -> Self {
        Self::STANDARD
    }
}

/// Speech voices: «Auto» is none on Linux, as Firefox on a desktop without
/// speech-dispatcher, and the system's own on Windows and macOS; or, on Linux,
/// the voices speech-dispatcher lists by default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Voices {
    SpeechDispatcher,
}

/// A count of cores a browser may claim.
pub fn cores(n: u8) -> Result<u8, SettingError> {
    if (1..=CORES_MAX).contains(&n) {
        Ok(n)
    } else {
        Err(SettingError::Cores)
    }
}
