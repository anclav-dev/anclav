//! Host-side SHA-256-verified harness binary cache on the local filesystem
//! (`<ANCLAV_HOME>/cache/harnesses/<harness>/<arch>/<version>/`).
//!
//! Every read and write uses `O_NOFOLLOW`, `0o700` private directories, `0o600`
//! atomic temp + fsync + rename, bounded sizes, and fail-closed SHA-256 + vendor
//! digest verification. Corrupt or tampered entries are deleted immediately.

#[path = "harness_cache_io.rs"]
mod io_ops;

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use anclav_app::{AdapterError, CachedArtifact, HarnessCache, HarnessCacheCleared};
use anclav_domain::{
    CachedHarnessEntry, CachedHarnessManifest, Digest, Harness, HarnessCacheError, HarnessCacheKey,
    HarnessCacheSummary,
};
use thiserror::Error;

use crate::backup;
use crate::json;

use io_ops::{
    ARTIFACT_FILE, MANIFEST_FILE, ReadFail, ensure_dir_chain, ensure_private_dir, exists_real_dir,
    path_chain_safe, prune_siblings, read_entry_manifest_if_intact, read_real_dirs, remove_corrupt_chain,
    remove_path_nofollow, verify_and_open, write_atomic_private, write_verified_stream,
};

const LOCK_FILE: &str = ".lock";

#[derive(Debug, Error)]
pub enum HarnessCacheFsError {
    #[error(transparent)]
    Cache(#[from] HarnessCacheError),
    #[error("refusing symlink in harness cache: {0}")]
    Symlink(PathBuf),
    #[error("harness cache I/O error: {0}")]
    Io(#[from] io::Error),
}

/// Filesystem adapter implementing [`HarnessCache`] under `<ANCLAV_HOME>/cache/harnesses`.
#[derive(Debug, Clone)]
pub struct FsHarnessCache {
    root: PathBuf,
}

impl FsHarnessCache {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn lock(&self, shared: bool) -> Result<File, HarnessCacheFsError> {
        if !exists_real_dir(&self.root)? {
            ensure_private_dir(&self.root)?;
        }
        if let Some(parent) = self.root.parent() {
            let _ = backup::exclude(parent);
        }
        Ok(json::hold(&self.root.join(LOCK_FILE), shared)?)
    }

    fn entry_dir(&self, key: &HarnessCacheKey) -> Result<PathBuf, HarnessCacheFsError> {
        key.validate()?;
        Ok(self
            .root
            .join(key.harness.id())
            .join(key.arch.as_str())
            .join(key.version.as_str()))
    }

    fn arch_dir(&self, key: &HarnessCacheKey) -> Result<PathBuf, HarnessCacheFsError> {
        key.validate()?;
        Ok(self.root.join(key.harness.id()).join(key.arch.as_str()))
    }

    fn delete_corrupt(&self, dir: &Path) {
        if let Ok(_guard) = self.lock(false) {
            remove_corrupt_chain(&self.root, dir);
        }
    }

    fn collect_entries(&self) -> Result<Vec<CachedHarnessEntry>, HarnessCacheFsError> {
        if !exists_real_dir(&self.root)? {
            return Ok(Vec::new());
        }
        let mut entries = Vec::new();
        for harness_entry in read_real_dirs(&self.root)? {
            let Some(harness) = Harness::from_id(&harness_entry.0) else {
                continue;
            };
            for arch_entry in read_real_dirs(&harness_entry.1)? {
                for ver_entry in read_real_dirs(&arch_entry.1)? {
                    if let Some(manifest) = read_entry_manifest_if_intact(&ver_entry.1)
                        && manifest.harness == harness
                        && manifest.arch.as_str() == arch_entry.0
                        && manifest.version.as_str() == ver_entry.0
                    {
                        entries.push(CachedHarnessEntry::from(&manifest));
                    }
                }
            }
        }
        Ok(entries)
    }
}

impl HarnessCache for FsHarnessCache {
    fn summary(&self) -> Result<HarnessCacheSummary, AdapterError> {
        if !exists_real_dir(&self.root)? {
            return Ok(HarnessCacheSummary::default());
        }
        let _guard = self.lock(true)?;
        Ok(HarnessCacheSummary::from_entries(self.collect_entries()?))
    }

    fn is_cached(&self, key: &HarnessCacheKey, expected: &Digest) -> Result<bool, AdapterError> {
        key.validate()?;
        if !exists_real_dir(&self.root)? {
            return Ok(false);
        }
        let _guard = self.lock(true)?;
        let dir = self.entry_dir(key)?;
        if !path_chain_safe(&self.root, &dir) {
            return Ok(false);
        }
        let Some(manifest) = read_entry_manifest_if_intact(&dir) else {
            return Ok(false);
        };
        Ok(manifest.matches(key, expected))
    }

    fn open_verified(
        &self,
        key: &HarnessCacheKey,
        expected: &Digest,
    ) -> Result<Option<CachedArtifact>, AdapterError> {
        key.validate()?;
        if !exists_real_dir(&self.root)? {
            return Ok(None);
        }
        let dir = self.entry_dir(key)?;
        let outcome = {
            let _guard = self.lock(true)?;
            if !path_chain_safe(&self.root, &dir) {
                Err(ReadFail::Corrupt)
            } else if !dir.exists() {
                Ok(None)
            } else {
                verify_and_open(&dir, key, expected).map(Some)
            }
        };
        match outcome {
            Ok(found) => Ok(found),
            Err(ReadFail::Corrupt) => {
                self.delete_corrupt(&dir);
                Ok(None)
            }
            Err(ReadFail::Io(e)) => Err(e.into()),
        }
    }

    fn store(
        &self,
        key: &HarnessCacheKey,
        expected: &Digest,
        source: &mut dyn Read,
    ) -> Result<CachedHarnessEntry, AdapterError> {
        key.validate()?;
        let _guard = self.lock(false)?;
        let arch_dir = self.arch_dir(key)?;
        let dir = self.entry_dir(key)?;
        ensure_dir_chain(&self.root, &dir)?;

        let artifact_dest = dir.join(ARTIFACT_FILE);
        let (size, digests) = match write_verified_stream(&dir, &artifact_dest, expected, source) {
            Ok(res) => res,
            Err(HarnessCacheFsError::Cache(e)) => return Err(Box::new(e)),
            Err(e) => return Err(e.into()),
        };
        let manifest = CachedHarnessManifest {
            harness: key.harness,
            arch: key.arch.clone(),
            version: key.version.clone(),
            sha256: digests.sha256,
            vendor_digest: expected.clone(),
            size,
        };
        manifest.validate()?;
        let manifest_bytes = serde_json::to_vec_pretty(&manifest)?;
        if let Err(e) = write_atomic_private(&dir, &dir.join(MANIFEST_FILE), &manifest_bytes) {
            remove_path_nofollow(&artifact_dest);
            return Err(e.into());
        }
        prune_siblings(&arch_dir, key.version.as_str());
        Ok(CachedHarnessEntry::from(&manifest))
    }

    fn clear(&self) -> Result<HarnessCacheCleared, AdapterError> {
        if !exists_real_dir(&self.root)? {
            return Ok(HarnessCacheCleared::default());
        }
        let _guard = self.lock(false)?;
        let entries = self.collect_entries()?;
        let summary = HarnessCacheSummary::from_entries(entries);
        for entry in fs::read_dir(&self.root)? {
            let entry = entry?;
            if entry.file_name() == LOCK_FILE {
                continue;
            }
            remove_path_nofollow(&entry.path());
        }
        Ok(HarnessCacheCleared {
            count: summary.count,
            bytes: summary.total_bytes,
        })
    }
}

#[cfg(test)]
#[path = "harness_cache_tests.rs"]
mod tests;
