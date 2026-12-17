//! Strict `SemVer` 2.0 parsing and precedence ordering for desktop app versions,
//! backed by the `semver` crate.

use std::fmt;

use semver::{BuildMetadata, Version};

use crate::app_update::AppUpdateError;

/// Strict `SemVer` 2.0 version (`MAJOR.MINOR.PATCH[-PRERELEASE]`), with optional
/// leading `v`/`V` stripped on parse. Build metadata (`+...`) is validated on
/// parse and dropped so `Display`, `PartialEq`, and `Ord` strictly follow
/// `SemVer` 2.0 precedence.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct SemVer(Version);

impl fmt::Display for SemVer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// Parses a strict `SemVer` 2.0 string (accepting an optional leading `v`/`V`).
pub fn parse_semver(raw: &str) -> Result<SemVer, AppUpdateError> {
    if raw.bytes().any(|b| b.is_ascii_control()) {
        return Err(AppUpdateError::Malformed);
    }
    let trimmed = raw.trim();
    let without_v = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);
    let mut version = Version::parse(without_v).map_err(|_| AppUpdateError::Malformed)?;
    version.build = BuildMetadata::EMPTY;
    Ok(SemVer(version))
}

/// Returns `true` iff `latest` is strictly newer than `current` by `SemVer` 2.0.
pub fn is_newer_version(current: &str, latest: &str) -> Result<bool, AppUpdateError> {
    Ok(parse_semver(latest)? > parse_semver(current)?)
}
