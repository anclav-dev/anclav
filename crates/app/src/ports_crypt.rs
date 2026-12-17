//! Local encrypted profile containers (AES-256 APFS sparsebundle on macOS).

use std::fmt::Debug;
use std::path::PathBuf;
use std::sync::Arc;

use anclav_domain::{DiskKey, EncryptionError, ProfileId};

use crate::error::AppError;

/// The machine's records' folder in a mounted container (its connection logs,
/// journal, console, days and sync state): readable with the profile's key only.
pub const RECORDS_IN_CONTAINER: &str = "run";

/// Manages per-profile encrypted disk containers on this computer.
pub trait LocalCrypt: Debug {
    /// Verifies that local encrypted containers can be created on this computer.
    fn available(&self) -> Result<(), AppError>;
    /// Creates `<profile_dir>/vault.sparsebundle` encrypted with `key` and sparse ceiling `max_size_gib`.
    fn create(&self, id: &ProfileId, key: &DiskKey, max_size_gib: u32) -> Result<(), AppError>;
    /// Mounts `<profile_dir>/vault.sparsebundle` at `<profile_dir>/mnt` (idempotent if already mounted)
    /// and returns the mountpoint path.
    fn mount(&self, id: &ProfileId, key: &DiskKey) -> Result<PathBuf, AppError>;
    /// Detaches `<profile_dir>/mnt` if mounted and removes the empty mountpoint (idempotent).
    fn detach(&self, id: &ProfileId) -> Result<(), AppError>;
    /// Fast, zero-subprocess check whether `<profile_dir>/mnt` is currently mounted.
    fn is_mounted(&self, id: &ProfileId) -> bool;
    /// Actual on-disk size in bytes of `<profile_dir>/vault.sparsebundle` (`0` if absent).
    fn disk_usage_bytes(&self, id: &ProfileId) -> u64;
    /// Whether a container is there at all: one whose making was cut short may
    /// take no space yet, and still be in the way of the next.
    fn has_container(&self, id: &ProfileId) -> bool;
    /// Removes `<profile_dir>/vault.sparsebundle` (rejecting symlinks, ignoring `NotFound`).
    /// Used strictly during rollback if creation or migration fails before commit.
    fn remove_container(&self, id: &ProfileId) -> Result<(), AppError>;
}

impl<T: LocalCrypt + ?Sized> LocalCrypt for &T {
    fn available(&self) -> Result<(), AppError> {
        (**self).available()
    }
    fn create(&self, id: &ProfileId, key: &DiskKey, max_size_gib: u32) -> Result<(), AppError> {
        (**self).create(id, key, max_size_gib)
    }
    fn mount(&self, id: &ProfileId, key: &DiskKey) -> Result<PathBuf, AppError> {
        (**self).mount(id, key)
    }
    fn detach(&self, id: &ProfileId) -> Result<(), AppError> {
        (**self).detach(id)
    }
    fn is_mounted(&self, id: &ProfileId) -> bool {
        (**self).is_mounted(id)
    }
    fn disk_usage_bytes(&self, id: &ProfileId) -> u64 {
        (**self).disk_usage_bytes(id)
    }
    fn has_container(&self, id: &ProfileId) -> bool {
        (**self).has_container(id)
    }
    fn remove_container(&self, id: &ProfileId) -> Result<(), AppError> {
        (**self).remove_container(id)
    }
}

impl<T: LocalCrypt + ?Sized> LocalCrypt for Arc<T> {
    fn available(&self) -> Result<(), AppError> {
        (**self).available()
    }
    fn create(&self, id: &ProfileId, key: &DiskKey, max_size_gib: u32) -> Result<(), AppError> {
        (**self).create(id, key, max_size_gib)
    }
    fn mount(&self, id: &ProfileId, key: &DiskKey) -> Result<PathBuf, AppError> {
        (**self).mount(id, key)
    }
    fn detach(&self, id: &ProfileId) -> Result<(), AppError> {
        (**self).detach(id)
    }
    fn is_mounted(&self, id: &ProfileId) -> bool {
        (**self).is_mounted(id)
    }
    fn disk_usage_bytes(&self, id: &ProfileId) -> u64 {
        (**self).disk_usage_bytes(id)
    }
    fn has_container(&self, id: &ProfileId) -> bool {
        (**self).has_container(id)
    }
    fn remove_container(&self, id: &ProfileId) -> Result<(), AppError> {
        (**self).remove_container(id)
    }
}

/// Stand-in `LocalCrypt` when local encryption is unavailable or unused in tests.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopLocalCrypt;

impl LocalCrypt for NoopLocalCrypt {
    fn available(&self) -> Result<(), AppError> {
        Err(AppError::Encryption(EncryptionError::LocalUnsupported))
    }

    fn create(&self, _: &ProfileId, _: &DiskKey, _: u32) -> Result<(), AppError> {
        Err(AppError::Encryption(EncryptionError::LocalUnsupported))
    }

    fn mount(&self, _: &ProfileId, _: &DiskKey) -> Result<PathBuf, AppError> {
        Err(AppError::Encryption(EncryptionError::LocalUnsupported))
    }

    fn detach(&self, _: &ProfileId) -> Result<(), AppError> {
        Ok(())
    }

    fn is_mounted(&self, _: &ProfileId) -> bool {
        false
    }

    fn disk_usage_bytes(&self, _: &ProfileId) -> u64 {
        0
    }

    fn has_container(&self, _: &ProfileId) -> bool {
        false
    }

    fn remove_container(&self, _: &ProfileId) -> Result<(), AppError> {
        Ok(())
    }
}
