//! Strict `SemVer` 2.0 parsing and precedence ordering for desktop app versions.

use std::cmp::Ordering;
use std::fmt;

use crate::app_update::AppUpdateError;

/// Strict `SemVer` 2.0 version (`MAJOR.MINOR.PATCH[-PRERELEASE]`), with optional
/// leading `v`/`V` stripped on parse. Build metadata (`+...`) is ignored during
/// precedence comparison per `SemVer` 2.0.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemVer {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub prerelease: Vec<PreId>,
}

/// A single dot-separated `SemVer` pre-release identifier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreId {
    Numeric(u64),
    AlphaNum(String),
}

impl Ord for PreId {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Self::Numeric(a), Self::Numeric(b)) => a.cmp(b),
            (Self::Numeric(_), Self::AlphaNum(_)) => Ordering::Less,
            (Self::AlphaNum(_), Self::Numeric(_)) => Ordering::Greater,
            (Self::AlphaNum(a), Self::AlphaNum(b)) => a.cmp(b),
        }
    }
}

impl PartialOrd for PreId {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for SemVer {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(
                || match (self.prerelease.is_empty(), other.prerelease.is_empty()) {
                    (true, true) => Ordering::Equal,
                    (true, false) => Ordering::Greater,
                    (false, true) => Ordering::Less,
                    (false, false) => self.prerelease.cmp(&other.prerelease),
                },
            )
    }
}

impl PartialOrd for SemVer {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for SemVer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        if !self.prerelease.is_empty() {
            f.write_str("-")?;
            for (i, id) in self.prerelease.iter().enumerate() {
                if i > 0 {
                    f.write_str(".")?;
                }
                match id {
                    PreId::Numeric(n) => write!(f, "{n}")?,
                    PreId::AlphaNum(s) => f.write_str(s)?,
                }
            }
        }
        Ok(())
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
    let (without_build, build) = match without_v.split_once('+') {
        Some((head, meta)) => (head, Some(meta)),
        None => (without_v, None),
    };
    if let Some(meta) = build {
        validate_build_metadata(meta)?;
    }
    let (core, pre_raw) = match without_build.split_once('-') {
        Some((c, p)) => (c, Some(p)),
        None => (without_build, None),
    };
    let mut parts = core.split('.');
    let major = parse_numeric_part(parts.next().ok_or(AppUpdateError::Malformed)?)?;
    let minor = parse_numeric_part(parts.next().ok_or(AppUpdateError::Malformed)?)?;
    let patch = parse_numeric_part(parts.next().ok_or(AppUpdateError::Malformed)?)?;
    if parts.next().is_some() {
        return Err(AppUpdateError::Malformed);
    }
    let prerelease = match pre_raw {
        Some(raw_pre) => parse_prerelease(raw_pre)?,
        None => Vec::new(),
    };
    Ok(SemVer {
        major,
        minor,
        patch,
        prerelease,
    })
}

/// Returns `true` iff `latest` is strictly newer than `current` by `SemVer` 2.0.
pub fn is_newer_version(current: &str, latest: &str) -> Result<bool, AppUpdateError> {
    Ok(parse_semver(latest)? > parse_semver(current)?)
}

fn parse_numeric_part(part: &str) -> Result<u64, AppUpdateError> {
    if part.is_empty()
        || (part.len() > 1 && part.starts_with('0'))
        || !part.bytes().all(|b| b.is_ascii_digit())
    {
        return Err(AppUpdateError::Malformed);
    }
    part.parse::<u64>().map_err(|_| AppUpdateError::Malformed)
}

fn parse_prerelease(raw: &str) -> Result<Vec<PreId>, AppUpdateError> {
    if raw.is_empty() {
        return Err(AppUpdateError::Malformed);
    }
    let mut out = Vec::new();
    for seg in raw.split('.') {
        if seg.is_empty() || !seg.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
            return Err(AppUpdateError::Malformed);
        }
        if seg.bytes().all(|b| b.is_ascii_digit()) {
            out.push(PreId::Numeric(parse_numeric_part(seg)?));
        } else {
            out.push(PreId::AlphaNum(seg.to_owned()));
        }
    }
    Ok(out)
}

fn validate_build_metadata(meta: &str) -> Result<(), AppUpdateError> {
    if meta.is_empty() {
        return Err(AppUpdateError::Malformed);
    }
    for seg in meta.split('.') {
        if seg.is_empty() || !seg.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
            return Err(AppUpdateError::Malformed);
        }
    }
    Ok(())
}
