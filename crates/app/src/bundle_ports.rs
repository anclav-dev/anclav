//! Port types and trait for encrypted `.anclav` profile bundles (`bundle.rs`).

use std::any::Any;
use std::fmt;
use std::path::Path;

use anclav_domain::{BundleManifest, PortableProfile, ProfileId, ProfileSecrets};

use crate::ports::PortResult;

/// Disk file sizes for a profile's local persistent disk (`disk.raw`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiskFileInfo {
    /// Logical (nominal) file length in bytes.
    pub logical_bytes: u64,
    /// Actual allocated blocks on the filesystem in bytes.
    pub allocated_bytes: u64,
}

/// Request passed to [`ProfileBundlePort::write_bundle`] to stream an encrypted bundle.
#[derive(Debug)]
pub struct WriteBundleRequest<'a> {
    pub profile_id: &'a ProfileId,
    pub out_path: &'a Path,
    pub passphrase: &'a str,
    pub manifest: &'a BundleManifest,
    pub profile: &'a PortableProfile,
    pub secrets: Option<&'a ProfileSecrets>,
    pub include_disk: bool,
}

/// Rollback-safe handle to a staged disk file unpacked from a bundle.
///
/// Dropping it without passing to [`ProfileBundlePort::commit_disk`] removes the
/// temporary staging file so a failed import leaves zero artifacts behind.
#[must_use = "commit or drop the staged disk"]
pub struct StagedDisk {
    inner: Box<dyn Any + Send>,
    logical_bytes: u64,
}

impl StagedDisk {
    pub fn new(inner: impl Any + Send, logical_bytes: u64) -> Self {
        Self {
            inner: Box::new(inner),
            logical_bytes,
        }
    }

    /// Verified uncompressed byte length of the staged disk image.
    pub const fn logical_bytes(&self) -> u64 {
        self.logical_bytes
    }

    /// Extracts the adapter's concrete staged-disk value.
    pub fn into_inner<T: Any + Send>(self) -> Result<T, Self> {
        let logical_bytes = self.logical_bytes;
        match self.inner.downcast::<T>() {
            Ok(v) => Ok(*v),
            Err(inner) => Err(Self { inner, logical_bytes }),
        }
    }
}

impl fmt::Debug for StagedDisk {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("StagedDisk")
    }
}

/// Fully authenticated contents unpacked from a `.anclav` bundle prior to commit.
#[derive(Debug)]
pub struct UnpackedBundle {
    pub manifest: BundleManifest,
    pub profile: PortableProfile,
    pub secrets: Option<ProfileSecrets>,
    pub disk: Option<StagedDisk>,
}

/// Storage & cryptography port for `.anclav` profile bundles, implemented in `anclav-store-fs`.
pub trait ProfileBundlePort {
    /// Current UNIX timestamp in seconds for `manifest.exported_at_unix`.
    fn now_unix(&self) -> u64;
    /// Local disk sizes for `id`, or `None` if no disk file exists yet.
    fn disk_info(&self, id: &ProfileId) -> PortResult<Option<DiskFileInfo>>;
    /// Encrypts and streams a bundle atomically to `out_path`; returns output bytes written.
    fn write_bundle(&self, req: WriteBundleRequest<'_>) -> PortResult<u64>;
    /// Decrypts only Entry 0 (`manifest.json`) for fast preview without unpacking disk data.
    fn inspect_bundle(&self, in_path: &Path, passphrase: &str) -> PortResult<BundleManifest>;
    /// Fully decrypts and verifies every entry in `in_path`, staging any disk image safely.
    fn unpack_bundle(
        &self,
        in_path: &Path,
        passphrase: &str,
        max_disk_bytes: u64,
    ) -> PortResult<UnpackedBundle>;
    /// Atomically installs a staged disk into `profiles/<id>/disk.raw` (`0o600`, no backups).
    fn commit_disk(&self, id: &ProfileId, staged: StagedDisk) -> PortResult<()>;
}
