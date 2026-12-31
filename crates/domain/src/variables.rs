//! The person's own secret variables (ADR 0016): any name and value, kept in the
//! vault and set in the machine's sessions as the providers' keys are, so a tool
//! Anclav knows nothing of gets its key too. The providers are presets of this:
//! a key set as the names their tools read.

use std::fmt;

use serde::{Deserialize, Serialize};
use thiserror::Error;
use zeroize::{Zeroize, ZeroizeOnDrop};

const NAME_MAX: usize = 64;
const VALUE_MAX: usize = 4096;

/// Names the system, the shell or the session itself sets or reads: a value from
/// the person would break the session or run code in it.
const SYSTEM_NAMES: [&str; 26] = [
    "PATH",
    "HOME",
    "USER",
    "LOGNAME",
    "SHELL",
    "TERM",
    "LANG",
    "LANGUAGE",
    "TZ",
    "PWD",
    "OLDPWD",
    "SHLVL",
    "HOSTNAME",
    "MAIL",
    "TMPDIR",
    "DISPLAY",
    "BROWSER",
    "IFS",
    "ENV",
    "BASH_ENV",
    "PROMPT_COMMAND",
    "CDPATH",
    "PS1",
    "PS2",
    "PS3",
    "PS4",
];
const SYSTEM_PREFIXES: [&str; 6] = ["LD_", "LC_", "SSH_", "XDG_", "DYLD_", "BASH_FUNC"];

#[derive(Debug, Error, PartialEq, Eq)]
pub enum VariableError {
    #[error("a variable's name is 1–64 capital letters, digits and `_`, starting with a letter")]
    BadName,
    #[error("{0} belongs to the system or the session; choose another name")]
    System(String),
    #[error("{0} is set by a provider's or an endpoint's key; set it there")]
    Taken(String),
    #[error("a value is 1–4096 visible characters, without spaces or line breaks")]
    BadValue,
}

/// A secret variable's name.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct SecretName(String);

impl SecretName {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for SecretName {
    type Error = VariableError;
    fn try_from(s: String) -> Result<Self, VariableError> {
        let ok = (1..=NAME_MAX).contains(&s.len())
            && s.starts_with(|c: char| c.is_ascii_uppercase())
            && s.bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_');
        if !ok {
            return Err(VariableError::BadName);
        }
        if SYSTEM_NAMES.contains(&s.as_str()) || SYSTEM_PREFIXES.iter().any(|p| s.starts_with(p)) {
            return Err(VariableError::System(s));
        }
        Ok(Self(s))
    }
}

impl From<SecretName> for String {
    fn from(n: SecretName) -> Self {
        n.0
    }
}

impl fmt::Display for SecretName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A secret value: visible ASCII on one line, so it is handed on as `NAME=value`
/// without quoting. Never printed (its `Debug` hides it; no `Display`).
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct SecretValue(String);

impl SecretValue {
    /// The value itself, for the one place that hands it on.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for SecretValue {
    type Error = VariableError;
    fn try_from(s: String) -> Result<Self, VariableError> {
        let ok = (1..=VALUE_MAX).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_graphic());
        if ok {
            Ok(Self(s))
        } else {
            Err(VariableError::BadValue)
        }
    }
}

impl From<SecretValue> for String {
    fn from(mut v: SecretValue) -> Self {
        std::mem::take(&mut v.0)
    }
}

impl Drop for SecretValue {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

impl ZeroizeOnDrop for SecretValue {}

impl From<crate::provider::ApiKey> for SecretValue {
    fn from(k: crate::provider::ApiKey) -> Self {
        Self(String::from(k))
    }
}

impl fmt::Debug for SecretValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretValue(***)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_plain_and_never_the_systems() {
        assert!(SecretName::try_from("HF_TOKEN".to_owned()).is_ok());
        for bad in ["", "hf_token", "1X", "A-B", "A B", &"A".repeat(65)] {
            assert_eq!(
                SecretName::try_from(bad.to_owned()),
                Err(VariableError::BadName),
                "{bad:?}"
            );
        }
        for system in [
            "PATH",
            "LD_PRELOAD",
            "BASH_ENV",
            "SSH_AUTH_SOCK",
            "PS1",
            "BASH_FUNC_X",
        ] {
            assert!(
                matches!(
                    SecretName::try_from(system.to_owned()),
                    Err(VariableError::System(_))
                ),
                "{system}"
            );
        }
    }

    #[test]
    fn values_are_one_visible_line_and_never_shown() {
        fn wiped_on_drop<T: ZeroizeOnDrop>(_: &T) {}
        let v = SecretValue::try_from("hf_aB+c/d=e@f".to_owned()).unwrap();
        wiped_on_drop(&v);
        assert_eq!(format!("{v:?}"), "SecretValue(***)");
        for bad in ["", "a b", "a\nb", "é", &"x".repeat(4097)] {
            assert_eq!(
                SecretValue::try_from(bad.to_owned()),
                Err(VariableError::BadValue),
                "{bad:?}"
            );
        }
    }
}
