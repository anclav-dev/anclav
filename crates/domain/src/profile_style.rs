//! Custom visual appearance for a profile: a Lucide icon and a semantic tint colour.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ProfileStyleError {
    #[error("unknown profile icon {0:?}")]
    UnknownIcon(String),
    #[error("unknown profile colour {0:?}")]
    UnknownColor(String),
}

/// Optional custom icon shown beside a profile in the sidebar, overview, header and switcher.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProfileIcon {
    #[default]
    Box,
    Terminal,
    Globe,
    Code,
    Shield,
    Cpu,
    Flask,
    Briefcase,
    Sparkles,
    Database,
    Lock,
    Rocket,
}

impl ProfileIcon {
    /// All supported icons in picker display order.
    pub const ALL: &'static [Self] = &[
        Self::Box,
        Self::Terminal,
        Self::Globe,
        Self::Code,
        Self::Shield,
        Self::Cpu,
        Self::Flask,
        Self::Briefcase,
        Self::Sparkles,
        Self::Database,
        Self::Lock,
        Self::Rocket,
    ];

    /// Kebab-case wire / CLI key for this icon.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Box => "box",
            Self::Terminal => "terminal",
            Self::Globe => "globe",
            Self::Code => "code",
            Self::Shield => "shield",
            Self::Cpu => "cpu",
            Self::Flask => "flask",
            Self::Briefcase => "briefcase",
            Self::Sparkles => "sparkles",
            Self::Database => "database",
            Self::Lock => "lock",
            Self::Rocket => "rocket",
        }
    }

    #[must_use]
    pub const fn is_default(self) -> bool {
        matches!(self, Self::Box)
    }

    /// Maps `Some(Self::Box)` to `None` so default appearance omits the field on disk.
    #[must_use]
    pub const fn normalize(icon: Option<Self>) -> Option<Self> {
        match icon {
            Some(Self::Box) | None => None,
            other => other,
        }
    }
}

impl fmt::Display for ProfileIcon {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for ProfileIcon {
    type Err = ProfileStyleError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let trimmed = s.trim();
        Self::ALL
            .iter()
            .copied()
            .find(|icon| icon.as_str().eq_ignore_ascii_case(trimmed))
            .ok_or_else(|| ProfileStyleError::UnknownIcon(s.to_owned()))
    }
}

/// Optional semantic tint colour for a profile's icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProfileColor {
    #[default]
    Default,
    Copper,
    Blue,
    Green,
    Violet,
    Amber,
    Rose,
    Cyan,
}

impl ProfileColor {
    /// All supported colours in picker display order.
    pub const ALL: &'static [Self] = &[
        Self::Default,
        Self::Copper,
        Self::Blue,
        Self::Green,
        Self::Violet,
        Self::Amber,
        Self::Rose,
        Self::Cyan,
    ];

    /// Kebab-case wire / CLI key for this colour.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Copper => "copper",
            Self::Blue => "blue",
            Self::Green => "green",
            Self::Violet => "violet",
            Self::Amber => "amber",
            Self::Rose => "rose",
            Self::Cyan => "cyan",
        }
    }

    #[must_use]
    pub const fn is_default(self) -> bool {
        matches!(self, Self::Default)
    }

    /// Maps `Some(Self::Default)` to `None` so default appearance omits the field on disk.
    #[must_use]
    pub const fn normalize(color: Option<Self>) -> Option<Self> {
        match color {
            Some(Self::Default) | None => None,
            other => other,
        }
    }
}

impl fmt::Display for ProfileColor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for ProfileColor {
    type Err = ProfileStyleError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let trimmed = s.trim();
        Self::ALL
            .iter()
            .copied()
            .find(|color| color.as_str().eq_ignore_ascii_case(trimmed))
            .ok_or_else(|| ProfileStyleError::UnknownColor(s.to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_round_trip_serde_and_from_str() {
        assert_eq!(ProfileIcon::ALL.len(), 12);
        for &icon in ProfileIcon::ALL {
            let json = serde_json::to_value(icon).unwrap();
            assert_eq!(json.as_str(), Some(icon.as_str()));
            let parsed: ProfileIcon = serde_json::from_value(json).unwrap();
            assert_eq!(parsed, icon);
            assert_eq!(icon.as_str().parse::<ProfileIcon>().unwrap(), icon);
            assert_eq!(icon.to_string(), icon.as_str());
        }
        assert_eq!(ProfileIcon::normalize(Some(ProfileIcon::Box)), None);
        assert_eq!(
            ProfileIcon::normalize(Some(ProfileIcon::Rocket)),
            Some(ProfileIcon::Rocket)
        );
        assert!("invalid".parse::<ProfileIcon>().is_err());
    }

    #[test]
    fn colors_round_trip_serde_and_from_str() {
        assert_eq!(ProfileColor::ALL.len(), 8);
        for &color in ProfileColor::ALL {
            let json = serde_json::to_value(color).unwrap();
            assert_eq!(json.as_str(), Some(color.as_str()));
            let parsed: ProfileColor = serde_json::from_value(json).unwrap();
            assert_eq!(parsed, color);
            assert_eq!(color.as_str().parse::<ProfileColor>().unwrap(), color);
            assert_eq!(color.to_string(), color.as_str());
        }
        assert_eq!(ProfileColor::normalize(Some(ProfileColor::Default)), None);
        assert_eq!(
            ProfileColor::normalize(Some(ProfileColor::Copper)),
            Some(ProfileColor::Copper)
        );
        assert!("magenta".parse::<ProfileColor>().is_err());
    }
}
