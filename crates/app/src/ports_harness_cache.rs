//! Ports for the host-side SHA-256-verified harness binary cache and its
//! host-side HTTPS downloader (ADR 0001).

use std::fmt;
use std::io::Read;

use anclav_domain::{
    CachedHarnessEntry, CachedHarnessManifest, Digest, HarnessCacheKey, HarnessCacheSummary, HttpsUrl,
};
use thiserror::Error;

use crate::ports::PortResult;

/// A cached harness artifact whose verified stream is ready to read from byte 0.
pub struct CachedArtifact {
    pub manifest: CachedHarnessManifest,
    pub reader: Box<dyn Read + Send>,
}

impl fmt::Debug for CachedArtifact {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CachedArtifact")
            .field("manifest", &self.manifest)
            .finish_non_exhaustive()
    }
}

/// What clearing the host harness cache removed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HarnessCacheCleared {
    pub count: usize,
    pub bytes: u64,
}

/// Host-side SHA-256-verified cache of harness installers/archives.
pub trait HarnessCache: fmt::Debug {
    /// Lists all valid cached entries with total count and disk usage.
    fn summary(&self) -> PortResult<HarnessCacheSummary>;

    /// Fast presence check for UI badges/listings (verifies manifest metadata
    /// and file size without hashing hundreds of megabytes). Actual installs
    /// always perform full SHA-256 verification via [`Self::open_verified`].
    fn is_cached(&self, key: &HarnessCacheKey, expected: &Digest) -> PortResult<bool>;

    /// Opens the cached artifact with `O_NOFOLLOW`, verifies BOTH its SHA-256
    /// and `expected` vendor digest over the open FD, and rewinds to offset 0.
    /// Corrupt, tampered, or mismatched entries are deleted fail-closed and
    /// reported as `Ok(None)`.
    fn open_verified(&self, key: &HarnessCacheKey, expected: &Digest) -> PortResult<Option<CachedArtifact>>;

    /// Streams `source` into a `0o600` temp file, enforces the artifact size
    /// limit, verifies `expected` vendor digest + computes SHA-256 fail-closed,
    /// atomically moves into `<harness>/<arch>/<version>/`, and prunes older
    /// cached versions of the same `(harness, arch)`.
    fn store(
        &self,
        key: &HarnessCacheKey,
        expected: &Digest,
        source: &mut dyn Read,
    ) -> PortResult<CachedHarnessEntry>;

    /// Removes every cached harness artifact on the host.
    fn clear(&self) -> PortResult<HarnessCacheCleared>;
}

/// Failure modes for host-side harness artifact downloads.
#[derive(Debug, Error)]
pub enum HarnessDownloadError {
    /// Downloaded bytes did not match the catalog's pinned vendor digest.
    /// Callers MUST fail closed and never retry through another route.
    #[error("downloaded harness artifact failed digest verification")]
    DigestMismatch,
    /// Downloaded bytes exceeded the bounded artifact size limit.
    #[error("downloaded harness artifact exceeds size limit")]
    TooLarge,
    /// Transport, TLS, DNS, or HTTP error while reaching the vendor host.
    #[error("download harness artifact: {0}")]
    Transport(String),
    /// Local cache persistence error while storing the verified stream.
    #[error("store downloaded harness in cache: {0}")]
    Cache(String),
}

/// Host-side HTTPS downloader that streams a catalog artifact into a [`HarnessCache`].
pub trait HarnessDownloader: fmt::Debug {
    fn download_to_cache(
        &self,
        url: &HttpsUrl,
        key: &HarnessCacheKey,
        expected: &Digest,
        cache: &dyn HarnessCache,
    ) -> Result<CachedHarnessEntry, HarnessDownloadError>;
}

/// No-op cache adapter for contexts or tests without host caching.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoHarnessCache;

impl HarnessCache for NoHarnessCache {
    fn summary(&self) -> PortResult<HarnessCacheSummary> {
        Ok(HarnessCacheSummary::default())
    }

    fn is_cached(&self, _: &HarnessCacheKey, _: &Digest) -> PortResult<bool> {
        Ok(false)
    }

    fn open_verified(&self, _: &HarnessCacheKey, _: &Digest) -> PortResult<Option<CachedArtifact>> {
        Ok(None)
    }

    fn store(&self, _: &HarnessCacheKey, _: &Digest, _: &mut dyn Read) -> PortResult<CachedHarnessEntry> {
        Err("harness cache is not configured".into())
    }

    fn clear(&self) -> PortResult<HarnessCacheCleared> {
        Ok(HarnessCacheCleared::default())
    }
}
