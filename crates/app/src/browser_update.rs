//! Upstream Camoufox browser release checking: compares the locally installed
//! Camoufox override tag (if any) or the guest image's browser version against
//! the latest GitHub release. Network access stays behind the [`CamoufoxReleases`]
//! port so the application layer remains I/O-free.

use std::cmp::Ordering;

use crate::error::{AppError, StepExt};
use crate::image_ports::{BaseImage, BrowserOverride};
use crate::ports::{ImageCatalog, PortResult};

/// Camoufox tag pinned by `image/builder/build-browser.sh`.
pub const PINNED_CAMOUFOX_TAG: &str = "v159.0-beta.43";

/// Maximum numeric segments supported in a release tag's core version.
const MAX_CORE_SEGMENTS: usize = 4;
const MIN_CORE_SEGMENTS: usize = 2;
/// Maximum length of a Camoufox release tag used in state and file paths.
const MAX_TAG_LEN: usize = 64;

/// Returns `true` when `tag` is safe to record and embed in file paths:
/// non-empty, at most 64 ASCII characters in `[A-Za-z0-9._-]`, never starting
/// with `.` or `-`, and never containing `..`.
#[must_use]
pub fn is_valid_camoufox_tag(tag: &str) -> bool {
    !tag.is_empty()
        && tag.len() <= MAX_TAG_LEN
        && !tag.starts_with('.')
        && !tag.starts_with('-')
        && !tag.contains("..")
        && tag
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// Why checking or downloading an upstream Camoufox release failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum BrowserUpdateError {
    /// GitHub API returned 429, or 403 with no requests left (rate-limited).
    #[error("GitHub Releases rate limit reached: try again later")]
    RateLimited,
    /// A proxy or filter of the network refused the request.
    #[error("a proxy or filter of this network refused the request")]
    Blocked,
    /// The secure connection's certificate is not trusted: something on the
    /// network or the computer intercepts it.
    #[error("a proxy or security software on this network intercepts secure connections")]
    UntrustedCertificate,
    /// Going straight out failed while the computer's proxy is set by an
    /// automatic configuration the app does not use.
    #[error(
        "This computer finds its proxy through an automatic configuration, which anclav does not use. \
         In Terminal, run: launchctl setenv ANCLAV_HOST_PROXY http://<proxy>:<port> with the address of \
         your proxy, then quit and reopen anclav."
    )]
    AutomaticProxy,
    /// GitHub Releases endpoint returned 404.
    #[error("Camoufox releases were not found on GitHub")]
    NotFound,
    /// Request timed out before GitHub answered.
    #[error("checking GitHub Releases timed out")]
    TimedOut,
    /// Could not reach GitHub Releases from this computer.
    #[error("could not reach GitHub Releases from this computer")]
    Unreachable,
    /// Response exceeded limits, was invalid JSON, or listed no published releases.
    #[error("GitHub Releases returned an unreadable response")]
    Malformed,
    /// The latest release has no downloadable Linux arm64 asset.
    #[error("the latest Camoufox release has no Linux arm64 asset")]
    NoArm64Asset,
    /// The download exceeded the allowed size cap.
    #[error("the Camoufox download exceeded the allowed size limit")]
    TooLarge,
    /// The downloaded archive's SHA-256 digest did not match GitHub's digest, or
    /// GitHub gave none to check it against (it is then never downloaded).
    #[error("the downloaded Camoufox archive failed its SHA-256 check")]
    ChecksumMismatch,
    /// The downloaded bytes do not start with a valid ZIP header.
    #[error("the downloaded Camoufox file is not a valid ZIP archive")]
    InvalidArchive,
    /// The person cancelled the download.
    #[error("the Camoufox download was cancelled")]
    Cancelled,
}

/// Latest published Camoufox browser release fetched from GitHub Releases.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CamoufoxRelease {
    pub tag_name: String,
    pub name: Option<String>,
    pub published_at: Option<String>,
    pub html_url: Option<String>,
    pub release_notes: String,
    pub prerelease: bool,
    pub has_arm64_asset: bool,
    pub asset_name: Option<String>,
    pub asset_url: Option<String>,
    pub asset_bytes: Option<u64>,
    pub asset_sha256: Option<String>,
}

/// Port for querying upstream Camoufox releases from this computer.
pub trait CamoufoxReleases {
    fn latest(&self) -> PortResult<CamoufoxRelease>;
}

/// Result of comparing the active browser version against upstream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrowserUpdateReport {
    pub current_tag: String,
    pub latest: CamoufoxRelease,
    pub update_available: bool,
    pub browser_installed_in_image: bool,
    pub override_installed: bool,
    pub override_tag: Option<String>,
}

/// Checks whether a newer Camoufox release exists upstream than what is
/// installed locally (an installed override, else the guest image's recorded
/// version, else the build's pinned version).
#[derive(Debug)]
pub struct BrowserUpdateService<'a, R, I> {
    pub releases: &'a R,
    pub images: &'a I,
}

impl<R: CamoufoxReleases, I: ImageCatalog> BrowserUpdateService<'_, R, I> {
    pub fn check(&self) -> Result<BrowserUpdateReport, AppError> {
        let current_image = self.images.current().step("find the guest image")?;
        let browser_installed_in_image = current_image
            .as_ref()
            .is_some_and(|img| img.browser_layer.is_some());
        let recorded = self
            .images
            .current_browser_version()
            .step("read the guest image browser version")?;
        let base_tag = base_camoufox_tag(recorded.as_deref());
        let override_tag = self
            .images
            .browser_override_tag()
            .step("read the installed browser update")?
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty() && override_beats_image(v, base_tag));
        let override_installed = override_tag.is_some();
        let current_tag = override_tag.clone().unwrap_or_else(|| base_tag.to_owned());
        let latest = self
            .releases
            .latest()
            .step("check for Camoufox browser updates")?;
        let update_available = is_newer_tag(&current_tag, &latest.tag_name);
        Ok(BrowserUpdateReport {
            current_tag,
            latest,
            update_available,
            browser_installed_in_image,
            override_installed,
            override_tag,
        })
    }
}

/// Resolves the guest image's base Camoufox tag, falling back to
/// [`PINNED_CAMOUFOX_TAG`] when the image manifest did not record one.
#[must_use]
pub fn base_camoufox_tag(recorded: Option<&str>) -> &str {
    recorded
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .unwrap_or(PINNED_CAMOUFOX_TAG)
}

/// Returns `true` when `override_tag` is strictly newer than `base_tag`, so
/// the local Camoufox override should take precedence over the guest image's
/// baked-in browser.
#[must_use]
pub fn override_beats_image(override_tag: &str, base_tag: &str) -> bool {
    is_newer_tag(base_tag, override_tag)
}

/// Returns the installed local Camoufox override only when its tag is strictly
/// newer than the current guest image's Camoufox tag (or [`PINNED_CAMOUFOX_TAG`]).
pub fn active_browser_override(images: &impl ImageCatalog) -> Result<Option<BrowserOverride>, AppError> {
    let Some(installed) = images
        .browser_override()
        .step("read the installed browser update")?
    else {
        return Ok(None);
    };
    let recorded = images
        .current_browser_version()
        .step("read the guest image browser version")?;
    let base_tag = base_camoufox_tag(recorded.as_deref());
    Ok(override_beats_image(&installed.tag, base_tag).then_some(installed))
}

/// Active Camoufox override SHA-256 for local VMs booting `current_image`
/// (`None` when the image has no browser layer or no strictly newer override is
/// installed).
pub fn active_browser_override_sha256(
    current_image: Option<&BaseImage>,
    images: &impl ImageCatalog,
) -> Result<Option<String>, AppError> {
    if current_image.is_none_or(|img| img.browser_layer.is_none()) {
        return Ok(None);
    }
    Ok(active_browser_override(images)?.map(|ov| ov.sha256))
}

/// Returns `true` when `latest` represents a strictly newer version than
/// `current`. Supports semver tags with optional leading `v`, 2-to-4 numeric
/// core components, `+build` metadata (ignored per `SemVer` 2.0.0), and
/// pre-release suffixes such as `-alpha.N`, `-beta.N`, `-rc.N`.
#[must_use]
pub fn is_newer_tag(current: &str, latest: &str) -> bool {
    match (ParsedTag::parse(current), ParsedTag::parse(latest)) {
        (Some(cur), Some(lat)) => lat > cur,
        _ => false,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum PreIdent {
    Num(u64),
    Text(String),
}

impl Ord for PreIdent {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Self::Num(a), Self::Num(b)) => a.cmp(b),
            (Self::Text(a), Self::Text(b)) => a.cmp(b),
            // SemVer 2.0.0 §11.4.3: numeric identifiers always have lower precedence than text.
            (Self::Num(_), Self::Text(_)) => Ordering::Less,
            (Self::Text(_), Self::Num(_)) => Ordering::Greater,
        }
    }
}

impl PartialOrd for PreIdent {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedTag {
    core: [u64; MAX_CORE_SEGMENTS],
    prerelease: Option<Vec<PreIdent>>,
}

impl ParsedTag {
    fn parse(raw: &str) -> Option<Self> {
        let trimmed = raw.trim();
        let without_v = trimmed
            .strip_prefix('v')
            .or_else(|| trimmed.strip_prefix('V'))
            .unwrap_or(trimmed);
        // Strip build metadata (+...) per SemVer 2.0.0 §10.
        let without_build = without_v.split_once('+').map_or(without_v, |(head, _)| head);
        let (core_str, pre_str) = match without_build.split_once('-') {
            Some((head, tail)) => (head, Some(tail)),
            None => (without_build, None),
        };
        let parts: Vec<&str> = core_str.split('.').collect();
        if !(MIN_CORE_SEGMENTS..=MAX_CORE_SEGMENTS).contains(&parts.len()) {
            return None;
        }
        let mut core = [0u64; MAX_CORE_SEGMENTS];
        for (slot, part) in core.iter_mut().zip(parts) {
            if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            *slot = part.parse::<u64>().ok()?;
        }
        let prerelease = match pre_str {
            None => None,
            Some(pre) => {
                if pre.is_empty() {
                    return None;
                }
                let mut idents = Vec::new();
                for seg in pre.split('.') {
                    if seg.is_empty() {
                        return None;
                    }
                    if seg.bytes().all(|b| b.is_ascii_digit()) {
                        idents.push(PreIdent::Num(seg.parse::<u64>().ok()?));
                    } else {
                        idents.push(PreIdent::Text(seg.to_ascii_lowercase()));
                    }
                }
                Some(idents)
            }
        };
        Some(Self { core, prerelease })
    }
}

impl Ord for ParsedTag {
    fn cmp(&self, other: &Self) -> Ordering {
        self.core.cmp(&other.core).then_with(|| {
            // A stable release (None) has higher precedence than any pre-release (Some).
            match (&self.prerelease, &other.prerelease) {
                (None, None) => Ordering::Equal,
                (None, Some(_)) => Ordering::Greater,
                (Some(_), None) => Ordering::Less,
                (Some(a), Some(b)) => a.cmp(b),
            }
        })
    }
}

impl PartialOrd for ParsedTag {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[cfg(test)]
#[path = "browser_update_tests.rs"]
mod tests;
