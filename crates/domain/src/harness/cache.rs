//! Host-side harness binary cache types, validation, streaming digest hashing,
//! and guest-agent staging wire messages. Pure domain types: no I/O.

use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256, Sha512};
use thiserror::Error;

use crate::browser::is_sha256_hex;
use crate::files::Bytes;
use crate::privacy::EnvVar;

use super::{Digest, Harness, Install, PlainName, PlanError, Sum};

/// Target architecture of the pinned guest harness catalog (arm64 default).
pub const HARNESS_CACHE_ARCH: &str = "linux-arm64";
/// Target architecture key for `x86_64` Linux guests and Direct VPS hosts.
pub(super) const HARNESS_CACHE_ARCH_X86_64: &str = "linux-x86_64";

/// Whether `arch` names an `x86_64` / `amd64` target.
pub(super) fn is_x86_64_arch(arch: &str) -> bool {
    matches!(arch, "x86_64" | "amd64" | "linux-x86_64" | "linux-x64")
}

/// Normalizes a target CPU architecture string into a cache directory segment.
pub(super) fn cache_arch_for(arch: &str) -> &'static str {
    if is_x86_64_arch(arch) {
        HARNESS_CACHE_ARCH_X86_64
    } else {
        HARNESS_CACHE_ARCH
    }
}
/// Maximum size accepted for a single harness artifact (512 MiB).
pub const HARNESS_ARTIFACT_MAX_BYTES: u64 = 512 * 1024 * 1024;
/// Chunk size when streaming a cached artifact to the guest (1 MiB, well under `MAX_LINE`).
pub const HARNESS_CHUNK_BYTES: usize = 1024 * 1024;
/// Maximum byte length of a cached entry's `manifest.json` (16 KiB).
pub const HARNESS_CACHE_MANIFEST_MAX_BYTES: usize = 16 * 1024;

/// Why a cache key, manifest, or cached artifact is refused.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum HarnessCacheError {
    #[error("invalid cache path segment: {0}")]
    BadSegment(String),
    #[error("invalid SHA-256 digest in cache manifest")]
    BadSha256,
    #[error("harness artifact size out of bounds")]
    BadSize,
    #[error("harness artifact digest mismatch")]
    DigestMismatch,
    #[error("corrupt harness cache manifest")]
    CorruptManifest,
}

/// Validated path key `<harness>/<arch>/<version>` inside the host cache.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct HarnessCacheKey {
    pub harness: Harness,
    pub arch: PlainName,
    pub version: PlainName,
}

impl HarnessCacheKey {
    /// Builds a validated key, rejecting any path traversal segment (`..`).
    pub fn new(harness: Harness, arch: &str, version: &str) -> Result<Self, HarnessCacheError> {
        let arch = cache_segment(arch)?;
        let version = cache_segment(version)?;
        Ok(Self {
            harness,
            arch,
            version,
        })
    }

    /// Cache key for the catalog's pinned build of `harness` (arm64 default).
    pub fn for_catalog(harness: Harness) -> Result<Self, PlanError> {
        Self::for_catalog_arch(harness, HARNESS_CACHE_ARCH)
    }

    /// Cache key for the catalog's pinned build of `harness` on `arch`.
    pub fn for_catalog_arch(harness: Harness, arch: &str) -> Result<Self, PlanError> {
        Ok(Self {
            harness,
            arch: PlainName::try_from(cache_arch_for(arch).to_owned())?,
            version: PlainName::try_from(harness.package().version.to_owned())?,
        })
    }

    /// Checks that `arch` and `version` contain no traversal sequences.
    pub fn validate(&self) -> Result<(), HarnessCacheError> {
        check_segment(self.arch.as_str())?;
        check_segment(self.version.as_str())?;
        Ok(())
    }
}

/// Checks a single cache directory segment: valid [`PlainName`] and no `..`.
fn cache_segment(raw: &str) -> Result<PlainName, HarnessCacheError> {
    check_segment(raw)?;
    PlainName::try_from(raw.to_owned()).map_err(|_| HarnessCacheError::BadSegment(raw.to_owned()))
}

fn check_segment(raw: &str) -> Result<(), HarnessCacheError> {
    if raw.contains("..") {
        return Err(HarnessCacheError::BadSegment(raw.to_owned()));
    }
    Ok(())
}

/// Metadata written atomically beside a cached harness `artifact`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CachedHarnessManifest {
    pub harness: Harness,
    pub arch: PlainName,
    pub version: PlainName,
    /// Lowercase 64-hex SHA-256 of the raw `artifact` file.
    pub sha256: String,
    /// Vendor digest verified when stored (`Sha256` or `Sha512`).
    pub vendor_digest: Digest,
    /// Exact byte length of `artifact`.
    pub size: u64,
}

impl CachedHarnessManifest {
    /// Validates every field of the manifest fail-closed.
    pub fn validate(&self) -> Result<(), HarnessCacheError> {
        check_segment(self.arch.as_str())?;
        check_segment(self.version.as_str())?;
        if !is_sha256_hex(&self.sha256) {
            return Err(HarnessCacheError::BadSha256);
        }
        if self.size == 0 || self.size > HARNESS_ARTIFACT_MAX_BYTES {
            return Err(HarnessCacheError::BadSize);
        }
        if let Digest::Sha256(ref vendor) = self.vendor_digest
            && vendor != &self.sha256
        {
            return Err(HarnessCacheError::DigestMismatch);
        }
        Ok(())
    }

    /// Whether this manifest matches `key` and `expected` vendor digest.
    pub fn matches(&self, key: &HarnessCacheKey, expected: &Digest) -> bool {
        self.harness == key.harness
            && self.arch == key.arch
            && self.version == key.version
            && &self.vendor_digest == expected
    }
}

/// One verified harness entry present in the host cache.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CachedHarnessEntry {
    pub harness: Harness,
    pub arch: PlainName,
    pub version: PlainName,
    pub sha256: String,
    pub size: u64,
}

impl From<&CachedHarnessManifest> for CachedHarnessEntry {
    fn from(m: &CachedHarnessManifest) -> Self {
        Self {
            harness: m.harness,
            arch: m.arch.clone(),
            version: m.version.clone(),
            sha256: m.sha256.clone(),
            size: m.size,
        }
    }
}

/// Summary of the host-side harness cache for CLI status and Settings → Storage.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HarnessCacheSummary {
    pub entries: Vec<CachedHarnessEntry>,
    pub count: usize,
    pub total_bytes: u64,
}

impl HarnessCacheSummary {
    pub fn from_entries(mut entries: Vec<CachedHarnessEntry>) -> Self {
        entries.sort_by(|a, b| {
            (a.harness, a.arch.as_str(), a.version.as_str()).cmp(&(
                b.harness,
                b.arch.as_str(),
                b.version.as_str(),
            ))
        });
        let count = entries.len();
        let total_bytes = entries.iter().fold(0u64, |acc, e| acc.saturating_add(e.size));
        Self {
            entries,
            count,
            total_bytes,
        }
    }
}

/// Streaming hasher that always computes SHA-256 and, when the vendor publishes
/// SHA-512, computes SHA-512 in the same single pass.
#[derive(Clone)]
pub struct DigestHasher {
    sha256: Sha256,
    sha512: Option<Sha512>,
    expected: Digest,
}

impl std::fmt::Debug for DigestHasher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DigestHasher")
            .field("expected", &self.expected)
            .finish_non_exhaustive()
    }
}

/// Outcome of hashing a complete artifact stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HashedDigests {
    /// Always-computed lowercase 64-hex SHA-256 of the bytes.
    pub sha256: String,
    /// True only when the bytes matched the expected vendor [`Digest`].
    pub vendor_matches: bool,
}

impl DigestHasher {
    pub fn new(expected: Digest) -> Self {
        let sha512 = matches!(expected, Digest::Sha512(_)).then(Sha512::new);
        Self {
            sha256: Sha256::new(),
            sha512,
            expected,
        }
    }

    pub fn update(&mut self, data: &[u8]) {
        self.sha256.update(data);
        if let Some(ref mut s512) = self.sha512 {
            s512.update(data);
        }
    }

    pub fn finish(self) -> HashedDigests {
        let sha256 = hex_lower(&self.sha256.finalize());
        let vendor_matches = match (&self.expected, self.sha512) {
            (Digest::Sha256(want), _) => sha256 == *want,
            (Digest::Sha512(want), Some(s512)) => hex_lower(&s512.finalize()) == *want,
            (Digest::Sha512(_), None) => false,
        };
        HashedDigests {
            sha256,
            vendor_matches,
        }
    }
}

/// Converts a catalog [`Sum`] into a wire [`Digest`].
pub fn digest_of_sum(sum: Sum) -> Digest {
    match sum {
        Sum::Sha256(h) => Digest::Sha256(h.to_owned()),
        Sum::Sha512(h) => Digest::Sha512(h.to_owned()),
    }
}

fn hex_lower(bytes: &[u8]) -> String {
    crate::hex_util::hex_encode(bytes)
}

/// Chunked transfer of a host-cached harness artifact into the guest so the
/// guest verifies its digest and installs without touching the network.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum HarnessStageAsk {
    /// Starts staging a verified artifact for `package` (`version`, `digest`, `size`).
    Begin {
        package: PlainName,
        version: PlainName,
        digest: Digest,
        size: u64,
    },
    /// Appends one chunk (at most [`HARNESS_CHUNK_BYTES`]) to `transfer`.
    Chunk { transfer: u64, bytes: Bytes },
    /// Verifies the staged artifact against `install.digest`, unpacks, links,
    /// and applies `environment`; returns installed folder bytes.
    Install {
        transfer: u64,
        install: Box<Install>,
        environment: Vec<EnvVar>,
    },
    /// Cancels an in-progress staging transfer and deletes its staging file.
    Cancel { transfer: u64 },
}

/// Guest reply to [`HarnessStageAsk`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "done", rename_all = "snake_case")]
pub enum HarnessStageAnswer {
    Transfer { transfer: u64 },
    Ack,
    Installed { bytes: u64 },
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::browser::sha256_hex;

    #[test]
    fn cache_key_rejects_traversal_and_invalid_segments() {
        for bad in ["", "..", "../etc", "a..b", "a/b", ".hidden", "ARM64", "a b"] {
            assert!(
                HarnessCacheKey::new(Harness::ClaudeCode, bad, "1.0.0").is_err(),
                "{bad:?}"
            );
            assert!(
                HarnessCacheKey::new(Harness::ClaudeCode, "linux-arm64", bad).is_err(),
                "{bad:?}"
            );
        }
        let ok = HarnessCacheKey::new(Harness::Cursor, "linux-arm64", "2026.12.04-3564be9").unwrap();
        assert_eq!(ok.arch.as_str(), "linux-arm64");
        assert_eq!(ok.version.as_str(), "2026.12.04-3564be9");
    }

    #[test]
    fn every_catalog_harness_produces_a_valid_cache_key() {
        for h in Harness::ALL {
            let key = HarnessCacheKey::for_catalog(h).unwrap();
            assert!(key.validate().is_ok());
            assert_eq!(key.arch.as_str(), HARNESS_CACHE_ARCH);
            assert_eq!(key.version.as_str(), h.package().version);
        }
    }

    #[test]
    fn digest_hasher_verifies_sha256_and_sha512_in_one_pass() {
        let payload = b"harness-binary-payload";
        let expected_256 = sha256_hex(payload);
        let mut h = DigestHasher::new(Digest::Sha256(expected_256.clone()));
        h.update(&payload[..7]);
        h.update(&payload[7..]);
        let done = h.finish();
        assert_eq!(done.sha256, expected_256);
        assert!(done.vendor_matches);

        let mut wrong = DigestHasher::new(Digest::Sha256("0".repeat(64)));
        wrong.update(payload);
        assert!(!wrong.finish().vendor_matches);

        let expected_512 = hex_lower(&Sha512::digest(payload));
        let mut h512 = DigestHasher::new(Digest::Sha512(expected_512));
        h512.update(payload);
        let done512 = h512.finish();
        assert_eq!(done512.sha256, expected_256);
        assert!(done512.vendor_matches);
    }

    #[test]
    fn manifest_validation_rejects_bad_size_or_mismatched_sha256() {
        let key = HarnessCacheKey::for_catalog(Harness::Kimi).unwrap();
        let sha = "a".repeat(64);
        let mut m = CachedHarnessManifest {
            harness: key.harness,
            arch: key.arch,
            version: key.version,
            sha256: sha.clone(),
            vendor_digest: Digest::Sha256(sha),
            size: 1024,
        };
        assert!(m.validate().is_ok());

        m.size = 0;
        assert_eq!(m.validate(), Err(HarnessCacheError::BadSize));
        m.size = HARNESS_ARTIFACT_MAX_BYTES + 1;
        assert_eq!(m.validate(), Err(HarnessCacheError::BadSize));
        m.size = 1024;

        m.vendor_digest = Digest::Sha256("b".repeat(64));
        assert_eq!(m.validate(), Err(HarnessCacheError::DigestMismatch));

        m.sha256 = "not-hex".into();
        assert_eq!(m.validate(), Err(HarnessCacheError::BadSha256));
    }
}
