//! What the guest agent is told to install: for each package a checked download,
//! how it is unpacked and which commands it puts on the PATH. Every value is checked
//! here, so a malformed plan is refused while decoding, before the agent acts.

use std::fmt::Write as _;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use super::Harness;
use super::launch::LaunchVar;
use super::permission::{PermissionMode, append_launcher_exec_with_account, needs_launcher};

#[derive(Debug, Error, PartialEq, Eq)]
pub enum PlanError {
    #[error("not a plain name: {0}")]
    Name(String),
    #[error("not a relative path of plain names: {0}")]
    Path(String),
    #[error("not an https URL: {0}")]
    Url(String),
    #[error("not a digest: {0}")]
    Digest(String),
    #[error("not plain text for a launcher: {0}")]
    Text(String),
}

/// A folder or command name: lower-case letters, digits, `.`, `_`, `-`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct PlainName(String);

impl PlainName {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for PlainName {
    type Error = PlanError;
    fn try_from(s: String) -> Result<Self, PlanError> {
        let ok = (1..=64).contains(&s.len())
            && s.bytes().next().is_some_and(|b| b.is_ascii_alphanumeric())
            && s.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-".contains(&b));
        if ok { Ok(Self(s)) } else { Err(PlanError::Name(s)) }
    }
}

impl From<PlainName> for String {
    fn from(n: PlainName) -> Self {
        n.0
    }
}

/// A path inside an unpacked package: relative, plain names, no `.` or `..`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct InnerPath(String);

impl InnerPath {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for InnerPath {
    type Error = PlanError;
    fn try_from(s: String) -> Result<Self, PlanError> {
        let ok = (1..=256).contains(&s.len())
            && s.split('/').all(|part| {
                !part.is_empty()
                    && part != "."
                    && part != ".."
                    && part
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"._-+@".contains(&b))
            });
        if ok { Ok(Self(s)) } else { Err(PlanError::Path(s)) }
    }
}

impl From<InnerPath> for String {
    fn from(p: InnerPath) -> Self {
        p.0
    }
}

/// An https URL without anything a command line could take for more.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct HttpsUrl(String);

impl HttpsUrl {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for HttpsUrl {
    type Error = PlanError;
    fn try_from(s: String) -> Result<Self, PlanError> {
        let ok = s.len() <= 512
            && s.strip_prefix("https://").is_some_and(|rest| !rest.is_empty())
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-._~:/?=&%@+".contains(&b));
        if ok { Ok(Self(s)) } else { Err(PlanError::Url(s)) }
    }
}

impl From<HttpsUrl> for String {
    fn from(u: HttpsUrl) -> Self {
        u.0
    }
}

/// The digest a vendor publishes for an artifact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "RawDigest", into = "RawDigest")]
pub enum Digest {
    /// Lower-case hex.
    Sha256(String),
    /// Lower-case hex.
    Sha512(String),
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "algorithm", content = "value", rename_all = "lowercase")]
enum RawDigest {
    Sha256(String),
    Sha512(String),
}

impl TryFrom<RawDigest> for Digest {
    type Error = PlanError;
    fn try_from(d: RawDigest) -> Result<Self, PlanError> {
        let hex = |h: &str, len: usize| {
            h.len() == len
                && h.bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        };
        match d {
            RawDigest::Sha256(h) if hex(&h, 64) => Ok(Self::Sha256(h)),
            RawDigest::Sha512(h) if hex(&h, 128) => Ok(Self::Sha512(h)),
            RawDigest::Sha256(x) | RawDigest::Sha512(x) => Err(PlanError::Digest(x)),
        }
    }
}

impl From<Digest> for RawDigest {
    fn from(d: Digest) -> Self {
        match d {
            Digest::Sha256(h) => Self::Sha256(h),
            Digest::Sha512(b) => Self::Sha512(b),
        }
    }
}

/// How an artifact becomes the package's folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Packing {
    /// One executable, kept as `name`.
    File {
        name: PlainName,
    },
    /// One executable compressed with zstd; the digest is the download's.
    Zstd {
        name: PlainName,
    },
    TarGz,
}

/// One package to install: `/opt/harness/<id>/<version>`, its commands linked into
/// `/usr/local/bin`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Install {
    pub id: PlainName,
    pub version: PlainName,
    pub url: HttpsUrl,
    pub digest: Digest,
    pub packing: Packing,
    /// Command name and the file it runs, inside the package's folder.
    pub commands: Vec<(PlainName, InnerPath)>,
    /// Variables its commands run without (the keys of a harness that signs in,
    /// what makes a tool think it cannot open a browser).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub without: Vec<VarName>,
    /// Variables its commands run with (Claude Code pointed at an endpoint).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub with: Vec<LaunchVar>,
    /// Default permission mode applied by this command's launcher inside the VM.
    #[serde(default, skip_serializing_if = "PermissionMode::is_ask")]
    pub permission_mode: PermissionMode,
    /// Whether its launcher points it at the account in use (ADR 0037): a
    /// harness signed in to, of those whose folder moves by a variable.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub accounts: bool,
}

/// The first line of a command's launcher: how one is told from a plain link.
pub const LAUNCHER_START: &str = "#!/bin/sh\n";

impl Install {
    /// The script a command is when it runs with a changed environment or
    /// permission mode; `None` when a plain link does. Names, paths and texts
    /// are plain (checked when decoded), so single quotes are all the quoting
    /// needed.
    pub fn launcher(&self, target: &str) -> Option<String> {
        let account = self
            .accounts
            .then(|| Harness::from_id(self.id.as_str()).and_then(Harness::account_launch))
            .flatten();
        if self.without.is_empty()
            && self.with.is_empty()
            && account.is_none()
            && !needs_launcher(self.id.as_str(), self.permission_mode)
        {
            return None;
        }
        let mut s = LAUNCHER_START.to_owned();
        if !self.without.is_empty() {
            let names: Vec<&str> = self.without.iter().map(VarName::as_str).collect();
            let _ = writeln!(s, "unset {}", names.join(" "));
        }
        for v in &self.with {
            let _ = writeln!(s, "export {}={}", v.name.as_str(), v.value.shell());
        }
        s.push_str(account.as_deref().unwrap_or_default());
        let agy_account = self.accounts && self.id.as_str() == "antigravity";
        append_launcher_exec_with_account(
            &mut s,
            self.id.as_str(),
            self.permission_mode,
            target,
            agy_account,
        );
        Some(s)
    }
}

/// An environment variable's name: upper-case letters, digits, `_`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct VarName(String);

impl VarName {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// A name built from checked parts (an endpoint's name in capitals).
    pub(crate) fn derived(s: String) -> Self {
        debug_assert!(Self::try_from(s.clone()).is_ok(), "{s}");
        Self(s)
    }
}

impl TryFrom<String> for VarName {
    type Error = PlanError;
    fn try_from(s: String) -> Result<Self, PlanError> {
        let ok = (1..=64).contains(&s.len())
            && !s.starts_with(|c: char| c.is_ascii_digit())
            && s.bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_');
        if ok { Ok(Self(s)) } else { Err(PlanError::Name(s)) }
    }
}

impl From<VarName> for String {
    fn from(v: VarName) -> Self {
        v.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_values_pass() {
        for bad in ["", "../x", "A", ".hidden", "a b"] {
            assert!(PlainName::try_from(bad.to_owned()).is_err(), "{bad:?}");
        }
        for bad in ["../x", "a//b", "/abs", "a/./b", "a/$(x)"] {
            assert!(InnerPath::try_from(bad.to_owned()).is_err(), "{bad:?}");
        }
        for bad in [
            "http://x.example/a",
            "https://",
            "https://x.example/a b",
            "https://x/`id`",
        ] {
            assert!(HttpsUrl::try_from(bad.to_owned()).is_err(), "{bad:?}");
        }
        let d: Result<Digest, _> = serde_json::from_str(r#"{"algorithm":"sha256","value":"abc"}"#);
        assert!(d.is_err());
        let ok: Digest = serde_json::from_str(&format!(
            r#"{{"algorithm":"sha256","value":"{}"}}"#,
            "a".repeat(64)
        ))
        .unwrap();
        assert_eq!(ok, Digest::Sha256("a".repeat(64)));
    }
}
