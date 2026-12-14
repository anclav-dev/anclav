//! What a build knows of the published releases, compiled in from
//! `published.json`: where they are, the key that signs them and the release
//! this build was made with (its manifest's hash, as `ArcBox` pins its assets).
//! Empty until the person publishes one (`cargo xtask release`, ADR 0027).

use serde::Deserialize;

use crate::error::ReleaseError;
use crate::manifest::PublicKey;

/// `published.json` as built in.
pub const BUILT_IN: &str = include_str!("../published.json");

/// The release a build was made with: its image and its manifest's SHA-256.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Pin {
    pub image: String,
    pub sha256: String,
}

/// How releases are checked: the key, and the pinned release if there is one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trust {
    pub key: PublicKey,
    pub pin: Option<Pin>,
}

/// `published.json`: empty strings stand for «not yet».
#[derive(Debug, Clone, Default, Deserialize)]
pub struct BuiltIn {
    #[serde(default)]
    url: String,
    #[serde(default)]
    public_key: String,
    #[serde(default)]
    pin: Option<Pin>,
    #[serde(default)]
    pin_x86_64: Option<Pin>,
}

impl BuiltIn {
    pub fn parse(text: &str) -> Result<Self, ReleaseError> {
        serde_json::from_str(text).map_err(|e| ReleaseError::Malformed(format!("published.json: {e}")))
    }

    /// What `published.json` would say (tests with a key of their own).
    pub fn new(url: &str, key: &PublicKey, pin: Option<Pin>) -> Self {
        Self {
            url: url.to_owned(),
            public_key: key.to_text(),
            pin_x86_64: pin.clone(),
            pin,
        }
    }

    /// What this build has.
    pub fn this_build() -> Self {
        Self::parse(BUILT_IN).unwrap_or_default()
    }

    /// The address releases are fetched from unless the person set another.
    pub fn url(&self) -> Option<&str> {
        Some(self.url.trim()).filter(|u| !u.is_empty())
    }

    /// How releases are checked; `None` while no key is built in (nothing can
    /// be downloaded then, whatever the address).
    pub fn trust(&self) -> Result<Option<Trust>, ReleaseError> {
        if self.public_key.trim().is_empty() {
            return Ok(None);
        }
        Ok(Some(Trust {
            key: PublicKey::parse(&self.public_key)?,
            pin: if cfg!(target_arch = "x86_64") {
                self.pin_x86_64.clone()
            } else {
                self.pin.clone()
            },
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_built_in_file_reads_and_an_empty_key_means_nothing_to_download() {
        let b = BuiltIn::parse(BUILT_IN).unwrap();
        if b.public_key.is_empty() {
            assert_eq!(b.trust().unwrap(), None);
        } else {
            assert!(b.trust().unwrap().is_some(), "the built-in key reads");
        }
        let empty = BuiltIn::parse(r#"{"url":" ","public_key":"","pin":null}"#).unwrap();
        assert_eq!(empty.url(), None);
        assert!(
            BuiltIn::parse(r#"{"public_key":"not base64!"}"#)
                .unwrap()
                .trust()
                .is_err()
        );
    }
}
