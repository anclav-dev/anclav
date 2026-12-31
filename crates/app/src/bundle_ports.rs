//! Port types and trait for encrypted `.anclav` profile bundles (`bundle.rs`).

use std::any::Any;
use std::fmt;
use std::io::Read;
use std::path::{Path, PathBuf};

use anclav_domain::{BundleManifest, PortableProfile, Profile, ProfileId, ProfileSecrets};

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
    /// Path to a validated `.tar.gz` file staged for `BundleDiskMode::UserData` (format v3).
    pub user_data_path: Option<&'a Path>,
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

/// Rollback-safe handle to a staged portable user-data archive (`.tar.gz`) unpacked or
/// prepared during export/import. Dropping it removes the temporary file automatically.
#[must_use = "commit or drop the staged user data"]
pub struct StagedUserData {
    inner: Box<dyn Any + Send>,
    uncompressed_bytes: u64,
    path: Option<PathBuf>,
}

impl StagedUserData {
    pub fn new(inner: impl Any + Send, uncompressed_bytes: u64, path: Option<PathBuf>) -> Self {
        Self {
            inner: Box::new(inner),
            uncompressed_bytes,
            path,
        }
    }

    /// Verified uncompressed tar byte length of the user data archive.
    pub const fn uncompressed_bytes(&self) -> u64 {
        self.uncompressed_bytes
    }

    /// Temporary filesystem path when backed by a local file (used during export).
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Extracts the adapter's concrete staged-user-data value.
    pub fn into_inner<T: Any + Send>(self) -> Result<T, Self> {
        let Self {
            inner,
            uncompressed_bytes,
            path,
        } = self;
        match inner.downcast::<T>() {
            Ok(v) => Ok(*v),
            Err(inner) => Err(Self {
                inner,
                uncompressed_bytes,
                path,
            }),
        }
    }
}

impl fmt::Debug for StagedUserData {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("StagedUserData")
    }
}

/// Live guest-side `$HOME` tar stream adapter (implemented over authenticated SSH in `anclav-ssh`).
pub trait GuestUserData {
    /// Runs `tar --create` on `$HOME` of a running profile and passes its raw stdout stream to `sink`.
    fn export_home(
        &self,
        profile: &Profile,
        sink: &mut dyn FnMut(&mut dyn Read) -> PortResult<StagedUserData>,
    ) -> PortResult<StagedUserData>;
    /// Extracts a host-validated gzipped tar archive into `$HOME` of a running profile as its user.
    fn restore_home(&self, profile: &Profile, tar_gz: &mut dyn Read) -> PortResult<()>;
}

/// Fully authenticated contents unpacked from a `.anclav` bundle prior to commit.
#[derive(Debug)]
pub struct UnpackedBundle {
    pub manifest: BundleManifest,
    pub profile: PortableProfile,
    pub secrets: Option<ProfileSecrets>,
    pub disk: Option<StagedDisk>,
    pub user_data: Option<StagedUserData>,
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
    /// Whether `profiles/<id>/pending-data.tar.gz` is waiting to be restored on first start.
    fn has_pending_user_data(&self, _id: &ProfileId) -> bool {
        false
    }
    /// Reads `/home/<guest_user>` offline from a stopped local `disk.raw` into a validated `.tar.gz`.
    fn export_offline_user_data(&self, _id: &ProfileId, _guest_user: &str) -> PortResult<StagedUserData> {
        Err(Box::new(anclav_domain::BundleError::NoUserData))
    }
    /// Filters and validates a raw tar stream from a live guest into a staged `.tar.gz`.
    fn stage_live_user_data(&self, _tar_stream: &mut dyn Read) -> PortResult<StagedUserData> {
        Err(Box::new(anclav_domain::BundleError::NoUserData))
    }
    /// Atomically installs staged portable user data into `profiles/<id>/pending-data.tar.gz`.
    fn commit_user_data(&self, _id: &ProfileId, _staged: StagedUserData) -> PortResult<()> {
        Ok(())
    }
    /// If `profiles/<id>/pending-data.tar.gz` exists, locks it, validates and streams it to `apply`,
    /// and removes it only after `apply` succeeds. Returns `true` when data was restored.
    fn apply_pending_user_data(
        &self,
        _id: &ProfileId,
        _apply: &mut dyn FnMut(&mut dyn Read) -> PortResult<()>,
    ) -> PortResult<bool> {
        Ok(false)
    }
}
