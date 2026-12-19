//! Host-side harness cache use cases: status, prefetch, clear, and streaming a
//! verified cached artifact into a running machine.

use std::io::Read;

use anclav_domain::{
    Bytes, CachedHarnessEntry, EnvVar, HARNESS_CHUNK_BYTES, Harness, HarnessCacheKey, HarnessCacheSummary,
    HarnessStageAnswer, HarnessStageAsk, HttpsUrl, Install, ProfileId,
};

use crate::error::{AppError, StepExt};
use crate::ports::{
    CachedArtifact, HarnessCache, HarnessCacheCleared, HarnessDownloadError, HarnessDownloader,
    MachineRuntime,
};

/// Outcome of [`HarnessCacheService::prefetch`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrefetchOutcome {
    /// Already present and verified by SHA-256 in the host cache.
    AlreadyCached(CachedHarnessEntry),
    /// Downloaded, verified, stored atomically, and older versions pruned.
    Downloaded(CachedHarnessEntry),
}

/// Host-level inspection, prefetch, and cleanup of cached harness binaries.
#[derive(Debug)]
pub struct HarnessCacheService<'a, C, D> {
    pub cache: &'a C,
    pub downloader: &'a D,
}

impl<C: HarnessCache, D> HarnessCacheService<'_, C, D> {
    /// Lists all cached harnesses with count and total disk usage.
    pub fn status(&self) -> Result<HarnessCacheSummary, AppError> {
        self.cache.summary().step("read harness cache status")
    }

    /// Clears every cached harness artifact on the host.
    pub fn clear(&self) -> Result<HarnessCacheCleared, AppError> {
        self.cache.clear().step("clear harness cache")
    }
}

impl<C: HarnessCache, D: HarnessDownloader> HarnessCacheService<'_, C, D> {
    /// Ensures `harness`'s pinned catalog artifact is cached and SHA-256
    /// verified on the host, downloading once if absent or corrupt.
    pub fn prefetch(&self, harness: Harness) -> Result<PrefetchOutcome, AppError> {
        let arch = std::env::consts::ARCH;
        let key = HarnessCacheKey::for_catalog_arch(harness, arch)?;
        let expected = harness.catalog_digest_for(arch);
        if let Some(artifact) = self
            .cache
            .open_verified(&key, &expected)
            .step("verify cached harness")?
        {
            return Ok(PrefetchOutcome::AlreadyCached(CachedHarnessEntry::from(
                &artifact.manifest,
            )));
        }
        let url = HttpsUrl::try_from(harness.package().artifact_for(arch).url.to_owned())?;
        let entry = self
            .downloader
            .download_to_cache(&url, &key, &expected, self.cache)
            .map_err(|e| AppError::Adapter {
                step: "download harness to host cache",
                source: Box::new(e),
            })?;
        Ok(PrefetchOutcome::Downloaded(entry))
    }
}

/// Downloads `harness` into `cache` and opens the verified artifact for streaming.
/// Always fails closed on digest mismatch, size overflow, cache error, or transport error.
pub(crate) fn download_verified(
    cache: &dyn HarnessCache,
    downloader: &dyn HarnessDownloader,
    harness: Harness,
    key: &HarnessCacheKey,
) -> Result<CachedArtifact, AppError> {
    let arch = key.arch.as_str();
    let url = HttpsUrl::try_from(harness.package().artifact_for(arch).url.to_owned())?;
    let expected = harness.catalog_digest_for(arch);
    match downloader.download_to_cache(&url, key, &expected, cache) {
        Ok(_) => cache
            .open_verified(key, &expected)
            .step("verify cached harness")?
            .ok_or_else(|| AppError::Adapter {
                step: "verify cached harness",
                source: "cached artifact vanished after write".into(),
            }),
        Err(e @ HarnessDownloadError::DigestMismatch) => Err(AppError::Adapter {
            step: "verify harness download",
            source: Box::new(e),
        }),
        Err(e @ (HarnessDownloadError::TooLarge | HarnessDownloadError::Transport(_))) => {
            Err(AppError::Adapter {
                step: "download harness",
                source: Box::new(e),
            })
        }
        Err(HarnessDownloadError::Cache(msg)) => Err(AppError::Adapter {
            step: "cache harness",
            source: msg.into(),
        }),
    }
}

/// Streams a verified [`CachedArtifact`] into the running machine and triggers
/// guest-side verification, unpacking, linking, and environment update.
pub(crate) fn stream_to_guest(
    runtime: &impl MachineRuntime,
    id: &ProfileId,
    install: Install,
    environment: Vec<EnvVar>,
    mut artifact: CachedArtifact,
) -> Result<u64, AppError> {
    let HarnessStageAnswer::Transfer { transfer } = runtime
        .harness_stage(
            id,
            HarnessStageAsk::Begin {
                package: install.id.clone(),
                version: install.version.clone(),
                digest: install.digest.clone(),
                size: artifact.manifest.size,
            },
        )
        .step("start cached harness transfer")?
    else {
        return Err(AppError::Adapter {
            step: "start cached harness transfer",
            source: "unexpected reply from guest".into(),
        });
    };
    let mut buf = vec![0u8; HARNESS_CHUNK_BYTES];
    loop {
        let n = artifact.reader.read(&mut buf).map_err(|e| AppError::Adapter {
            step: "read cached harness",
            source: e.into(),
        })?;
        if n == 0 {
            break;
        }
        if let Err(e) = runtime
            .harness_stage(
                id,
                HarnessStageAsk::Chunk {
                    transfer,
                    bytes: Bytes(buf[..n].to_vec()),
                },
            )
            .step("stream cached harness to machine")
        {
            let _ = runtime.harness_stage(id, HarnessStageAsk::Cancel { transfer });
            return Err(e);
        }
    }
    match runtime
        .harness_stage(
            id,
            HarnessStageAsk::Install {
                transfer,
                install: Box::new(install),
                environment,
            },
        )
        .step("install cached harness in the machine")
    {
        Ok(HarnessStageAnswer::Installed { bytes }) => Ok(bytes),
        Ok(_) => {
            let _ = runtime.harness_stage(id, HarnessStageAsk::Cancel { transfer });
            Err(AppError::Adapter {
                step: "install cached harness in the machine",
                source: "unexpected reply from guest".into(),
            })
        }
        Err(e) => {
            let _ = runtime.harness_stage(id, HarnessStageAsk::Cancel { transfer });
            Err(e)
        }
    }
}

#[cfg(test)]
#[path = "harness_cache_tests.rs"]
mod tests;
