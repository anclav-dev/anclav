//! Strictly read-only check for newer desktop app releases on GitHub Releases.
//!
//! Queries `https://api.github.com/repos/anclav-dev/anclav/releases/latest` over
//! HTTPS (rustls + Mozilla `WebPki` roots + host proxy resolution from `proxy.rs`)
//! with a shared 5-second deadline and manual per-hop redirect host allowlisting,
//! compares strict `SemVer` against the running app version, and allowlist-validates
//! the returned `html_url`. Never downloads or executes anything.

use std::io::Read as _;
use std::time::{Duration, Instant};

use serde::Deserialize;
use thiserror::Error;
use ureq::Agent;

use crate::host_failure::{self, HostFailure};
use crate::proxy::{host_tls_config, resolve_host_proxy};
use crate::semver::{SemVer, parse_semver};

/// GitHub Releases API endpoint for the latest published `anclav` desktop release.
pub const APP_RELEASES_API_URL: &str = "https://api.github.com/repos/anclav-dev/anclav/releases/latest";

/// Strict allowlist prefix for the clickable GitHub Release page URL.
pub const APP_RELEASES_HTML_PREFIX: &str = "https://github.com/anclav-dev/anclav/releases/";

const ALLOWED_API_HOSTS: [&str; 3] = ["anclav.sh", "api.github.com", "github.com"];
const ALLOWED_HTML_PATH_PREFIX: &str = "/anclav-dev/anclav/releases/";
const USER_AGENT: &str = "anclav";
const ACCEPT_GITHUB_JSON: &str = "application/vnd.github+json";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_RESPONSE_BYTES: u64 = 128 * 1024;
const MAX_REDIRECTS: usize = 3;

/// Typed errors from checking for a newer `anclav` desktop release.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum AppUpdateError {
    /// GitHub returned 404 (no published release exists yet).
    #[error("no app release is published on GitHub yet")]
    NotPublished,
    /// GitHub returned 429, or 403 with no requests left.
    #[error("GitHub Releases rate limit reached")]
    RateLimited,
    /// A proxy or filter of the network refused the request (403 without
    /// GitHub's rate-limit word, 407, 451).
    #[error("a proxy or filter of this network refused the request")]
    Blocked,
    /// The secure connection's certificate is not trusted: something on the
    /// network or the computer intercepts it.
    #[error("a proxy or security software on this network intercepts secure connections")]
    UntrustedCertificate,
    /// Going straight out failed while the computer's proxy is set by an
    /// automatic configuration the app does not use.
    #[error("{}", crate::host_failure::AUTOMATIC_PROXY_ADVICE)]
    AutomaticProxy,
    /// Request exceeded the 5-second timeout.
    #[error("checking for updates timed out")]
    TimedOut,
    /// Network, DNS, or TLS error before receiving an HTTP status.
    #[error("could not reach GitHub Releases")]
    Unreachable,
    /// Invalid JSON, semver, proxy config, or disallowed release/redirect URL.
    #[error("GitHub Releases returned an unreadable response")]
    Malformed,
}

impl From<HostFailure> for AppUpdateError {
    fn from(f: HostFailure) -> Self {
        match f {
            HostFailure::NotFound => Self::NotPublished,
            HostFailure::RateLimited => Self::RateLimited,
            HostFailure::Blocked => Self::Blocked,
            HostFailure::TimedOut => Self::TimedOut,
            HostFailure::Unreachable => Self::Unreachable,
            HostFailure::UntrustedCertificate => Self::UntrustedCertificate,
            HostFailure::AutomaticProxy => Self::AutomaticProxy,
            HostFailure::Malformed => Self::Malformed,
        }
    }
}

/// Read-only result of checking GitHub Releases for a newer desktop app version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppUpdateInfo {
    /// Running app version (normalized semver without leading `v`).
    pub current_version: String,
    /// Latest published GitHub release version (normalized semver without leading `v`).
    pub latest_version: String,
    /// `true` iff `latest_version > current_version` by strict `SemVer` ordering.
    pub update_available: bool,
    /// Allowlist-validated GitHub Release page URL.
    pub release_url: String,
    /// ISO-8601 publish timestamp, when present.
    pub published_at: Option<String>,
}

/// Validates that `raw` is a clean HTTPS release page URL strictly under
/// `https://github.com/anclav-dev/anclav/releases/` with safe path segments only.
pub fn validate_release_url(raw: &str) -> Result<String, AppUpdateError> {
    if raw.bytes().any(|b| b.is_ascii_control()) {
        return Err(AppUpdateError::Malformed);
    }
    let url = raw.trim();
    if url.is_empty()
        || !url.starts_with(APP_RELEASES_HTML_PREFIX)
        || url.len() == APP_RELEASES_HTML_PREFIX.len()
        || url
            .bytes()
            .any(|b| b.is_ascii_control() || b.is_ascii_whitespace() || b == b'\\')
    {
        return Err(AppUpdateError::Malformed);
    }
    let uri: ureq::http::Uri = url.parse().map_err(|_| AppUpdateError::Malformed)?;
    if uri.scheme_str() != Some("https") || uri.host() != Some("github.com") {
        return Err(AppUpdateError::Malformed);
    }
    let authority = uri.authority().ok_or(AppUpdateError::Malformed)?;
    if authority.as_str() != "github.com" {
        return Err(AppUpdateError::Malformed);
    }
    if uri.query().is_some() || url.contains('#') {
        return Err(AppUpdateError::Malformed);
    }
    let path = uri.path();
    let Some(suffix) = path.strip_prefix(ALLOWED_HTML_PATH_PREFIX) else {
        return Err(AppUpdateError::Malformed);
    };
    if suffix.is_empty() {
        return Err(AppUpdateError::Malformed);
    }
    for seg in suffix.split('/') {
        if seg.is_empty()
            || seg == "."
            || seg == ".."
            || !seg
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'+' | b'-'))
        {
            return Err(AppUpdateError::Malformed);
        }
    }
    Ok(url.to_owned())
}

/// Passive metadata proxy URL for a given OS and architecture
/// (`https://anclav.sh/updates/<os>/<arch>/app-update.json`).
#[must_use]
pub fn app_update_proxy_url_for(os: &str, arch: &str) -> String {
    format!(
        "{}/app-update.json",
        crate::app_update_bundle::app_update_proxy_base_for(os, arch)
    )
}

/// Passive metadata proxy URL for the current OS and architecture
/// (`https://anclav.sh/updates/<os>/<arch>/app-update.json`).
#[must_use]
pub fn app_update_proxy_url() -> String {
    app_update_proxy_url_for(std::env::consts::OS, std::env::consts::ARCH)
}

/// Checks for a newer `anclav` desktop release via the `anclav.sh` metadata
/// proxy for `os` first, falling back to GitHub Releases (`api.github.com`)
/// if the proxy fails.
pub fn check_app_update_for_os(current_version: &str, os: &str) -> Result<AppUpdateInfo, AppUpdateError> {
    let proxy_url = app_update_proxy_url_for(os, std::env::consts::ARCH);
    check_app_update_with_fallback(&proxy_url, APP_RELEASES_API_URL, current_version, false)
}

/// Checks for a newer `anclav` desktop release via the `anclav.sh` metadata
/// proxy first, falling back to GitHub Releases (`api.github.com`) if the
/// proxy fails. Uses HTTPS with a shared 5s deadline per attempt, host proxy
/// resolution, and per-hop redirect host allowlisting.
pub fn check_app_update(current_version: &str) -> Result<AppUpdateInfo, AppUpdateError> {
    check_app_update_for_os(current_version, std::env::consts::OS)
}

fn check_app_update_with_fallback(
    primary: &str,
    fallback: &str,
    current_version: &str,
    allow_loopback: bool,
) -> Result<AppUpdateInfo, AppUpdateError> {
    let _ = parse_semver(current_version)?;
    check_app_update_inner(primary, current_version, allow_loopback)
        .or_else(|_| check_app_update_inner(fallback, current_version, allow_loopback))
}

#[cfg(test)]
fn is_loopback_url(url: &str) -> bool {
    url.trim().parse::<ureq::http::Uri>().ok().is_some_and(|u| {
        u.scheme_str() == Some("http") && u.host().is_some_and(crate::app_update_http::is_loopback_host)
    })
}

#[cfg(test)]
pub(crate) fn check_app_update_at(url: &str, current_version: &str) -> Result<AppUpdateInfo, AppUpdateError> {
    check_app_update_inner(url, current_version, is_loopback_url(url))
}

#[cfg(test)]
pub(crate) fn check_app_update_with_fallback_at(
    primary: &str,
    fallback: &str,
    current_version: &str,
) -> Result<AppUpdateInfo, AppUpdateError> {
    let allow_loopback = is_loopback_url(primary) || is_loopback_url(fallback);
    check_app_update_with_fallback(primary, fallback, current_version, allow_loopback)
}

struct ValidatedApiUrl {
    url: String,
    https_only: bool,
}

fn check_app_update_inner(
    endpoint: &str,
    current_version: &str,
    allow_loopback: bool,
) -> Result<AppUpdateInfo, AppUpdateError> {
    let current = parse_semver(current_version)?;
    let mut resp = fetch_with_allowlisted_redirects(endpoint, allow_loopback)?;
    let mut body = Vec::new();
    resp.body_mut()
        .as_reader()
        .take(MAX_RESPONSE_BYTES + 1)
        .read_to_end(&mut body)
        .map_err(|e| classify_io_error(&e))?;
    if body.len() as u64 > MAX_RESPONSE_BYTES {
        return Err(AppUpdateError::Malformed);
    }
    parse_latest_release_json(&body, &current)
}

fn fetch_with_allowlisted_redirects(
    initial_url: &str,
    allow_loopback: bool,
) -> Result<ureq::http::Response<ureq::Body>, AppUpdateError> {
    let mut current = validate_api_url(initial_url, allow_loopback)?;
    let deadline = Instant::now() + REQUEST_TIMEOUT;
    for hops in 0..=MAX_REDIRECTS {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(AppUpdateError::TimedOut);
        }
        let agent = build_agent(current.https_only, remaining)?;
        let resp = agent
            .get(&current.url)
            .header("User-Agent", USER_AGENT)
            .header("Accept", ACCEPT_GITHUB_JSON)
            .call()
            .map_err(|e| AppUpdateError::from(host_failure::of_error(&e, current.https_only)))?;
        if resp.status().is_redirection() {
            if hops == MAX_REDIRECTS {
                return Err(AppUpdateError::Malformed);
            }
            let location = resp
                .headers()
                .get("location")
                .and_then(|v| v.to_str().ok())
                .ok_or(AppUpdateError::Malformed)?;
            let next_raw = resolve_redirect(&current.url, location)?;
            current = validate_api_url(&next_raw, allow_loopback)?;
            continue;
        }
        if resp.status().as_u16() != 200 {
            return Err(host_failure::of_response(&resp).into());
        }
        return Ok(resp);
    }
    Err(AppUpdateError::Malformed)
}

fn validate_api_url(raw: &str, allow_loopback: bool) -> Result<ValidatedApiUrl, AppUpdateError> {
    if raw.bytes().any(|b| b.is_ascii_control()) {
        return Err(AppUpdateError::Malformed);
    }
    let url = raw.trim();
    if url.is_empty() || url.bytes().any(|b| b.is_ascii_whitespace() || b == b'\\') {
        return Err(AppUpdateError::Malformed);
    }
    let uri: ureq::http::Uri = url.parse().map_err(|_| AppUpdateError::Malformed)?;
    let authority = uri.authority().ok_or(AppUpdateError::Malformed)?;
    if authority.as_str().contains('@') {
        return Err(AppUpdateError::Malformed);
    }
    let host = uri
        .host()
        .filter(|h| !h.is_empty())
        .ok_or(AppUpdateError::Malformed)?;
    match uri.scheme_str() {
        Some("https") if is_allowed_api_host(host) => Ok(ValidatedApiUrl {
            url: url.to_owned(),
            https_only: true,
        }),
        #[cfg(test)]
        Some("http") if allow_loopback && crate::app_update_http::is_loopback_host(host) => {
            Ok(ValidatedApiUrl {
                url: url.to_owned(),
                https_only: false,
            })
        }
        _ => {
            let _ = allow_loopback;
            Err(AppUpdateError::Malformed)
        }
    }
}

fn resolve_redirect(base: &str, location: &str) -> Result<String, AppUpdateError> {
    if location.bytes().any(|b| b.is_ascii_control()) {
        return Err(AppUpdateError::Malformed);
    }
    let loc = location.trim();
    if loc.is_empty() || loc.starts_with("//") || loc.bytes().any(|b| b.is_ascii_whitespace() || b == b'\\') {
        return Err(AppUpdateError::Malformed);
    }
    if loc.starts_with("https://") || loc.starts_with("http://") {
        return Ok(loc.to_owned());
    }
    if loc.starts_with('/') {
        let base_uri: ureq::http::Uri = base.parse().map_err(|_| AppUpdateError::Malformed)?;
        let scheme = base_uri.scheme_str().ok_or(AppUpdateError::Malformed)?;
        let authority = base_uri.authority().ok_or(AppUpdateError::Malformed)?;
        return Ok(format!("{scheme}://{authority}{loc}"));
    }
    Err(AppUpdateError::Malformed)
}

fn is_allowed_api_host(host: &str) -> bool {
    ALLOWED_API_HOSTS
        .iter()
        .any(|allowed| host.eq_ignore_ascii_case(allowed))
}

#[derive(Debug, Deserialize)]
struct LatestReleasePayload {
    #[serde(default, alias = "version")]
    tag_name: String,
    #[serde(default, alias = "releaseUrl")]
    html_url: String,
    #[serde(default, alias = "publishedAt")]
    published_at: Option<String>,
    #[serde(default)]
    draft: bool,
}

fn parse_latest_release_json(bytes: &[u8], current: &SemVer) -> Result<AppUpdateInfo, AppUpdateError> {
    let payload: LatestReleasePayload =
        serde_json::from_slice(bytes).map_err(|_| AppUpdateError::Malformed)?;
    if payload.draft {
        return Err(AppUpdateError::NotPublished);
    }
    let latest = parse_semver(&payload.tag_name)?;
    let release_url = validate_release_url(&payload.html_url)?;
    let published_at = payload
        .published_at
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    Ok(AppUpdateInfo {
        current_version: current.to_string(),
        latest_version: latest.to_string(),
        update_available: latest > *current,
        release_url,
        published_at,
    })
}

fn build_agent(https_only: bool, timeout: Duration) -> Result<Agent, AppUpdateError> {
    let proxy = resolve_host_proxy(None, https_only).map_err(|_| AppUpdateError::Malformed)?;
    Ok(Agent::config_builder()
        .tls_config(host_tls_config())
        .proxy(proxy)
        .https_only(https_only)
        .http_status_as_error(false)
        .max_redirects(0)
        .timeout_connect(Some(timeout))
        .timeout_global(Some(timeout))
        .build()
        .new_agent())
}

fn classify_io_error(err: &std::io::Error) -> AppUpdateError {
    if err.kind() == std::io::ErrorKind::TimedOut {
        AppUpdateError::TimedOut
    } else {
        AppUpdateError::Unreachable
    }
}

#[cfg(test)]
#[path = "app_update_tests.rs"]
mod tests;
