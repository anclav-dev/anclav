//! Profile folders: single-level grouping for profiles (Telegram-style), each
//! with a short random id, a trimmed Unicode name and a categorical colour slot
//! (`1..=8`, matching `--tag-1..8` in the UI).

use std::fmt;

use rand::Rng;
use serde::{Deserialize, Deserializer, Serialize};
use thiserror::Error;

/// Hex digits in a folder's stable id.
pub const FOLDER_ID_LEN: usize = 12;
/// Longest folder name accepted (Unicode scalar values).
pub const FOLDER_NAME_MAX: usize = 40;
/// Lowest categorical tag colour index (`--tag-1`).
pub const FOLDER_COLOR_MIN: u8 = 1;
/// Highest categorical tag colour index (`--tag-8`).
pub const FOLDER_COLOR_MAX: u8 = 8;
/// Most folders one data directory may hold.
pub const FOLDERS_MAX: usize = 32;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum FolderError {
    #[error("a folder id is {FOLDER_ID_LEN} lowercase hex digits")]
    Id,
    #[error("a folder needs a name")]
    EmptyName,
    #[error("a folder name is at most {max} characters")]
    NameTooLong { max: usize },
    #[error("a folder name cannot hold control characters")]
    ControlName,
    #[error("a folder colour must be between {FOLDER_COLOR_MIN} and {FOLDER_COLOR_MAX}")]
    Color,
    #[error("a folder named {0:?} exists already")]
    DuplicateName(String),
    #[error("at most {max} folders can be kept")]
    TooMany { max: usize },
}

/// Stable identifier of a profile folder: 12 lowercase hex digits.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct FolderId(String);

impl FolderId {
    /// Draws a fresh random id from `rng`.
    pub fn generate(rng: &mut impl Rng) -> Self {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let s: String = (0..FOLDER_ID_LEN)
            .map(|_| char::from(HEX[rng.random_range(0..HEX.len())]))
            .collect();
        Self(s)
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for FolderId {
    type Error = FolderError;

    fn try_from(s: String) -> Result<Self, FolderError> {
        let hex = s
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
        if s.len() == FOLDER_ID_LEN && hex {
            Ok(Self(s))
        } else {
            Err(FolderError::Id)
        }
    }
}

impl TryFrom<&str> for FolderId {
    type Error = FolderError;

    fn try_from(s: &str) -> Result<Self, FolderError> {
        Self::try_from(s.to_owned())
    }
}

impl From<FolderId> for String {
    fn from(v: FolderId) -> Self {
        v.0
    }
}

impl fmt::Display for FolderId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Validated folder name: trimmed non-empty Unicode, up to [`FOLDER_NAME_MAX`]
/// characters, without control characters.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct FolderName(String);

impl FolderName {
    /// Trims user input and validates it as a folder name.
    pub fn parse(typed: &str) -> Result<Self, FolderError> {
        let trimmed = typed.trim();
        if trimmed.is_empty() {
            return Err(FolderError::EmptyName);
        }
        if trimmed.chars().count() > FOLDER_NAME_MAX {
            return Err(FolderError::NameTooLong { max: FOLDER_NAME_MAX });
        }
        if trimmed.chars().any(char::is_control) {
            return Err(FolderError::ControlName);
        }
        Ok(Self(trimmed.to_owned()))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Case-insensitive comparison across Unicode scripts.
    #[must_use]
    pub fn eq_ignore_case(&self, other: &Self) -> bool {
        self.0.to_lowercase() == other.0.to_lowercase()
    }
}

impl TryFrom<String> for FolderName {
    type Error = FolderError;

    fn try_from(s: String) -> Result<Self, FolderError> {
        Self::parse(&s)
    }
}

impl TryFrom<&str> for FolderName {
    type Error = FolderError;

    fn try_from(s: &str) -> Result<Self, FolderError> {
        Self::parse(s)
    }
}

impl From<FolderName> for String {
    fn from(v: FolderName) -> Self {
        v.0
    }
}

impl fmt::Display for FolderName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Validates a folder colour index (`1..=8`).
pub fn check_folder_color(color: u8) -> Result<u8, FolderError> {
    if (FOLDER_COLOR_MIN..=FOLDER_COLOR_MAX).contains(&color) {
        Ok(color)
    } else {
        Err(FolderError::Color)
    }
}

fn deserialize_color<'de, D>(deserializer: D) -> Result<u8, D::Error>
where
    D: Deserializer<'de>,
{
    let raw = u8::deserialize(deserializer)?;
    check_folder_color(raw).map_err(serde::de::Error::custom)
}

/// A single-level folder that groups profiles in the Overview, sidebar and switcher.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileFolder {
    pub id: FolderId,
    pub name: FolderName,
    /// Categorical tag slot (`1..=8`, matching `--tag-1..8`).
    #[serde(deserialize_with = "deserialize_color")]
    pub color: u8,
}

impl ProfileFolder {
    /// Builds a folder after verifying its colour slot.
    pub fn new(id: FolderId, name: FolderName, color: u8) -> Result<Self, FolderError> {
        Ok(Self {
            id,
            name,
            color: check_folder_color(color)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    #[test]
    fn generated_folder_ids_validate() {
        let mut rng = StdRng::seed_from_u64(42);
        let first = FolderId::generate(&mut rng);
        let second = FolderId::generate(&mut rng);
        assert_ne!(first, second);
        assert_eq!(first.as_str().len(), FOLDER_ID_LEN);
        assert_eq!(FolderId::try_from(first.as_str()), Ok(first));
    }

    #[test]
    fn bad_folder_ids_are_rejected() {
        for bad in ["", "abc", "0123456789AB", "0123456789ag", "0123456789abc"] {
            assert_eq!(FolderId::try_from(bad), Err(FolderError::Id), "{bad}");
        }
    }

    #[test]
    fn folder_names_trim_and_enforce_bounds() {
        assert_eq!(FolderName::parse("  Клиенты 🚀 ").unwrap().as_str(), "Клиенты 🚀");
        assert_eq!(FolderName::parse("   "), Err(FolderError::EmptyName));
        assert_eq!(
            FolderName::parse(&"я".repeat(FOLDER_NAME_MAX))
                .unwrap()
                .as_str()
                .chars()
                .count(),
            FOLDER_NAME_MAX
        );
        assert_eq!(
            FolderName::parse(&"я".repeat(FOLDER_NAME_MAX + 1)),
            Err(FolderError::NameTooLong { max: FOLDER_NAME_MAX })
        );
        assert_eq!(FolderName::parse("Work\nTeam"), Err(FolderError::ControlName));
    }

    #[test]
    fn folder_names_compare_case_insensitively_across_unicode() {
        let a = FolderName::parse("Работа").unwrap();
        let b = FolderName::parse("работа").unwrap();
        let c = FolderName::parse("Work").unwrap();
        assert!(a.eq_ignore_case(&b));
        assert!(!a.eq_ignore_case(&c));
    }

    #[test]
    fn folder_color_must_be_in_range() {
        let mut rng = StdRng::seed_from_u64(1);
        for color in FOLDER_COLOR_MIN..=FOLDER_COLOR_MAX {
            let folder = ProfileFolder::new(
                FolderId::generate(&mut rng),
                FolderName::parse("Work").unwrap(),
                color,
            )
            .unwrap();
            let raw = serde_json::to_string(&folder).unwrap();
            let parsed: ProfileFolder = serde_json::from_str(&raw).unwrap();
            assert_eq!(parsed, folder);
        }
        assert_eq!(check_folder_color(0), Err(FolderError::Color));
        assert_eq!(check_folder_color(9), Err(FolderError::Color));
        let bad_json = r#"{"id":"0123456789ab","name":"Work","color":9}"#;
        assert!(serde_json::from_str::<ProfileFolder>(bad_json).is_err());
    }
}
