//! User-saved profile templates for 1-click profile creation.
//! Each template captures location, encryption, network exit, real hardware
//! resources, browser module quick settings, and isolated device-identity opt-in.

use std::fmt;

use rand::Rng;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::browser::BrowserOs;
use crate::proxy_library::ProxyId;
use crate::resources::Resources;
use crate::server::Location;

/// Hex digits in a template's stable id.
pub const TEMPLATE_ID_LEN: usize = 12;
/// Longest template name accepted (Unicode scalar values).
pub const TEMPLATE_NAME_MAX: usize = 40;
/// Most custom templates one data directory may hold.
pub const TEMPLATES_MAX: usize = 32;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum TemplateError {
    #[error("a template id is {TEMPLATE_ID_LEN} lowercase hex digits")]
    Id,
    #[error("a template needs a name")]
    EmptyName,
    #[error("a template name is at most {max} characters")]
    NameTooLong { max: usize },
    #[error("a template name cannot hold control characters")]
    ControlName,
    #[error("a template named {0:?} exists already")]
    DuplicateName(String),
    #[error("at most {max} templates can be kept")]
    TooMany { max: usize },
}

/// Stable identifier of a profile template: 12 lowercase hex digits.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct TemplateId(String);

impl TemplateId {
    /// Draws a fresh random id from `rng`.
    pub fn generate(rng: &mut impl Rng) -> Self {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let s: String = (0..TEMPLATE_ID_LEN)
            .map(|_| char::from(HEX[rng.random_range(0..HEX.len())]))
            .collect();
        Self(s)
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for TemplateId {
    type Error = TemplateError;

    fn try_from(s: String) -> Result<Self, TemplateError> {
        let hex = s
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
        if s.len() == TEMPLATE_ID_LEN && hex {
            Ok(Self(s))
        } else {
            Err(TemplateError::Id)
        }
    }
}

impl TryFrom<&str> for TemplateId {
    type Error = TemplateError;

    fn try_from(s: &str) -> Result<Self, TemplateError> {
        Self::try_from(s.to_owned())
    }
}

impl From<TemplateId> for String {
    fn from(v: TemplateId) -> Self {
        v.0
    }
}

impl fmt::Display for TemplateId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Validated template name: trimmed non-empty Unicode, up to [`TEMPLATE_NAME_MAX`]
/// characters, without control characters.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct TemplateName(String);

impl TemplateName {
    /// Trims user input and validates it as a template name.
    pub fn parse(typed: &str) -> Result<Self, TemplateError> {
        let trimmed = typed.trim();
        if trimmed.is_empty() {
            return Err(TemplateError::EmptyName);
        }
        if trimmed.chars().count() > TEMPLATE_NAME_MAX {
            return Err(TemplateError::NameTooLong {
                max: TEMPLATE_NAME_MAX,
            });
        }
        if trimmed.chars().any(char::is_control) {
            return Err(TemplateError::ControlName);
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

impl TryFrom<String> for TemplateName {
    type Error = TemplateError;

    fn try_from(s: String) -> Result<Self, TemplateError> {
        Self::parse(&s)
    }
}

impl TryFrom<&str> for TemplateName {
    type Error = TemplateError;

    fn try_from(s: &str) -> Result<Self, TemplateError> {
        Self::parse(s)
    }
}

impl From<TemplateName> for String {
    fn from(v: TemplateName) -> Self {
        v.0
    }
}

impl fmt::Display for TemplateName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Network exit saved inside a profile template (no inline secrets).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TemplateExit {
    #[default]
    None,
    System,
    Tor,
    Saved {
        id: ProxyId,
    },
}

/// A named reusable configuration for creating a new profile.
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent template module and encryption flags"
)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileTemplate {
    pub id: TemplateId,
    pub name: TemplateName,
    #[serde(default, skip_serializing_if = "Location::is_local")]
    pub location: Location,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub encrypted: bool,
    #[serde(default)]
    pub exit: TemplateExit,
    #[serde(default)]
    pub resources: Resources,
    #[serde(default)]
    pub browser_enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub browser_os: Option<BrowserOs>,
    #[serde(default)]
    pub browser_match_device: bool,
    #[serde(default)]
    pub persona_enabled: bool,
    #[serde(default = "default_true")]
    pub agents_enabled: bool,
    #[serde(default)]
    pub vault_enabled: bool,
}

const fn default_true() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    #[test]
    fn generated_template_ids_validate() {
        let mut rng = StdRng::seed_from_u64(11);
        let a = TemplateId::generate(&mut rng);
        let b = TemplateId::generate(&mut rng);
        assert_ne!(a, b);
        assert_eq!(a.as_str().len(), TEMPLATE_ID_LEN);
        assert_eq!(TemplateId::try_from(a.as_str()), Ok(a));
        for bad in ["", "short", "0123456789AB", "0123456789ag"] {
            assert_eq!(TemplateId::try_from(bad), Err(TemplateError::Id), "{bad}");
        }
    }

    #[test]
    fn template_names_trim_and_enforce_bounds() {
        assert_eq!(TemplateName::parse("  Dev Box  ").unwrap().as_str(), "Dev Box");
        assert_eq!(TemplateName::parse("   "), Err(TemplateError::EmptyName));
        assert_eq!(
            TemplateName::parse(&"x".repeat(TEMPLATE_NAME_MAX + 1)),
            Err(TemplateError::NameTooLong {
                max: TEMPLATE_NAME_MAX
            })
        );
        assert_eq!(TemplateName::parse("Bad\nName"), Err(TemplateError::ControlName));
        let a = TemplateName::parse("Работа").unwrap();
        let b = TemplateName::parse("работа").unwrap();
        assert!(a.eq_ignore_case(&b));
    }

    #[test]
    fn template_round_trips_through_json() {
        let mut rng = StdRng::seed_from_u64(22);
        let tpl = ProfileTemplate {
            id: TemplateId::generate(&mut rng),
            name: TemplateName::parse("Isolated EU").unwrap(),
            location: Location::Local,
            encrypted: false,
            exit: TemplateExit::Saved {
                id: ProxyId::generate(&mut rng),
            },
            resources: Resources {
                cores: 4,
                memory_mib: 8192,
                disk_mib: 65536,
            },
            browser_enabled: true,
            browser_os: Some(BrowserOs::Windows),
            browser_match_device: true,
            persona_enabled: true,
            agents_enabled: false,
            vault_enabled: true,
        };
        let raw = serde_json::to_string(&tpl).unwrap();
        let parsed: ProfileTemplate = serde_json::from_str(&raw).unwrap();
        assert_eq!(parsed, tpl);

        // Legacy templates saved before `agents_enabled` / `vault_enabled` existed.
        let mut legacy: serde_json::Value = serde_json::from_str(&raw).unwrap();
        legacy.as_object_mut().unwrap().remove("agents_enabled");
        legacy.as_object_mut().unwrap().remove("vault_enabled");
        let parsed_legacy: ProfileTemplate = serde_json::from_value(legacy).unwrap();
        assert!(parsed_legacy.agents_enabled);
        assert!(!parsed_legacy.vault_enabled);
    }
}
