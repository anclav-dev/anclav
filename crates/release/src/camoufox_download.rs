//! Streams a Camoufox Linux arm64 release archive directly from upstream
//! GitHub Releases over HTTPS (rustls + Mozilla `WebPki` roots) with strict
//! per-hop host allowlisting, cooperative cancellation, size capping, ZIP
//! magic verification, and SHA-256 verification.

use std::fmt::Write as _;
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use anclav_app::{BrowserUpdateError, CamoufoxRelease, is_valid_camoufox_tag};
use ring::digest::{Context, SHA256};
use ureq::Agent;

use crate::proxy::{host_tls_config, resolve_host_proxy};

/// Maximum accepted size of a Camoufox Linux arm64 zip archive (2 GiB; upstream
/// releases are ~1.3 GB with bundled fonts, still safely under ISO 9660's 4 GiB-1 limit).
pub const MAX_CAMOUFOX_ZIP_BYTES: u64 = 2 * 1024 * 1024 * 1024;

const CHUNK_BYTES: usize = 256 * 1024;
const MAX_REDIRECTS: usize = 5;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const READ_TIMEOUT: Duration = Duration::from_secs(60);
const USER_AGENT: &str = "anclav";
const ZIP_LOCAL_HEADER_MAGIC: &[u8; 4] = b"PK\x03\x04";
const PRIVATE_FILE: u32 = 0o600;

/// Strict allowlist of hosts that may serve Camoufox release downloads or redirects.
const ALLOWED_HOSTS: [&str; 3] = [
    "github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
];

/// Verified Camoufox release archive written to disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadedCamoufox {
    pub tag: String,
    pub sha256: String,
    pub bytes: u64,
}

/// HTTPS streaming downloader for upstream Camoufox Linux arm64 releases.
#[derive(Debug)]
pub struct CamoufoxDownloader {
    max_bytes: u64,
}

impl Default for CamoufoxDownloader {
    fn default() -> Self {
        Self::new()
    }
}

impl CamoufoxDownloader {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            max_bytes: MAX_CAMOUFOX_ZIP_BYTES,
        }
    }

    #[cfg(test)]
    const fn with_max_bytes(max_bytes: u64) -> Self {
        Self { max_bytes }
    }

    /// Downloads `release`'s Linux arm64 asset to `dest`, reporting `(done, total)`
    /// bytes as they arrive. Rejects missing assets, invalid tags, disallowed hosts,
    /// oversized files, non-ZIP payloads, and SHA-256 mismatches, deleting any
    /// partial file on error or cancellation.
    pub fn download(
        &self,
        release: &CamoufoxRelease,
        dest: &Path,
        progress: &mut dyn FnMut(u64, u64),
        cancel: &AtomicBool,
    ) -> Result<DownloadedCamoufox, BrowserUpdateError> {
        let tag = release.tag_name.trim();
        if !is_valid_camoufox_tag(tag) {
            return Err(BrowserUpdateError::Malformed);
        }
        let Some(url) = release.asset_url.as_deref() else {
            return Err(BrowserUpdateError::NoArm64Asset);
        };
        self.download_url(
            tag,
            url,
            release.asset_bytes,
            release.asset_sha256.as_deref(),
            dest,
            progress,
            cancel,
        )
    }

    /// Streams from `url` to `dest` with strict host allowlist enforcement on
    /// the initial URL and every redirect hop.
    #[allow(clippy::too_many_arguments, reason = "explicit verified release fields")]
    pub(crate) fn download_url(
        &self,
        tag: &str,
        url: &str,
        expected_bytes: Option<u64>,
        expected_sha256: Option<&str>,
        dest: &Path,
        progress: &mut dyn FnMut(u64, u64),
        cancel: &AtomicBool,
    ) -> Result<DownloadedCamoufox, BrowserUpdateError> {
        if !is_valid_camoufox_tag(tag) {
            return Err(BrowserUpdateError::Malformed);
        }
        let mut response = fetch_with_allowlisted_redirects(url, cancel)?;
        let content_length = response
            .headers()
            .get("content-length")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.trim().parse::<u64>().ok())
            .filter(|&n| n > 0);
        if let Some(len) = content_length
            && len > self.max_bytes
        {
            return Err(BrowserUpdateError::TooLarge);
        }
        let total = content_length.or(expected_bytes).unwrap_or(0);
        let result = stream_verified(
            response.body_mut().as_reader(),
            dest,
            total,
            self.max_bytes,
            expected_sha256,
            progress,
            cancel,
        );
        match result {
            Ok((sha256, bytes)) => Ok(DownloadedCamoufox {
                tag: tag.to_owned(),
                sha256,
                bytes,
            }),
            Err(err) => {
                let _ = fs::remove_file(dest);
                Err(err)
            }
        }
    }
}

fn fetch_with_allowlisted_redirects(
    initial_url: &str,
    cancel: &AtomicBool,
) -> Result<ureq::http::Response<ureq::Body>, BrowserUpdateError> {
    let mut current = validate_download_url(initial_url)?;
    let mut https_only = current.https_only;
    let mut agent = build_agent(https_only)?;
    for hops in 0..=MAX_REDIRECTS {
        if cancel.load(Ordering::Relaxed) {
            return Err(BrowserUpdateError::Cancelled);
        }
        if current.https_only != https_only {
            https_only = current.https_only;
            agent = build_agent(https_only)?;
        }
        let resp = agent
            .get(&current.url)
            .header("User-Agent", USER_AGENT)
            .call()
            .map_err(|e| classify_ureq_error(&e))?;
        if resp.status().is_redirection() {
            if hops == MAX_REDIRECTS {
                return Err(BrowserUpdateError::Malformed);
            }
            let location = resp
                .headers()
                .get("location")
                .and_then(|v| v.to_str().ok())
                .ok_or(BrowserUpdateError::Malformed)?;
            let next_raw = resolve_redirect(&current.url, location)?;
            current = validate_download_url(&next_raw)?;
            continue;
        }
        if resp.status().as_u16() != 200 {
            return Err(BrowserUpdateError::Unreachable);
        }
        return Ok(resp);
    }
    Err(BrowserUpdateError::Malformed)
}

fn stream_verified(
    mut reader: impl Read,
    dest: &Path,
    total: u64,
    max_bytes: u64,
    expected_sha256: Option<&str>,
    progress: &mut dyn FnMut(u64, u64),
    cancel: &AtomicBool,
) -> Result<(String, u64), BrowserUpdateError> {
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(PRIVATE_FILE)
        .open(dest)
        .map_err(|_| BrowserUpdateError::Unreachable)?;
    let mut hasher = Context::new(&SHA256);
    let mut buf = vec![0u8; CHUNK_BYTES];
    let mut magic = [0u8; 4];
    let mut magic_len = 0usize;
    let mut done = 0u64;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(BrowserUpdateError::Cancelled);
        }
        let n = reader.read(&mut buf).map_err(|e| classify_io_error(&e))?;
        if n == 0 {
            break;
        }
        done = done.saturating_add(n as u64);
        if done > max_bytes {
            return Err(BrowserUpdateError::TooLarge);
        }
        let chunk = &buf[..n];
        if magic_len < magic.len() {
            let need = (magic.len() - magic_len).min(chunk.len());
            magic[magic_len..magic_len + need].copy_from_slice(&chunk[..need]);
            magic_len += need;
            if magic_len == magic.len() && &magic != ZIP_LOCAL_HEADER_MAGIC {
                return Err(BrowserUpdateError::InvalidArchive);
            }
        }
        hasher.update(chunk);
        file.write_all(chunk)
            .map_err(|_| BrowserUpdateError::Unreachable)?;
        progress(done, total.max(done));
    }
    if magic_len < magic.len() || &magic != ZIP_LOCAL_HEADER_MAGIC {
        return Err(BrowserUpdateError::InvalidArchive);
    }
    file.sync_all().map_err(|_| BrowserUpdateError::Unreachable)?;
    let actual_sha256 = hex_encode(hasher.finish().as_ref());
    if let Some(expected) = expected_sha256
        && !actual_sha256.eq_ignore_ascii_case(expected.trim())
    {
        return Err(BrowserUpdateError::ChecksumMismatch);
    }
    Ok((actual_sha256, done))
}

struct ValidatedUrl {
    url: String,
    https_only: bool,
}

fn validate_download_url(raw: &str) -> Result<ValidatedUrl, BrowserUpdateError> {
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
        Some("https") if is_allowed_host(host) => Ok(ValidatedUrl {
            url: url.to_owned(),
            https_only: true,
        }),
        #[cfg(test)]
        Some("http") if is_loopback_host(host) => Ok(ValidatedUrl {
            url: url.to_owned(),
            https_only: false,
        }),
        _ => Err(BrowserUpdateError::Malformed),
    }
}

fn resolve_redirect(base: &str, location: &str) -> Result<String, BrowserUpdateError> {
    let loc = location.trim();
    if loc.starts_with("https://") || loc.starts_with("http://") {
        return Ok(loc.to_owned());
    }
    if loc.starts_with('/') {
        let base_uri: ureq::http::Uri = base.parse().map_err(|_| BrowserUpdateError::Malformed)?;
        let scheme = base_uri.scheme_str().ok_or(BrowserUpdateError::Malformed)?;
        let authority = base_uri.authority().ok_or(BrowserUpdateError::Malformed)?;
        return Ok(format!("{scheme}://{authority}{loc}"));
    }
    Err(BrowserUpdateError::Malformed)
}

fn is_allowed_host(host: &str) -> bool {
    ALLOWED_HOSTS
        .iter()
        .any(|allowed| host.eq_ignore_ascii_case(allowed))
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

fn build_agent(https_only: bool) -> Result<Agent, BrowserUpdateError> {
    let proxy = resolve_host_proxy(None, https_only).map_err(|_| BrowserUpdateError::Malformed)?;
    Ok(Agent::config_builder()
        .tls_config(host_tls_config())
        .proxy(proxy)
        .https_only(https_only)
        // Redirects are followed manually so every hop is checked against ALLOWED_HOSTS.
        .max_redirects(0)
        .timeout_connect(Some(CONNECT_TIMEOUT))
        .timeout_per_read(Some(READ_TIMEOUT))
        .build()
        .new_agent())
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

fn hex_encode(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(&mut s, "{b:02x}");
    }
    s
}

#[cfg(test)]
#[path = "camoufox_download_tests.rs"]
mod tests;
