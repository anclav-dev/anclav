//! Ed25519-signed desktop update manifest (`app-update.json` + `.sig`) and
//! verified streaming `.app.tar.gz` download using the built-in signing key.

use std::fs::{self, OpenOptions};
use std::io::{Read as _, Write as _};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use ring::digest::{Context, SHA256};
use serde::{Deserialize, Serialize};

use crate::app_update::validate_release_url;
#[cfg(test)]
use crate::app_update_http::is_loopback_host;
use crate::app_update_http::{fetch_metadata_small, get_allowlisted, parse_clean_uri};
use crate::error::ReleaseError;
use crate::manifest::{FORMAT, PublicKey, is_sha256};
use crate::semver::parse_semver;

pub const APP_UPDATE_MANIFEST_FILE: &str = "app-update.json";
pub const APP_UPDATE_SIGNATURE_FILE: &str = "app-update.json.sig";
pub const APP_UPDATE_PROXY_HOST: &str = "https://anclav.sh/updates";
pub const APP_UPDATE_LATEST_BASE: &str = "https://github.com/anclav-dev/anclav/releases/latest/download";
pub const APP_UPDATE_DOWNLOAD_PREFIX: &str = "https://github.com/anclav-dev/anclav/releases/download/";
pub const MAX_APP_ARCHIVE_BYTES: u64 = 256 * 1024 * 1024;

/// Returns `https://anclav.sh/updates/<os>/<arch>` (`macos`/`linux`, `aarch64`/`x86_64`),
/// matching `parsePassiveRoute` in `telemetry-worker`.
#[must_use]
pub fn app_update_proxy_base_for(os: &str, arch: &str) -> String {
    format!("{APP_UPDATE_PROXY_HOST}/{os}/{arch}")
}

#[must_use]
pub fn app_update_proxy_base() -> String {
    app_update_proxy_base_for(std::env::consts::OS, std::env::consts::ARCH)
}

const MAX_MANIFEST_BYTES: u64 = 64 * 1024;
const MAX_SIG_BYTES: u64 = 1024;
const MAX_NOTES_BYTES: usize = 2048;
const CHUNK_BYTES: usize = 256 * 1024;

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

/// Fetches and Ed25519-verifies `app-update.json` + `app-update.json.sig` from
/// `primary_base` first, falling back to `fallback_base` if the primary fetch
/// or verification fails for any reason.
pub fn fetch_signed_app_manifest_with_fallback(
    primary_base: &str,
    fallback_base: &str,
    key: &PublicKey,
) -> Result<AppUpdateManifest, ReleaseError> {
    fetch_signed_app_manifest_with_fallback_inner(primary_base, fallback_base, key, false)
}

pub(crate) fn fetch_signed_app_manifest_with_fallback_inner(
    primary_base: &str,
    fallback_base: &str,
    key: &PublicKey,
    allow_loopback: bool,
) -> Result<AppUpdateManifest, ReleaseError> {
    fetch_signed_app_manifest_inner(primary_base, key, allow_loopback)
        .or_else(|_| fetch_signed_app_manifest_inner(fallback_base, key, allow_loopback))
}

pub(crate) fn fetch_signed_app_manifest_inner(
    base_url: &str,
    key: &PublicKey,
    allow_loopback: bool,
) -> Result<AppUpdateManifest, ReleaseError> {
    let base = base_url.trim().trim_end_matches('/');
    let bytes = fetch_metadata_small(
        &format!("{base}/{APP_UPDATE_MANIFEST_FILE}"),
        MAX_MANIFEST_BYTES,
        allow_loopback,
    )?;
    let sig_bytes = fetch_metadata_small(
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

fn hex_lower(bytes: &[u8]) -> String {
    anclav_domain::hex_encode(bytes)
}

#[cfg(test)]
#[path = "app_update_bundle_tests.rs"]
mod tests;
