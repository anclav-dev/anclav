//! What the app puts on a server (ADR 0019, Phase 2): the remote part (the VMM,
//! libkrun and the helper, one tarball per architecture) in a folder of the
//! server user's, and the short POSIX scripts the app runs there to put it in
//! place. Every value that reaches a script is checked here, so none of it needs
//! quoting in the server's shell.

use std::fmt;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// The folder when the person names none, under the server user's home.
pub const DEFAULT_FOLDER: &str = ".local/share/anclav";
/// The helper in each version's folder.
pub const HELPER: &str = "anclav-remote";
/// What [`prepare`] prints before the data folder's absolute path.
pub const FOLDER_LINE: &str = "folder=";
/// What [`prepare`] prints before the sha256 of the version already unpacked.
pub const UNPACKED_LINE: &str = "unpacked=";
const VERSION_MAX: usize = 40;
const FOLDER_MAX: usize = 200;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum PartError {
    #[error("a folder on the server is an absolute path of letters, digits, '.', '-', '_' and '/'")]
    Folder,
    #[error("a remote part's version is 1–{VERSION_MAX} letters, digits, '.', '-' or '+'")]
    Version,
    #[error("a sha256 is 64 lowercase hex digits")]
    Sha256,
    #[error("a name on the server is letters, digits and '-', not first")]
    Name,
    #[error("the server's helper printed something else than expected")]
    Output,
}

/// Only characters the server's shell takes as they are.
fn plain(text: &str, extra: &[u8]) -> bool {
    text.bytes()
        .all(|b| b.is_ascii_alphanumeric() || extra.contains(&b))
}

/// A folder on the server the person chose for the app's files (for example
/// inside their own encrypted volume).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct RemoteFolder(String);

impl TryFrom<&str> for RemoteFolder {
    type Error = PartError;
    fn try_from(s: &str) -> Result<Self, PartError> {
        let trimmed = s.trim_end_matches('/');
        let ok = trimmed.starts_with('/')
            && trimmed.len() > 1
            && trimmed.len() <= FOLDER_MAX
            && !trimmed.contains("//")
            && !trimmed.split('/').any(|p| p == "." || p == "..")
            && plain(trimmed, b"/.-_");
        ok.then(|| Self(trimmed.to_owned())).ok_or(PartError::Folder)
    }
}

impl TryFrom<String> for RemoteFolder {
    type Error = PartError;
    fn try_from(s: String) -> Result<Self, PartError> {
        Self::try_from(s.as_str())
    }
}

impl From<RemoteFolder> for String {
    fn from(f: RemoteFolder) -> Self {
        f.0
    }
}

impl RemoteFolder {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A remote part's version, as its tarball's manifest names it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct PartVersion(String);

impl TryFrom<&str> for PartVersion {
    type Error = PartError;
    fn try_from(s: &str) -> Result<Self, PartError> {
        let ok = !s.is_empty() && s.len() <= VERSION_MAX && !s.starts_with(['.', '-']) && plain(s, b".-+");
        ok.then(|| Self(s.to_owned())).ok_or(PartError::Version)
    }
}

impl TryFrom<String> for PartVersion {
    type Error = PartError;
    fn try_from(s: String) -> Result<Self, PartError> {
        Self::try_from(s.as_str())
    }
}

impl From<PartVersion> for String {
    fn from(v: PartVersion) -> Self {
        v.0
    }
}

impl fmt::Display for PartVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl PartVersion {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A sha256 in lowercase hex.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Sha256Hex(String);

impl TryFrom<&str> for Sha256Hex {
    type Error = PartError;
    fn try_from(s: &str) -> Result<Self, PartError> {
        let ok = s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
        ok.then(|| Self(s.to_owned())).ok_or(PartError::Sha256)
    }
}

impl TryFrom<String> for Sha256Hex {
    type Error = PartError;
    fn try_from(s: String) -> Result<Self, PartError> {
        Self::try_from(s.as_str())
    }
}

impl From<Sha256Hex> for String {
    fn from(v: Sha256Hex) -> Self {
        v.0
    }
}

impl Sha256Hex {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The line that sets `D` to the data folder at the top of every script.
pub fn folder_line(folder: Option<&RemoteFolder>) -> String {
    match folder {
        Some(f) => format!("D={}\n", f.as_str()),
        None => format!("D=\"$HOME/{DEFAULT_FOLDER}\"\n"),
    }
}

/// Makes the data folder (private to the user) and prints its absolute path and
/// the sha256 of `version` when that version is unpacked there already.
pub fn prepare(folder: Option<&RemoteFolder>, version: &PartVersion) -> String {
    format!(
        "{}set -e\numask 077\nmkdir -p \"$D/versions\"\ncd \"$D\"\necho \"{FOLDER_LINE}$(pwd -P)\"\n\
         if [ -f versions/{v}/.sha256 ] && [ -x versions/{v}/{HELPER} ]; then \
         echo \"{UNPACKED_LINE}$(cat versions/{v}/.sha256)\"; fi\n",
        folder_line(folder),
        v = version.as_str(),
    )
}

/// The tarball's place on the server while it is unpacked: `<folder>/versions/<v>.tar.gz`.
pub fn tarball_path(absolute: &RemoteFolder, version: &PartVersion) -> String {
    format!("{}/versions/{}.tar.gz", absolute.as_str(), version.as_str())
}

/// Unpacks the uploaded tarball into `versions/<v>/` (through a `.new` folder,
/// so a broken unpack never stands for the version), records its sha256 and
/// drops the tarball. A version a running machine uses keeps its files open:
/// replacing the folder does not touch them.
pub fn unpack(absolute: &RemoteFolder, version: &PartVersion, sha256: &Sha256Hex) -> String {
    format!(
        "set -e\numask 077\ncd {d}/versions\nrm -rf {v}.new\nmkdir {v}.new\n\
         tar -xzf {v}.tar.gz -C {v}.new\necho {s} > {v}.new/.sha256\n\
         rm -rf {v}\nmv {v}.new {v}\nrm -f {v}.tar.gz\n",
        d = absolute.as_str(),
        v = version.as_str(),
        s = sha256.as_str(),
    )
}

/// Runs the version's helper to put it in place: the machines' unit, lingering,
/// the `current` link, old versions no machine runs removed.
pub fn install(absolute: &RemoteFolder, version: &PartVersion) -> String {
    format!(
        "exec {d}/versions/{v}/{HELPER} install --data {d}\n",
        d = absolute.as_str(),
        v = version.as_str(),
    )
}

/// Takes the remote part off the server (the profiles' folders stay); nothing
/// to do where it is not installed.
pub fn uninstall(folder: Option<&RemoteFolder>) -> String {
    format!(
        "{}[ -x \"$D/current/{HELPER}\" ] || exit 0\nexec \"$D/current/{HELPER}\" uninstall --data \"$D\"\n",
        folder_line(folder)
    )
}

/// What [`prepare`] printed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prepared {
    pub folder: RemoteFolder,
    pub unpacked: Option<Sha256Hex>,
}

impl Prepared {
    pub fn parse(output: &str) -> Result<Self, PartError> {
        let line = |key: &str| output.lines().find_map(|l| l.strip_prefix(key)).map(str::trim);
        Ok(Self {
            folder: RemoteFolder::try_from(line(FOLDER_LINE).unwrap_or_default())?,
            unpacked: line(UNPACKED_LINE).and_then(|s| Sha256Hex::try_from(s).ok()),
        })
    }
}

#[cfg(test)]
#[path = "server_part_tests.rs"]
mod tests;
