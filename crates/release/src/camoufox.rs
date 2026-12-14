//! Checks GitHub Releases for newer Camoufox browser builds over HTTPS
//! (rustls with Mozilla `WebPki` roots). Requests go directly from this
//! computer, never through a profile's exit: Camoufox release metadata is
//! public and identical for every user.

use std::io::Read as _;
use std::time::Duration;

use anclav_app::{AdapterError, BrowserUpdateError, CamoufoxReleases};
pub use anclav_app::{CamoufoxRelease, PINNED_CAMOUFOX_TAG, is_newer_tag};
use serde::Deserialize;
use ureq::Agent;

use crate::proxy::{host_tls_config, resolve_host_proxy};

/// GitHub Releases API endpoint queried for recent Camoufox builds.
/// Uses `/releases?per_page=10` rather than `/releases/latest` because Camoufox
/// ships pre-releases (e.g. `v159.0-beta.43`) which `/releases/latest` skips.
pub const CAMOUFOX_RELEASES_URL: &str = "https://api.github.com/repos/daijro/camoufox/releases?per_page=10";

#[cfg(target_arch = "x86_64")]
pub(crate) const GUEST_ASSET_SUFFIX: &str = "lin.x86_64.zip";
#[cfg(not(target_arch = "x86_64"))]
pub(crate) const GUEST_ASSET_SUFFIX: &str = "lin.arm64.zip";
const GITHUB_HTML_PREFIX: &str = "https://github.com/";
const GITHUB_DOWNLOAD_PREFIX: &str = "https://github.com/daijro/camoufox/releases/download/";
const USER_AGENT: &str = "anclav";
const ACCEPT_GITHUB_JSON: &str = "application/vnd.github+json";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const GLOBAL_TIMEOUT: Duration = Duration::from_secs(20);
const MAX_RESPONSE_BYTES: u64 = 512 * 1024;
const MAX_REDIRECTS: u32 = 5;
const MAX_RELEASE_NOTES_CHARS: usize = 8_000;

/// Checks GitHub Releases for the latest published Camoufox release.
#[derive(Debug)]
pub struct CamoufoxReleaseCheck {
    url: String,
    https_only: bool,
    max_redirects: u32,
}

impl Default for CamoufoxReleaseCheck {
    fn default() -> Self {
        Self::new()
    }
}

impl CamoufoxReleaseCheck {
    /// Creates a checker targeting the upstream `daijro/camoufox` GitHub Releases API over HTTPS.
    #[must_use]
    pub fn new() -> Self {
        Self {
            url: CAMOUFOX_RELEASES_URL.to_owned(),
            https_only: true,
            max_redirects: MAX_REDIRECTS,
        }
    }

    /// Creates a checker targeting `url`. Strictly requires `https://` in
    /// production builds; loopback `http://` is permitted only in unit tests.
    pub fn with_url(url: &str) -> Result<Self, BrowserUpdateError> {
        let (parsed_url, https_only, max_redirects) = parse_endpoint(url)?;
        Ok(Self {
            url: parsed_url,
            https_only,
            max_redirects,
        })
    }

    /// Fetches up to 10 recent releases and returns the highest-version non-draft
    /// release that carries a `lin.arm64.zip` asset (or the highest-version
    /// non-draft release with `has_arm64_asset = false` if none yet carries an
    /// arm64 asset).
    pub fn check(&self) -> Result<CamoufoxRelease, BrowserUpdateError> {
        let agent = build_agent(self.https_only, self.max_redirects)?;
        let mut resp = agent
            .get(&self.url)
            .header("User-Agent", USER_AGENT)
            .header("Accept", ACCEPT_GITHUB_JSON)
            .call()
            .map_err(|e| classify_ureq_error(&e))?;
        if resp.status().is_redirection() {
            return Err(BrowserUpdateError::Malformed);
        }
        let mut body = Vec::new();
        resp.body_mut()
            .as_reader()
            .take(MAX_RESPONSE_BYTES + 1)
            .read_to_end(&mut body)
            .map_err(|e| classify_io_error(&e))?;
        if body.len() as u64 > MAX_RESPONSE_BYTES {
            return Err(BrowserUpdateError::Malformed);
        }
        parse_releases_json(&body)
    }
}

impl CamoufoxReleases for CamoufoxReleaseCheck {
    fn latest(&self) -> Result<CamoufoxRelease, AdapterError> {
        self.check().map_err(Into::into)
    }
}

fn classify_ureq_error(err: &ureq::Error) -> BrowserUpdateError {
    match err {
        ureq::Error::StatusCode(403 | 429) => BrowserUpdateError::RateLimited,
        ureq::Error::StatusCode(404) => BrowserUpdateError::NotFound,
        ureq::Error::Timeout(_) => BrowserUpdateError::TimedOut,
        ureq::Error::Io(io) => classify_io_error(io),
        ureq::Error::BadUri(_) | ureq::Error::TooManyRedirects => BrowserUpdateError::Malformed,
        _ => BrowserUpdateError::Unreachable,
    }
}

fn classify_io_error(err: &std::io::Error) -> BrowserUpdateError {
    if err.kind() == std::io::ErrorKind::TimedOut {
        BrowserUpdateError::TimedOut
    } else {
        BrowserUpdateError::Unreachable
    }
}

#[derive(Debug, Deserialize)]
struct GitHubRelease {
    #[serde(default)]
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    html_url: Option<String>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GitHubAsset>,
}

#[derive(Debug, Deserialize)]
struct GitHubAsset {
    #[serde(default)]
    name: String,
    #[serde(default)]
    browser_download_url: Option<String>,
    #[serde(default)]
    size: Option<u64>,
    #[serde(default)]
    digest: Option<String>,
}

fn parse_releases_json(bytes: &[u8]) -> Result<CamoufoxRelease, BrowserUpdateError> {
    parse_releases_json_for_suffix(bytes, GUEST_ASSET_SUFFIX)
}

fn parse_releases_json_for_suffix(bytes: &[u8], suffix: &str) -> Result<CamoufoxRelease, BrowserUpdateError> {
    let releases: Vec<GitHubRelease> =
        serde_json::from_slice(bytes).map_err(|_| BrowserUpdateError::Malformed)?;
    let published: Vec<GitHubRelease> = releases
        .into_iter()
        .filter(|r| !r.draft && !r.tag_name.trim().is_empty())
        .collect();
    let Some((chosen, has_asset)) = pick_release(&published, suffix) else {
        return Err(BrowserUpdateError::Malformed);
    };
    let html_url = chosen
        .html_url
        .as_deref()
        .map(str::trim)
        .filter(|u| u.starts_with(GITHUB_HTML_PREFIX))
        .map(str::to_owned);
    let name = chosen
        .name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let published_at = chosen
        .published_at
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let release_notes = chosen.body.as_deref().map(truncate_notes).unwrap_or_default();
    let asset = find_arch_asset(&chosen.assets, suffix);
    let asset_name = asset
        .map(|a| a.name.trim())
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let asset_url = asset
        .and_then(|a| a.browser_download_url.as_deref())
        .and_then(parse_asset_url);
    let asset_bytes = asset.and_then(|a| a.size).filter(|&n| n > 0);
    let asset_sha256 = parse_sha256_digest(asset.and_then(|a| a.digest.as_deref()))?;
    Ok(CamoufoxRelease {
        tag_name: chosen.tag_name.trim().to_owned(),
        name,
        published_at,
        html_url,
        release_notes,
        prerelease: chosen.prerelease,
        has_arm64_asset: has_asset,
        asset_name,
        asset_url,
        asset_bytes,
        asset_sha256,
    })
}

/// Picks the highest-version release among those carrying a matching guest
/// architecture asset, or the highest-version published release if none yet.
fn pick_release<'a>(published: &'a [GitHubRelease], suffix: &str) -> Option<(&'a GitHubRelease, bool)> {
    let matched: Vec<&GitHubRelease> = published
        .iter()
        .filter(|r| has_arch_asset(&r.assets, suffix))
        .collect();
    if !matched.is_empty() {
        return Some((highest_version(&matched), true));
    }
    if published.is_empty() {
        return None;
    }
    let all: Vec<&GitHubRelease> = published.iter().collect();
    Some((highest_version(&all), false))
}

fn highest_version<'a>(releases: &[&'a GitHubRelease]) -> &'a GitHubRelease {
    let mut best = releases[0];
    for &candidate in &releases[1..] {
        if is_newer_tag(best.tag_name.trim(), candidate.tag_name.trim()) {
            best = candidate;
        }
    }
    best
}

fn find_arch_asset<'a>(assets: &'a [GitHubAsset], suffix: &str) -> Option<&'a GitHubAsset> {
    assets.iter().find(|a| a.name.trim().ends_with(suffix))
}

fn has_arch_asset(assets: &[GitHubAsset], suffix: &str) -> bool {
    find_arch_asset(assets, suffix).is_some()
}

fn parse_asset_url(raw: &str) -> Option<String> {
    let url = raw.trim();
    if !url.starts_with(GITHUB_DOWNLOAD_PREFIX) {
        return None;
    }
    let uri: ureq::http::Uri = url.parse().ok()?;
    let authority = uri.authority()?;
    if authority.as_str().contains('@') {
        return None;
    }
    if uri.scheme_str() != Some("https") || uri.host() != Some("github.com") {
        return None;
    }
    Some(url.to_owned())
}

fn parse_sha256_digest(raw: Option<&str>) -> Result<Option<String>, BrowserUpdateError> {
    let Some(s) = raw else {
        return Ok(None);
    };
    if s.is_empty() {
        return Ok(None);
    }
    let Some(hex) = s.strip_prefix("sha256:").or_else(|| s.strip_prefix("SHA256:")) else {
        return Err(BrowserUpdateError::Malformed);
    };
    if hex.len() != 64 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(BrowserUpdateError::Malformed);
    }
    Ok(Some(hex.to_ascii_lowercase()))
}

fn truncate_notes(raw: &str) -> String {
    let trimmed = raw.trim();
    let mut chars = trimmed.chars();
    let kept: String = chars.by_ref().take(MAX_RELEASE_NOTES_CHARS).collect();
    if chars.next().is_some() {
        format!("{kept}\n…")
    } else {
        kept
    }
}

fn build_agent(https_only: bool, max_redirects: u32) -> Result<Agent, BrowserUpdateError> {
    let proxy = resolve_host_proxy(None, https_only).map_err(|_| BrowserUpdateError::Malformed)?;
    Ok(Agent::config_builder()
        .tls_config(host_tls_config())
        .proxy(proxy)
        .https_only(https_only)
        .max_redirects(max_redirects)
        .timeout_connect(Some(CONNECT_TIMEOUT))
        .timeout_global(Some(GLOBAL_TIMEOUT))
        .build()
        .new_agent())
}

fn parse_endpoint(raw: &str) -> Result<(String, bool, u32), BrowserUpdateError> {
    let url = raw.trim();
    let uri: ureq::http::Uri = url.parse().map_err(|_| BrowserUpdateError::Malformed)?;
    let authority = uri.authority().ok_or(BrowserUpdateError::Malformed)?;
    if authority.as_str().contains('@') {
        return Err(BrowserUpdateError::Malformed);
    }
    let host = uri
        .host()
        .filter(|h| !h.is_empty())
        .ok_or(BrowserUpdateError::Malformed)?;
    match uri.scheme_str() {
        Some("https") => Ok((url.to_owned(), true, MAX_REDIRECTS)),
        #[cfg(test)]
        Some("http") if is_loopback_host(host) => Ok((url.to_owned(), false, 0)),
        _ => {
            let _ = host;
            Err(BrowserUpdateError::Malformed)
        }
    }
}

#[cfg(test)]
fn is_loopback_host(host: &str) -> bool {
    if host.eq_ignore_ascii_case("localhost") {
        return true;
    }
    let ip = host
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(host);
    ip.parse::<std::net::IpAddr>().is_ok_and(|a| a.is_loopback())
}

#[cfg(test)]
#[path = "camoufox_tests.rs"]
mod tests;
