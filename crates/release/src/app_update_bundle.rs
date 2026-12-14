//! Ed25519-signed desktop update manifest (`app-update.json` + `.sig`) and
//! verified streaming `.app.tar.gz` download using the built-in signing key.

use std::fs::{self, OpenOptions};
use std::io::{Read as _, Write as _};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use ring::digest::{Context, SHA256};
use serde::{Deserialize, Serialize};
use ureq::Agent;

use crate::app_update::validate_release_url;
use crate::error::ReleaseError;
use crate::manifest::{FORMAT, PublicKey, is_sha256};
use crate::proxy::{host_tls_config, resolve_host_proxy};
use crate::semver::parse_semver;

pub const APP_UPDATE_MANIFEST_FILE: &str = "app-update.json";
pub const APP_UPDATE_SIGNATURE_FILE: &str = "app-update.json.sig";
pub const APP_UPDATE_LATEST_BASE: &str = "https://github.com/anclav-dev/anclav/releases/latest/download";
pub const APP_UPDATE_DOWNLOAD_PREFIX: &str = "https://github.com/anclav-dev/anclav/releases/download/";
pub const MAX_APP_ARCHIVE_BYTES: u64 = 256 * 1024 * 1024;

const MAX_MANIFEST_BYTES: u64 = 64 * 1024;
const MAX_SIG_BYTES: u64 = 1024;
const MAX_NOTES_BYTES: usize = 2048;
const MAX_REDIRECTS: u32 = 6;
const METADATA_TIMEOUT: Duration = Duration::from_secs(10);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const READ_TIMEOUT: Duration = Duration::from_secs(30);
const CHUNK_BYTES: usize = 256 * 1024;
const USER_AGENT: &str = "anclav";

const ALLOWED_DOWNLOAD_HOSTS: [&str; 3] = [
    "github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
];

/// One signed platform archive inside [`AppUpdateManifest`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppUpdateAsset {
    pub file: String,
    pub url: String,
    pub bytes: u64,
    pub sha256: String,
}

/// Signed desktop update manifest published alongside GitHub Release assets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppUpdateManifest {
    pub format: u32,
    pub version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub published_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    pub release_url: String,
    pub macos_arm64: AppUpdateAsset,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linux_x86_64: Option<AppUpdateAsset>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linux_arm64: Option<AppUpdateAsset>,
}

impl AppUpdateManifest {
    /// Returns the signed asset for the current OS and architecture, if published.
    #[must_use]
    pub fn current_platform_asset(&self) -> Option<&AppUpdateAsset> {
        if cfg!(target_os = "macos") {
            Some(&self.macos_arm64)
        } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            self.linux_x86_64.as_ref()
        } else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
            self.linux_arm64.as_ref()
        } else {
            None
        }
    }
    pub fn to_bytes(&self) -> Result<Vec<u8>, ReleaseError> {
        let mut out = serde_json::to_vec_pretty(self)
            .map_err(|e| ReleaseError::Malformed(format!("encode app-update manifest: {e}")))?;
        out.push(b'\n');
        Ok(out)
    }

    pub fn parse_and_verify(
        key: &PublicKey,
        bytes: &[u8],
        signature: &str,
        allow_loopback_asset: bool,
    ) -> Result<Self, ReleaseError> {
        key.verify_bytes(bytes, signature)?;
        let manifest: Self = serde_json::from_slice(bytes)
            .map_err(|e| ReleaseError::Malformed(format!("app-update manifest: {e}")))?;
        manifest.validate(allow_loopback_asset)?;
        Ok(manifest)
    }

    fn validate(&self, allow_loopback_asset: bool) -> Result<(), ReleaseError> {
        if self.format != FORMAT {
            return Err(ReleaseError::Malformed(format!(
                "unsupported app-update format {}",
                self.format
            )));
        }
        let _ = parse_semver(&self.version).map_err(|_| ReleaseError::Malformed("version".into()))?;
        let _ = validate_release_url(&self.release_url)
            .map_err(|_| ReleaseError::Malformed("releaseUrl".into()))?;
        if self.notes.as_ref().is_some_and(|n| n.len() > MAX_NOTES_BYTES) {
            return Err(ReleaseError::Malformed("notes too long".into()));
        }
        validate_asset(&self.macos_arm64, allow_loopback_asset)?;
        if let Some(a) = &self.linux_x86_64 {
            validate_asset(a, allow_loopback_asset)?;
        }
        if let Some(a) = &self.linux_arm64 {
            validate_asset(a, allow_loopback_asset)?;
        }
        Ok(())
    }
}

fn is_bad_url_chars(s: &str) -> bool {
    s.is_empty()
        || s.bytes()
            .any(|b| b.is_ascii_control() || b.is_ascii_whitespace() || b == b'\\')
}

fn parse_clean_uri(raw: &str) -> Result<ureq::http::Uri, ReleaseError> {
    let url = raw.trim();
    if is_bad_url_chars(url) {
        return Err(ReleaseError::Malformed("url".into()));
    }
    let uri: ureq::http::Uri = url.parse().map_err(|_| ReleaseError::Malformed("url".into()))?;
    if uri.authority().is_some_and(|a| a.as_str().contains('@')) {
        return Err(ReleaseError::Malformed("url".into()));
    }
    Ok(uri)
}

fn validate_asset(asset: &AppUpdateAsset, allow_loopback: bool) -> Result<(), ReleaseError> {
    let f = &asset.file;
    let ok_ext = f.ends_with(".app.tar.gz") || f.ends_with(".AppImage") || f.ends_with(".tar.gz");
    if f.is_empty() || f.len() > 128 || !ok_ext || f.contains(['/', '\\']) || f.contains("..") {
        return Err(ReleaseError::Malformed("asset file".into()));
    }
    if asset.bytes == 0 || asset.bytes > MAX_APP_ARCHIVE_BYTES {
        return Err(ReleaseError::Malformed("asset bytes".into()));
    }
    if !is_sha256(&asset.sha256) {
        return Err(ReleaseError::Malformed("asset sha256".into()));
    }
    validate_asset_url(&asset.url, allow_loopback)
}

/// Validates that an initial archive URL belongs to `anclav-dev/anclav` GitHub
/// Releases (or loopback in unit tests).
pub fn validate_asset_url(raw: &str, allow_loopback: bool) -> Result<(), ReleaseError> {
    let url = raw.trim();
    let uri = parse_clean_uri(url).map_err(|_| ReleaseError::Malformed("asset url".into()))?;
    if uri.scheme_str() == Some("https")
        && url.starts_with(APP_UPDATE_DOWNLOAD_PREFIX)
        && uri.query().is_none()
    {
        return Ok(());
    }
    #[cfg(test)]
    if allow_loopback && uri.scheme_str() == Some("http") && uri.host().is_some_and(is_loopback_host) {
        return Ok(());
    }
    let _ = allow_loopback;
    Err(ReleaseError::Malformed("asset url".into()))
}

/// Fetches and Ed25519-verifies `app-update.json` + `app-update.json.sig` from
/// `base_url` (defaults to [`APP_UPDATE_LATEST_BASE`]).
pub fn fetch_signed_app_manifest(base_url: &str, key: &PublicKey) -> Result<AppUpdateManifest, ReleaseError> {
    fetch_signed_app_manifest_inner(base_url, key, false)
}

pub(crate) fn fetch_signed_app_manifest_inner(
    base_url: &str,
    key: &PublicKey,
    allow_loopback: bool,
) -> Result<AppUpdateManifest, ReleaseError> {
    let base = base_url.trim().trim_end_matches('/');
    let bytes = fetch_small(
        &format!("{base}/{APP_UPDATE_MANIFEST_FILE}"),
        MAX_MANIFEST_BYTES,
        allow_loopback,
    )?;
    let sig_bytes = fetch_small(
        &format!("{base}/{APP_UPDATE_SIGNATURE_FILE}"),
        MAX_SIG_BYTES,
        allow_loopback,
    )?;
    let sig = String::from_utf8(sig_bytes).map_err(|_| ReleaseError::BadSignature)?;
    AppUpdateManifest::parse_and_verify(key, &bytes, &sig, allow_loopback)
}

/// Streams a verified `.app.tar.gz` archive into `dest`, checking exact length
/// and SHA-256 before moving the `.part` file into place.
pub fn download_verified_app_archive(
    asset: &AppUpdateAsset,
    dest: &Path,
    on_progress: &mut dyn FnMut(u64, u64),
    cancel: &AtomicBool,
) -> Result<(), ReleaseError> {
    download_verified_app_archive_inner(asset, dest, on_progress, cancel, false)
}

pub(crate) fn download_verified_app_archive_inner(
    asset: &AppUpdateAsset,
    dest: &Path,
    on_progress: &mut dyn FnMut(u64, u64),
    cancel: &AtomicBool,
    allow_loopback: bool,
) -> Result<(), ReleaseError> {
    validate_asset(asset, allow_loopback)?;
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    let part = dest.with_extension("part");
    let _ = fs::remove_file(&part);
    let res = stream_verified_to_part(asset, &part, on_progress, cancel, allow_loopback);
    if res.is_err() {
        let _ = fs::remove_file(&part);
        return res;
    }
    fs::rename(&part, dest)?;
    Ok(())
}

fn stream_verified_to_part(
    asset: &AppUpdateAsset,
    part: &Path,
    on_progress: &mut dyn FnMut(u64, u64),
    cancel: &AtomicBool,
    allow_loopback: bool,
) -> Result<(), ReleaseError> {
    let mut resp = get_allowlisted(&asset.url, allow_loopback, None)?;
    let mut file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(part)?;
    let mut reader = resp.body_mut().as_reader();
    let mut buf = vec![0u8; CHUNK_BYTES];
    let mut hasher = Context::new(&SHA256);
    let mut done: u64 = 0;

    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(ReleaseError::Cancelled);
        }
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        done = done.saturating_add(n as u64);
        if done > asset.bytes {
            return Err(ReleaseError::Damaged(asset.file.clone()));
        }
        hasher.update(&buf[..n]);
        file.write_all(&buf[..n])?;
        on_progress(done, asset.bytes);
    }
    file.flush()?;
    if done != asset.bytes || hex_lower(hasher.finish().as_ref()) != asset.sha256 {
        return Err(ReleaseError::Damaged(asset.file.clone()));
    }
    Ok(())
}

fn fetch_small(url: &str, limit: u64, allow_loopback: bool) -> Result<Vec<u8>, ReleaseError> {
    let mut resp = get_allowlisted(url, allow_loopback, Some(Instant::now() + METADATA_TIMEOUT))?;
    let mut body = Vec::new();
    resp.body_mut()
        .as_reader()
        .take(limit + 1)
        .read_to_end(&mut body)?;
    if body.len() as u64 > limit {
        return Err(ReleaseError::Malformed("response too large".into()));
    }
    Ok(body)
}

fn get_allowlisted(
    initial_url: &str,
    allow_loopback: bool,
    deadline: Option<Instant>,
) -> Result<ureq::http::Response<ureq::Body>, ReleaseError> {
    let mut current = validate_hop_url(initial_url, allow_loopback)?;
    for hops in 0..=MAX_REDIRECTS {
        let agent = build_agent(current.1, deadline)?;
        let resp = match agent.get(&current.0).header("User-Agent", USER_AGENT).call() {
            Ok(r) => r,
            Err(ureq::Error::StatusCode(404)) => return Err(ReleaseError::NotPublished(current.0)),
            Err(e) => return Err(e.into()),
        };
        if resp.status().is_redirection() {
            if hops == MAX_REDIRECTS {
                return Err(ReleaseError::Malformed("too many redirects".into()));
            }
            let loc = resp
                .headers()
                .get("location")
                .and_then(|v| v.to_str().ok())
                .ok_or_else(|| ReleaseError::Malformed("missing redirect location".into()))?;
            current = validate_hop_url(&resolve_redirect(&current.0, loc)?, allow_loopback)?;
            continue;
        }
        if resp.status().as_u16() != 200 {
            return Err(ReleaseError::Network(format!(
                "unexpected status {}",
                resp.status().as_u16()
            )));
        }
        return Ok(resp);
    }
    Err(ReleaseError::Malformed("too many redirects".into()))
}

fn validate_hop_url(raw: &str, allow_loopback: bool) -> Result<(String, bool), ReleaseError> {
    let url = raw.trim();
    let uri = parse_clean_uri(url)?;
    let host = uri
        .host()
        .filter(|h| !h.is_empty())
        .ok_or_else(|| ReleaseError::Malformed("url".into()))?;
    match uri.scheme_str() {
        Some("https")
            if ALLOWED_DOWNLOAD_HOSTS
                .iter()
                .any(|h| host.eq_ignore_ascii_case(h)) =>
        {
            Ok((url.to_owned(), true))
        }
        #[cfg(test)]
        Some("http") if allow_loopback && is_loopback_host(host) => Ok((url.to_owned(), false)),
        _ => {
            let _ = allow_loopback;
            Err(ReleaseError::Malformed(format!("disallowed host {host:?}")))
        }
    }
}

fn resolve_redirect(base: &str, location: &str) -> Result<String, ReleaseError> {
    let loc = location.trim();
    if is_bad_url_chars(loc) || loc.starts_with("//") {
        return Err(ReleaseError::Malformed("redirect".into()));
    }
    if loc.starts_with("https://") || loc.starts_with("http://") {
        return Ok(loc.to_owned());
    }
    if loc.starts_with('/') {
        let uri: ureq::http::Uri = base.parse().map_err(|_| ReleaseError::Malformed("base".into()))?;
        let (Some(scheme), Some(auth)) = (uri.scheme_str(), uri.authority()) else {
            return Err(ReleaseError::Malformed("base".into()));
        };
        return Ok(format!("{scheme}://{auth}{loc}"));
    }
    Err(ReleaseError::Malformed("redirect".into()))
}

fn build_agent(https_only: bool, deadline: Option<Instant>) -> Result<Agent, ReleaseError> {
    let proxy =
        resolve_host_proxy(None, https_only).map_err(|e| ReleaseError::Malformed(format!("proxy: {e}")))?;
    let mut b = Agent::config_builder()
        .tls_config(host_tls_config())
        .proxy(proxy)
        .https_only(https_only)
        .max_redirects(0);
    if let Some(end) = deadline {
        let rem = end.saturating_duration_since(Instant::now());
        if rem.is_zero() {
            return Err(ReleaseError::Network("timed out".into()));
        }
        b = b.timeout_connect(Some(rem)).timeout_global(Some(rem));
    } else {
        b = b
            .timeout_connect(Some(CONNECT_TIMEOUT))
            .timeout_per_read(Some(READ_TIMEOUT));
    }
    Ok(b.build().new_agent())
}

fn hex_lower(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut s, b| {
            let _ = write!(&mut s, "{b:02x}");
            s
        })
}

#[cfg(test)]
fn is_loopback_host(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost")
        || host
            .trim_matches(['[', ']'])
            .parse::<std::net::IpAddr>()
            .is_ok_and(|a| a.is_loopback())
}

#[cfg(test)]
#[path = "app_update_bundle_tests.rs"]
mod tests;
