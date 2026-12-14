//! Host-side HTTPS downloader for pinned harness binaries (`anclav-domain`
//! catalog), streaming directly into a [`HarnessCache`] while enforcing an
//! explicit host/redirect allowlist, host proxy resolution, `Content-Length`
//! pre-check, bounded artifact size, and single-pass fail-closed verification.

use std::io::{self, Read};
use std::time::Duration;

use anclav_app::{AdapterError, HarnessCache, HarnessDownloadError, HarnessDownloader};
use anclav_domain::{
    CachedHarnessEntry, Digest, HARNESS_ARTIFACT_MAX_BYTES, HarnessCacheError, HarnessCacheKey, HttpsUrl,
};
use ureq::Agent;

use crate::proxy::{host_tls_config, resolve_host_proxy};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
const READ_TIMEOUT: Duration = Duration::from_secs(60);
const GLOBAL_TIMEOUT: Duration = Duration::from_secs(20 * 60);
const MAX_REDIRECTS: u32 = 5;

/// Explicit host allowlist covering the pinned harness catalog and GitHub's
/// release asset redirect targets.
const ALLOWED_HOSTS: &[&str] = &[
    "downloads.claude.ai",
    "github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
    "storage.googleapis.com",
    "cdn.kimi.com",
    "downloads.cursor.com",
];

/// HTTPS downloader for catalog harness artifacts (rustls + Mozilla `WebPki` roots).
#[derive(Debug, Clone, Default)]
pub struct HttpHarnessDownloader;

impl HttpHarnessDownloader {
    pub fn new() -> Self {
        Self
    }

    fn fetch_url(
        url: &str,
        key: &HarnessCacheKey,
        expected: &Digest,
        cache: &dyn HarnessCache,
    ) -> Result<CachedHarnessEntry, HarnessDownloadError> {
        let resp = fetch_with_allowlisted_redirects(url)?;
        if let Some(len) = resp
            .headers()
            .get("content-length")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.trim().parse::<u64>().ok())
            && (len == 0 || len > HARNESS_ARTIFACT_MAX_BYTES)
        {
            return Err(HarnessDownloadError::TooLarge);
        }
        let mut reader = BoundedReader {
            inner: resp.into_body().into_reader(),
            total: 0,
            too_large: false,
            io_error: None,
        };
        let stored = cache.store(key, expected, &mut reader);
        if reader.too_large {
            return Err(HarnessDownloadError::TooLarge);
        }
        if let Some(err) = reader.io_error {
            return Err(HarnessDownloadError::Transport(err));
        }
        stored.map_err(|e| classify_cache_error(&e))
    }
}

impl HarnessDownloader for HttpHarnessDownloader {
    fn download_to_cache(
        &self,
        url: &HttpsUrl,
        key: &HarnessCacheKey,
        expected: &Digest,
        cache: &dyn HarnessCache,
    ) -> Result<CachedHarnessEntry, HarnessDownloadError> {
        Self::fetch_url(url.as_str(), key, expected, cache)
    }
}

struct ValidatedUrl {
    url: String,
    https_only: bool,
}

fn fetch_with_allowlisted_redirects(
    initial_url: &str,
) -> Result<ureq::http::Response<ureq::Body>, HarnessDownloadError> {
    let mut current = validate_download_url(initial_url)?;
    let mut https_only = current.https_only;
    let mut agent = build_agent(https_only)?;
    for hops in 0..=MAX_REDIRECTS {
        if current.https_only != https_only {
            https_only = current.https_only;
            agent = build_agent(https_only)?;
        }
        let resp = agent
            .get(&current.url)
            .call()
            .map_err(|e| HarnessDownloadError::Transport(e.to_string()))?;
        if resp.status().is_redirection() {
            if hops == MAX_REDIRECTS {
                return Err(HarnessDownloadError::Transport("too many redirects".into()));
            }
            let location = resp
                .headers()
                .get("location")
                .and_then(|v| v.to_str().ok())
                .ok_or_else(|| HarnessDownloadError::Transport("redirect without location".into()))?;
            let next_raw = resolve_redirect(&current.url, location)?;
            current = validate_download_url(&next_raw)?;
            continue;
        }
        if resp.status().as_u16() != 200 {
            return Err(HarnessDownloadError::Transport(format!(
                "unexpected HTTP status {}",
                resp.status().as_u16()
            )));
        }
        return Ok(resp);
    }
    Err(HarnessDownloadError::Transport("too many redirects".into()))
}

fn validate_download_url(raw: &str) -> Result<ValidatedUrl, HarnessDownloadError> {
    let url = raw.trim();
    let uri: ureq::http::Uri = url
        .parse()
        .map_err(|_| HarnessDownloadError::Transport("malformed download URL".into()))?;
    let authority = uri
        .authority()
        .ok_or_else(|| HarnessDownloadError::Transport("download URL missing host".into()))?;
    if authority.as_str().contains('@') {
        return Err(HarnessDownloadError::Transport(
            "userinfo not allowed in download URL".into(),
        ));
    }
    let host = uri
        .host()
        .filter(|h| !h.is_empty())
        .ok_or_else(|| HarnessDownloadError::Transport("download URL missing host".into()))?;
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
        _ => Err(HarnessDownloadError::Transport(format!(
            "disallowed download host or scheme: {host}"
        ))),
    }
}

fn resolve_redirect(base: &str, location: &str) -> Result<String, HarnessDownloadError> {
    let loc = location.trim();
    if loc.starts_with("https://") || loc.starts_with("http://") {
        return Ok(loc.to_owned());
    }
    if loc.starts_with('/') {
        let base_uri: ureq::http::Uri = base
            .parse()
            .map_err(|_| HarnessDownloadError::Transport("malformed base URL".into()))?;
        let scheme = base_uri
            .scheme_str()
            .ok_or_else(|| HarnessDownloadError::Transport("missing scheme".into()))?;
        let authority = base_uri
            .authority()
            .ok_or_else(|| HarnessDownloadError::Transport("missing authority".into()))?;
        return Ok(format!("{scheme}://{authority}{loc}"));
    }
    Err(HarnessDownloadError::Transport(
        "unsupported redirect location".into(),
    ))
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

fn build_agent(https_only: bool) -> Result<Agent, HarnessDownloadError> {
    let proxy =
        resolve_host_proxy(None, https_only).map_err(|e| HarnessDownloadError::Transport(e.to_string()))?;
    Ok(Agent::config_builder()
        .tls_config(host_tls_config())
        .proxy(proxy)
        .https_only(https_only)
        // Redirects are followed manually so every hop is checked against ALLOWED_HOSTS.
        .max_redirects(0)
        .timeout_connect(Some(CONNECT_TIMEOUT))
        .timeout_per_read(Some(READ_TIMEOUT))
        .timeout_global(Some(GLOBAL_TIMEOUT))
        .build()
        .new_agent())
}

fn classify_cache_error(err: &AdapterError) -> HarnessDownloadError {
    if let Some(cache_err) = err.downcast_ref::<HarnessCacheError>() {
        return match cache_err {
            HarnessCacheError::DigestMismatch => HarnessDownloadError::DigestMismatch,
            HarnessCacheError::BadSize => HarnessDownloadError::TooLarge,
            _ => HarnessDownloadError::Cache(err.to_string()),
        };
    }
    HarnessDownloadError::Cache(err.to_string())
}

/// Streams the HTTP body directly into `HarnessCache::store` (which hashes once
/// in a single pass), enforcing the hard byte cap and recording transport I/O errors.
struct BoundedReader<R> {
    inner: R,
    total: u64,
    too_large: bool,
    io_error: Option<String>,
}

impl<R: Read> Read for BoundedReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self.inner.read(buf) {
            Ok(0) => Ok(0),
            Ok(n) => {
                self.total = self.total.saturating_add(n as u64);
                if self.total > HARNESS_ARTIFACT_MAX_BYTES {
                    self.too_large = true;
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "artifact exceeds maximum size",
                    ));
                }
                Ok(n)
            }
            Err(e) => {
                self.io_error = Some(e.to_string());
                Err(e)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use anclav_app::{CachedArtifact, HarnessCacheCleared};
    use anclav_domain::{DigestHasher, Harness, HarnessCacheSummary, sha256_hex};

    use super::*;
    use crate::test_server::TestServer;

    #[derive(Debug, Default)]
    struct TestCache {
        stored: RefCell<Vec<u8>>,
    }

    impl HarnessCache for TestCache {
        fn summary(&self) -> Result<HarnessCacheSummary, AdapterError> {
            Ok(HarnessCacheSummary::default())
        }
        fn is_cached(&self, _: &HarnessCacheKey, _: &Digest) -> Result<bool, AdapterError> {
            Ok(false)
        }
        fn open_verified(
            &self,
            _: &HarnessCacheKey,
            _: &Digest,
        ) -> Result<Option<CachedArtifact>, AdapterError> {
            Ok(None)
        }
        fn store(
            &self,
            key: &HarnessCacheKey,
            expected: &Digest,
            source: &mut dyn Read,
        ) -> Result<CachedHarnessEntry, AdapterError> {
            let mut data = Vec::new();
            source.read_to_end(&mut data)?;
            let mut hasher = DigestHasher::new(expected.clone());
            hasher.update(&data);
            let done = hasher.finish();
            if !done.vendor_matches {
                return Err(Box::new(HarnessCacheError::DigestMismatch));
            }
            *self.stored.borrow_mut() = data.clone();
            Ok(CachedHarnessEntry {
                harness: key.harness,
                arch: key.arch.clone(),
                version: key.version.clone(),
                sha256: done.sha256,
                size: data.len() as u64,
            })
        }
        fn clear(&self) -> Result<HarnessCacheCleared, AdapterError> {
            Ok(HarnessCacheCleared::default())
        }
    }

    #[test]
    fn every_catalog_harness_download_host_is_allowlisted() {
        for h in Harness::ALL {
            assert!(
                validate_download_url(h.package().artifact.url).is_ok(),
                "{} URL not allowlisted",
                h.id()
            );
        }
    }

    #[test]
    fn streams_verified_download_and_rejects_mismatch_and_disallowed_redirects() {
        let payload = b"fake-harness-archive-bytes";
        let server = TestServer::start(&[("pkg.tar.gz", payload)]);
        server.with(|s| {
            s.redirects
                .insert("good-redir".into(), format!("{}/pkg.tar.gz", server.base));
            s.redirects
                .insert("evil-redir".into(), "https://evil.example/pkg.tar.gz".into());
        });

        let cache = TestCache::default();
        let key = HarnessCacheKey::for_catalog(Harness::Codex).unwrap();
        let good = Digest::Sha256(sha256_hex(payload));

        let url = format!("{}/good-redir", server.base);
        let entry = HttpHarnessDownloader::fetch_url(&url, &key, &good, &cache).unwrap();
        assert_eq!(entry.size, payload.len() as u64);
        assert_eq!(*cache.stored.borrow(), payload);

        let wrong = Digest::Sha256("0".repeat(64));
        let err = HttpHarnessDownloader::fetch_url(&url, &key, &wrong, &cache).unwrap_err();
        assert!(matches!(err, HarnessDownloadError::DigestMismatch), "{err:?}");

        let evil = format!("{}/evil-redir", server.base);
        let err = HttpHarnessDownloader::fetch_url(&evil, &key, &good, &cache).unwrap_err();
        assert!(matches!(err, HarnessDownloadError::Transport(_)), "{err:?}");

        for bad in [
            "https://evil.example/pkg.tar.gz",
            "https://user@github.com/pkg.tar.gz",
            "http://github.com/pkg.tar.gz",
        ] {
            assert!(validate_download_url(bad).is_err(), "{bad}");
        }
    }
}
