//! The terminal's settings, kept with the rest (`settings.json`): how its text
//! looks, its cursor and colours, how much it keeps, what the mouse and ⌥ do,
//! and where it opens. Values out of range are brought back into it on reading
//! and before saving, so a hand-edited file never breaks a terminal.

use serde::{Deserialize, Serialize};

/// Font size, in points.
pub const FONT_SIZES: (u8, u8) = (8, 32);
/// Line height, in percent of the font's.
pub const LINE_HEIGHTS: (u16, u16) = (100, 200);
/// Extra space between letters, in pixels.
pub const LETTER_SPACINGS: (i8, i8) = (-2, 8);
/// Font weights, in CSS units.
pub const WEIGHTS: (u16, u16) = (100, 900);
/// How many lines the terminal keeps above the screen.
pub const SCROLLBACKS: (u32, u32) = (500, 100_000);
/// A font family's name longer than this is not one.
const FONT_NAME_MAX: usize = 128;

const DEFAULT_FONT_SIZE: u8 = 12;
const DEFAULT_LINE_HEIGHT: u16 = 120;
const DEFAULT_WEIGHT: u16 = 400;
const DEFAULT_BOLD_WEIGHT: u16 = 700;
const DEFAULT_SCROLLBACK: u32 = 5000;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CursorStyle {
    #[default]
    Block,
    Bar,
    Underline,
}

/// The terminal's colours: one of the built-in dark themes (the page has them).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TerminalTheme {
    /// The app's own palette.
    #[default]
    #[serde(alias = "enclave")]
    Anclav,
    Graphite,
    TokyoNight,
    Nord,
    GruvboxDark,
}

/// What a right click on the terminal does.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RightClick {
    /// The terminal's own menu.
    #[default]
    Menu,
    Paste,
    /// Copies the selection, or pastes when nothing is selected.
    CopyOrPaste,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Bell {
    #[default]
    None,
    /// The terminal flashes.
    Visual,
}

/// Where a profile's terminal opens.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OpenTerminalIn {
    /// In the profile's page.
    #[default]
    Page,
    /// In a window of its own.
    Window,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[allow(
    clippy::struct_excessive_bools,
    reason = "independent switches, each a row in Settings"
)]
pub struct TerminalSettings {
    /// A font family installed on this computer; none: the app's own.
    pub font_family: Option<String>,
    pub font_size: u8,
    pub line_height: u16,
    pub letter_spacing: i8,
    pub font_weight: u16,
    pub bold_weight: u16,
    pub cursor_style: CursorStyle,
    pub cursor_blink: bool,
    pub theme: TerminalTheme,
    pub scrollback: u32,
    pub copy_on_select: bool,
    pub option_as_meta: bool,
    pub right_click: RightClick,
    pub bell: Bell,
    /// Asks before closing a shell that still runs.
    pub confirm_close: bool,
    pub open_in: OpenTerminalIn,
    /// A new shell opens with the mark and a few facts of the profile.
    pub greeting: bool,
}

impl Default for TerminalSettings {
    fn default() -> Self {
        Self {
            font_family: None,
            font_size: DEFAULT_FONT_SIZE,
            line_height: DEFAULT_LINE_HEIGHT,
            letter_spacing: 0,
            font_weight: DEFAULT_WEIGHT,
            bold_weight: DEFAULT_BOLD_WEIGHT,
            cursor_style: CursorStyle::default(),
            cursor_blink: true,
            theme: TerminalTheme::default(),
            scrollback: DEFAULT_SCROLLBACK,
            copy_on_select: false,
            option_as_meta: false,
            right_click: RightClick::default(),
            bell: Bell::default(),
            confirm_close: true,
            open_in: OpenTerminalIn::default(),
            greeting: true,
        }
    }
}

impl TerminalSettings {
    /// The same settings with every value in its range; a weight to the
    /// nearest hundred, a font's name only when it is one.
    #[must_use]
    pub fn normalized(mut self) -> Self {
        let weight = |w: u16| (w.clamp(WEIGHTS.0, WEIGHTS.1) + 50) / 100 * 100;
        self.font_family = self
            .font_family
            .map(|f| f.trim().to_owned())
            .filter(|f| !f.is_empty() && f.len() <= FONT_NAME_MAX && !f.chars().any(char::is_control));
        self.font_size = self.font_size.clamp(FONT_SIZES.0, FONT_SIZES.1);
        self.line_height = self.line_height.clamp(LINE_HEIGHTS.0, LINE_HEIGHTS.1);
        self.letter_spacing = self.letter_spacing.clamp(LETTER_SPACINGS.0, LETTER_SPACINGS.1);
        self.font_weight = weight(self.font_weight);
        self.bold_weight = weight(self.bold_weight);
        self.scrollback = self.scrollback.clamp(SCROLLBACKS.0, SCROLLBACKS.1);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_out_of_range_come_back_into_it() {
        let wild = TerminalSettings {
            font_family: Some("  \n ".into()),
            font_size: 200,
            line_height: 10,
            letter_spacing: -50,
            font_weight: 1000,
            bold_weight: 449,
            scrollback: 0,
            ..TerminalSettings::default()
        }
        .normalized();
        assert_eq!(wild.font_family, None);
        assert_eq!(wild.font_size, FONT_SIZES.1);
        assert_eq!(wild.line_height, LINE_HEIGHTS.0);
        assert_eq!(wild.letter_spacing, LETTER_SPACINGS.0);
        assert_eq!((wild.font_weight, wild.bold_weight), (900, 400));
        assert_eq!(wild.scrollback, SCROLLBACKS.0);
        assert_eq!(
            TerminalSettings::default().normalized(),
            TerminalSettings::default()
        );
    }

    #[test]
    fn the_page_reads_them_in_its_own_words() {
        let s: TerminalSettings = serde_json::from_str(
            r#"{"fontFamily":"Menlo","theme":"tokyo-night","rightClick":"copy-or-paste","openIn":"window"}"#,
        )
        .unwrap();
        assert_eq!(s.font_family.as_deref(), Some("Menlo"));
        assert_eq!(s.theme, TerminalTheme::TokyoNight);
        assert_eq!(s.right_click, RightClick::CopyOrPaste);
        assert_eq!(s.open_in, OpenTerminalIn::Window);
        assert_eq!(s.font_size, DEFAULT_FONT_SIZE, "missing fields read as defaults");
        assert!(s.greeting, "the greeting is on unless turned off");
        let legacy: TerminalSettings = serde_json::from_str(r#"{"theme":"enclave"}"#).unwrap();
        assert_eq!(legacy.theme, TerminalTheme::Anclav);
    }
}
