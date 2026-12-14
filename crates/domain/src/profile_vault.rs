//! Strictly per-profile encrypted credentials & data vault domain model.
//!
//! Entries live inside `ProfileSecrets::vault` (encrypted in `vault.enc` / Keychain
//! / 1Password / Bitwarden) and never leave the host or enter the guest VM.

use std::fmt;

use rand::Rng;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use zeroize::Zeroizing;

use crate::totp::parse_totp;

/// Maximum number of vault entries a single profile may hold.
pub const VAULT_ENTRIES_MAX: usize = 256;
/// Hex characters in a [`VaultEntryId`].
pub const VAULT_ENTRY_ID_LEN: usize = 16;
/// Maximum label length in Unicode scalar values.
pub const VAULT_LABEL_MAX: usize = 120;
/// Maximum username length in Unicode scalar values.
pub const VAULT_USERNAME_MAX: usize = 256;
/// Maximum optional URL length in Unicode scalar values.
pub const VAULT_URL_MAX: usize = 512;
/// Maximum secret (password/key/token) length in Unicode scalar values.
pub const VAULT_SECRET_MAX: usize = 2048;
/// Maximum TOTP secret or `otpauth://` URI length in bytes.
pub const VAULT_TOTP_MAX: usize = 512;
/// Maximum optional recovery/notes length in Unicode scalar values.
pub const VAULT_NOTES_MAX: usize = 2048;

/// Typed validation and lookup errors for a profile's vault.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ProfileVaultError {
    #[error("vault entry id must be {VAULT_ENTRY_ID_LEN} lowercase hex digits")]
    InvalidId,
    #[error("vault entry needs a label")]
    EmptyLabel,
    #[error("vault entry label is at most {max} characters")]
    LabelTooLong { max: usize },
    #[error("vault entry {0} cannot contain control characters")]
    ControlChars(&'static str),
    #[error("vault entry username is at most {max} characters")]
    UsernameTooLong { max: usize },
    #[error("vault entry URL is at most {max} characters")]
    UrlTooLong { max: usize },
    #[error("vault entry secret is at most {max} characters")]
    SecretTooLong { max: usize },
    #[error("vault entry notes are at most {max} characters")]
    NotesTooLong { max: usize },
    #[error("TOTP secret must be valid Base32 or an otpauth://totp/ URI")]
    InvalidTotp,
    #[error("a profile vault holds at most {max} entries")]
    TooManyEntries { max: usize },
    #[error("vault entry not found")]
    EntryNotFound,
    #[error("vault entry has no TOTP secret")]
    NoTotp,
}

/// Stable identifier of one vault entry: 16 lowercase hex digits.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct VaultEntryId(String);

impl VaultEntryId {
    /// Draws a fresh random id from `rng`.
    pub fn generate(rng: &mut impl Rng) -> Self {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let s: String = (0..VAULT_ENTRY_ID_LEN)
            .map(|_| char::from(HEX[rng.random_range(0..HEX.len())]))
            .collect();
        Self(s)
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for VaultEntryId {
    type Error = ProfileVaultError;

    fn try_from(s: String) -> Result<Self, ProfileVaultError> {
        let hex = s
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
        if s.len() == VAULT_ENTRY_ID_LEN && hex {
            Ok(Self(s))
        } else {
            Err(ProfileVaultError::InvalidId)
        }
    }
}

impl TryFrom<&str> for VaultEntryId {
    type Error = ProfileVaultError;

    fn try_from(s: &str) -> Result<Self, ProfileVaultError> {
        Self::try_from(s.to_owned())
    }
}

impl From<VaultEntryId> for String {
    fn from(v: VaultEntryId) -> Self {
        v.0
    }
}

impl fmt::Display for VaultEntryId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Sensitive string wiped from memory on drop and always redacted in `Debug`.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct VaultSecret(Zeroizing<String>);

impl Serialize for VaultSecret {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.0.as_str())
    }
}

impl<'de> Deserialize<'de> for VaultSecret {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer).map(Self::new)
    }
}

impl VaultSecret {
    #[must_use]
    pub fn new(value: String) -> Self {
        Self(Zeroizing::new(value))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    #[must_use]
    pub fn into_zeroizing(self) -> Zeroizing<String> {
        self.0
    }
}

impl fmt::Debug for VaultSecret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("VaultSecret(***)")
    }
}

/// Unvalidated user input when adding or updating a vault entry.
#[derive(Clone, Default)]
pub struct VaultEntryInput {
    pub label: String,
    pub username: String,
    pub url: Option<String>,
    pub secret: VaultSecret,
    pub totp_secret: Option<VaultSecret>,
    pub notes: Option<VaultSecret>,
}

impl fmt::Debug for VaultEntryInput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("VaultEntryInput")
            .field("label", &self.label)
            .field("username", &self.username)
            .field("url", &self.url)
            .finish_non_exhaustive()
    }
}

/// One encrypted credentials/data record inside a profile's vault.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VaultEntry {
    pub id: VaultEntryId,
    pub label: String,
    #[serde(default)]
    pub username: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default)]
    pub secret: VaultSecret,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub totp_secret: Option<VaultSecret>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<VaultSecret>,
    #[serde(default)]
    pub updated_at_unix: u64,
}

impl fmt::Debug for VaultEntry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("VaultEntry")
            .field("id", &self.id)
            .field("label", &self.label)
            .field("username", &self.username)
            .field("url", &self.url)
            .field("has_secret", &!self.secret.is_empty())
            .field("has_totp", &self.totp_secret.is_some())
            .field("has_notes", &self.notes.is_some())
            .field("updated_at_unix", &self.updated_at_unix)
            .finish()
    }
}

/// Redacted metadata returned by list operations — never contains secret material.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VaultEntrySummary {
    pub id: VaultEntryId,
    pub label: String,
    pub username: String,
    pub url: Option<String>,
    pub has_secret: bool,
    pub has_totp: bool,
    pub has_notes: bool,
    pub updated_at_unix: u64,
}

impl VaultEntry {
    /// Builds and validates a new [`VaultEntry`] from `input`.
    pub fn from_input(
        id: VaultEntryId,
        input: VaultEntryInput,
        updated_at_unix: u64,
    ) -> Result<Self, ProfileVaultError> {
        let label = clean_single_line(
            &input.label,
            VAULT_LABEL_MAX,
            true,
            "label",
            ProfileVaultError::LabelTooLong { max: VAULT_LABEL_MAX },
        )?;
        let username = clean_single_line(
            &input.username,
            VAULT_USERNAME_MAX,
            false,
            "username",
            ProfileVaultError::UsernameTooLong {
                max: VAULT_USERNAME_MAX,
            },
        )?;
        let url = match input.url {
            Some(raw) if !raw.trim().is_empty() => Some(clean_single_line(
                &raw,
                VAULT_URL_MAX,
                false,
                "url",
                ProfileVaultError::UrlTooLong { max: VAULT_URL_MAX },
            )?),
            _ => None,
        };
        if input.secret.as_str().chars().count() > VAULT_SECRET_MAX {
            return Err(ProfileVaultError::SecretTooLong {
                max: VAULT_SECRET_MAX,
            });
        }
        let totp_secret = match input.totp_secret {
            Some(raw) if !raw.as_str().trim().is_empty() => {
                let trimmed = Zeroizing::new(raw.as_str().trim().to_owned());
                let _ = parse_totp(&trimmed)?;
                Some(VaultSecret(trimmed))
            }
            _ => None,
        };
        let notes = match input.notes {
            Some(raw) if !raw.as_str().trim().is_empty() => {
                validate_notes(raw.as_str())?;
                Some(raw)
            }
            _ => None,
        };
        Ok(Self {
            id,
            label,
            username,
            url,
            secret: input.secret,
            totp_secret,
            notes,
            updated_at_unix,
        })
    }

    /// Validates an entry deserialized from storage or an imported `.anclav` bundle.
    pub fn validate(&self) -> Result<(), ProfileVaultError> {
        let _ = clean_single_line(
            &self.label,
            VAULT_LABEL_MAX,
            true,
            "label",
            ProfileVaultError::LabelTooLong { max: VAULT_LABEL_MAX },
        )?;
        let _ = clean_single_line(
            &self.username,
            VAULT_USERNAME_MAX,
            false,
            "username",
            ProfileVaultError::UsernameTooLong {
                max: VAULT_USERNAME_MAX,
            },
        )?;
        if let Some(url) = &self.url {
            let _ = clean_single_line(
                url,
                VAULT_URL_MAX,
                false,
                "url",
                ProfileVaultError::UrlTooLong { max: VAULT_URL_MAX },
            )?;
        }
        if self.secret.as_str().chars().count() > VAULT_SECRET_MAX {
            return Err(ProfileVaultError::SecretTooLong {
                max: VAULT_SECRET_MAX,
            });
        }
        if let Some(totp) = &self.totp_secret {
            let _ = parse_totp(totp.as_str())?;
        }
        if let Some(notes) = &self.notes {
            validate_notes(notes.as_str())?;
        }
        Ok(())
    }

    /// Returns redacted metadata safe for list views.
    #[must_use]
    pub fn summary(&self) -> VaultEntrySummary {
        VaultEntrySummary {
            id: self.id.clone(),
            label: self.label.clone(),
            username: self.username.clone(),
            url: self.url.clone(),
            has_secret: !self.secret.is_empty(),
            has_totp: self.totp_secret.is_some(),
            has_notes: self.notes.as_ref().is_some_and(|n| !n.is_empty()),
            updated_at_unix: self.updated_at_unix,
        }
    }
}

fn clean_single_line(
    raw: &str,
    max: usize,
    required: bool,
    field: &'static str,
    too_long: ProfileVaultError,
) -> Result<String, ProfileVaultError> {
    let trimmed = raw.trim();
    if required && trimmed.is_empty() {
        return Err(ProfileVaultError::EmptyLabel);
    }
    if trimmed.chars().count() > max {
        return Err(too_long);
    }
    if trimmed.chars().any(char::is_control) {
        return Err(ProfileVaultError::ControlChars(field));
    }
    Ok(trimmed.to_owned())
}

fn validate_notes(notes: &str) -> Result<(), ProfileVaultError> {
    if notes.chars().count() > VAULT_NOTES_MAX {
        return Err(ProfileVaultError::NotesTooLong { max: VAULT_NOTES_MAX });
    }
    if notes
        .chars()
        .any(|c| c.is_control() && c != '\n' && c != '\r' && c != '\t')
    {
        return Err(ProfileVaultError::ControlChars("notes"));
    }
    Ok(())
}

#[cfg(test)]
#[path = "profile_vault_tests.rs"]
mod tests;
