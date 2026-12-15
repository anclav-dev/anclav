//! Which secret store keeps the profiles' secrets, and where in it (ADR 0021):
//! part of the person's settings (`secrets` in `settings.json`).

use std::fmt;
use std::str::FromStr;

use anclav_app::StoreKind;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// The vault, or folder, anclav makes for itself when none other is chosen.
pub const DEFAULT_PLACE: &str = "anclav";
const MAX_PLACE: usize = 100;

/// Where the local encrypted vault (`vault.enc`) keeps its 32-byte master key.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MasterKeyBackend {
    /// Automatic selection: local keyfile on fresh installs; preserves existing
    /// macOS Keychain or Linux Secret Service setups without silent migration.
    #[default]
    Auto,
    /// Private `0600` keyfile under `~/.config/anclav/keys` (`$XDG_CONFIG_HOME/anclav/keys`).
    Keyfile,
    /// OS keyring (macOS Keychain or Linux Secret Service).
    Keychain,
}

/// Returned when a string is not a valid [`MasterKeyBackend`].
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("invalid master key backend {0:?} (expected auto, keyfile or keychain)")]
pub struct ParseMasterKeyBackendError(String);

impl MasterKeyBackend {
    /// Returns `true` when automatic backend resolution is configured.
    #[must_use]
    pub const fn is_auto(self) -> bool {
        matches!(self, Self::Auto)
    }

    /// The lowercase setting and CLI name (`"auto"`, `"keyfile"`, or `"keychain"`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Keyfile => "keyfile",
            Self::Keychain => "keychain",
        }
    }
}

impl fmt::Display for MasterKeyBackend {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for MasterKeyBackend {
    type Err = ParseMasterKeyBackendError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "auto" => Ok(Self::Auto),
            "keyfile" => Ok(Self::Keyfile),
            "keychain" => Ok(Self::Keychain),
            _ => Err(ParseMasterKeyBackendError(s.to_owned())),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SecretStoreSettings {
    #[serde(serialize_with = "kind_out", deserialize_with = "kind_in")]
    pub kind: StoreKind,
    /// Where the local encrypted vault (`vault.enc`) stores its 32-byte master key.
    #[serde(default, skip_serializing_if = "is_auto_backend")]
    pub master_key_backend: MasterKeyBackend,
    /// 1Password: the vault the items are in, by name.
    pub onepassword_vault: String,
    /// 1Password: the account the vault is in, by id; learnt as the secrets move
    /// there, so another account signed in later is never used instead.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub onepassword_account: Option<String>,
    /// Bitwarden: the folder the items are in, by name...
    pub bitwarden_folder: String,
    /// ...or, when set, an organisation's collection, by id.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bitwarden_collection: Option<String>,
}

impl Default for SecretStoreSettings {
    fn default() -> Self {
        Self {
            kind: StoreKind::Keychain,
            master_key_backend: MasterKeyBackend::Auto,
            onepassword_vault: DEFAULT_PLACE.to_owned(),
            onepassword_account: None,
            bitwarden_folder: DEFAULT_PLACE.to_owned(),
            bitwarden_collection: None,
        }
    }
}

/// A name or id that cannot be a place.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PlaceError {
    #[error(
        "the vault or folder needs a name of 1 to 100 characters, without control characters, not \
         starting with -"
    )]
    Name,
    #[error("a collection id is letters, digits and dashes")]
    Collection,
}

impl SecretStoreSettings {
    /// The settings with blank names trimmed, or why they cannot be.
    pub fn checked(mut self) -> Result<Self, PlaceError> {
        for name in [&mut self.onepassword_vault, &mut self.bitwarden_folder] {
            *name = name.trim().to_owned();
            // A leading `-` would be read as an option by the programs.
            if name.is_empty()
                || name.starts_with('-')
                || name.chars().count() > MAX_PLACE
                || name.chars().any(char::is_control)
            {
                return Err(PlaceError::Name);
            }
        }
        if let Some(id) = &mut self.bitwarden_collection {
            *id = id.trim().to_owned();
            if id.is_empty() {
                self.bitwarden_collection = None;
            } else if !id_like(id) {
                return Err(PlaceError::Collection);
            }
        }
        if self.onepassword_account.as_deref().is_some_and(|a| !id_like(a)) {
            return Err(PlaceError::Collection);
        }
        Ok(self)
    }

    /// Whether these keep the secrets somewhere else than `other` does (another
    /// store, vault, folder or collection): going there moves them.
    pub fn elsewhere_than(&self, other: &Self) -> bool {
        self.kind != other.kind
            || match self.kind {
                StoreKind::Keychain => false,
                StoreKind::OnePassword => {
                    self.onepassword_vault != other.onepassword_vault
                        || self.onepassword_account != other.onepassword_account
                }
                StoreKind::Bitwarden => {
                    self.bitwarden_folder != other.bitwarden_folder
                        || self.bitwarden_collection != other.bitwarden_collection
                }
            }
    }
}

/// An id as the programs give them: letters, digits and dashes, not first.
fn id_like(id: &str) -> bool {
    id.len() <= MAX_PLACE
        && !id.starts_with('-')
        && !id.is_empty()
        && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

#[allow(clippy::trivially_copy_pass_by_ref, reason = "serde's signature")]
const fn is_auto_backend(backend: &MasterKeyBackend) -> bool {
    backend.is_auto()
}

#[allow(clippy::trivially_copy_pass_by_ref, reason = "serde's signature")]
fn kind_out<S: Serializer>(kind: &StoreKind, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(kind.as_str())
}

fn kind_in<'de, D: Deserializer<'de>>(d: D) -> Result<StoreKind, D::Error> {
    String::deserialize(d)?.parse().map_err(serde::de::Error::custom)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keychain_unless_chosen_and_names_are_checked() {
        let s: SecretStoreSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(s, SecretStoreSettings::default());
        let s: SecretStoreSettings = serde_json::from_str(r#"{"kind":"1password"}"#).unwrap();
        assert_eq!(s.kind, StoreKind::OnePassword);
        assert_eq!(serde_json::to_value(&s).unwrap()["kind"], "1password");
        let blank = SecretStoreSettings {
            onepassword_vault: "  ".into(),
            ..SecretStoreSettings::default()
        };
        assert_eq!(blank.checked(), Err(PlaceError::Name));
        let other = SecretStoreSettings {
            bitwarden_collection: Some("a b".into()),
            ..SecretStoreSettings::default()
        };
        assert_eq!(other.checked(), Err(PlaceError::Collection));
        let flag = SecretStoreSettings {
            bitwarden_folder: "--session".into(),
            ..SecretStoreSettings::default()
        };
        assert_eq!(flag.checked(), Err(PlaceError::Name), "never taken as an option");
        let mut a = SecretStoreSettings::default();
        assert!(!a.elsewhere_than(&SecretStoreSettings::default()));
        a.onepassword_vault = "Work".into();
        assert!(!a.elsewhere_than(&SecretStoreSettings::default()), "not in use");
        a.kind = StoreKind::OnePassword;
        assert!(a.elsewhere_than(&SecretStoreSettings::default()));
    }

    #[test]
    fn master_key_backend_serde_and_parse_roundtrip() {
        let default = SecretStoreSettings::default();
        assert_eq!(default.master_key_backend, MasterKeyBackend::Auto);
        let serialized = serde_json::to_value(&default).unwrap();
        assert!(
            serialized.get("master_key_backend").is_none(),
            "Auto must be omitted for backwards compatibility"
        );

        for (raw, expected) in [
            ("auto", MasterKeyBackend::Auto),
            ("keyfile", MasterKeyBackend::Keyfile),
            ("keychain", MasterKeyBackend::Keychain),
        ] {
            assert_eq!(raw.parse::<MasterKeyBackend>().unwrap(), expected);
            assert_eq!(expected.as_str(), raw);
            assert_eq!(expected.to_string(), raw);
            assert_eq!(expected.is_auto(), expected == MasterKeyBackend::Auto);
        }
        assert!("bogus".parse::<MasterKeyBackend>().is_err());

        let keyfile: SecretStoreSettings =
            serde_json::from_str(r#"{"master_key_backend":"keyfile"}"#).unwrap();
        assert_eq!(keyfile.master_key_backend, MasterKeyBackend::Keyfile);
        assert_eq!(
            serde_json::to_value(&keyfile).unwrap()["master_key_backend"],
            "keyfile"
        );

        let keychain: SecretStoreSettings =
            serde_json::from_str(r#"{"master_key_backend":"keychain"}"#).unwrap();
        assert_eq!(keychain.master_key_backend, MasterKeyBackend::Keychain);
        assert_eq!(
            serde_json::to_value(&keychain).unwrap()["master_key_backend"],
            "keychain"
        );
    }
}
