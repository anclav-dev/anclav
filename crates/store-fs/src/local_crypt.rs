//! Local encrypted profile containers: macOS AES-256 APFS sparsebundles via
//! `/usr/bin/hdiutil` (`local_crypt_macos`) and Linux AES-256-GCM userspace FUSE
//! containers via `gocryptfs` + `fusermount3`/`fusermount` (`local_crypt_linux`).
//!
//! Security invariants:
//! - Helper binaries are invoked by fixed absolute paths with a cleared environment.
//! - Passphrases (`DiskKey`) are piped strictly over `stdin`, never in argv/env/files/logs.
//! - Symlinks at profile/bundle/mountpoint paths are rejected before mounting or detaching.
//! - Bundle directories and mountpoints use mode `0o700`, files `0o600`, and macOS
//!   containers are excluded from Time Machine backups.

use std::fs;
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use anclav_app::{AppError, LocalCrypt};
use anclav_domain::{DiskKey, EncryptionError, ProfileId};

use crate::disks::allocated_bytes;
use crate::layout::Layout;

/// Encrypted container directory name inside `<profile_dir>/`.
#[cfg(target_os = "macos")]
pub(crate) const VAULT_BUNDLE: &str = "vault.sparsebundle";
/// Encrypted container directory name inside `<profile_dir>/` (`gocryptfs` ciphertext dir on Linux).
#[cfg(not(target_os = "macos"))]
pub(crate) const VAULT_BUNDLE: &str = "vault.crypt";
/// Mountpoint directory name inside `<profile_dir>/`.
pub(crate) const MOUNT_DIR: &str = "mnt";
/// Safe ASCII APFS volume name prefix (never names the host or product).
#[cfg(any(target_os = "macos", test))]
const VOLNAME_PREFIX: &str = "v-";
/// Hex characters from FNV-1a hash used in the APFS volume name.
#[cfg(any(target_os = "macos", test))]
const VOLNAME_HASH_HEX: usize = 12;
/// Maximum recursion depth when summing container disk usage.
const MAX_WALK_DEPTH: usize = 4;

#[derive(Debug, Clone)]
pub struct HdiutilLocalCrypt {
    layout: Layout,
}

impl HdiutilLocalCrypt {
    pub fn new(layout: Layout) -> Self {
        Self { layout }
    }
}

pub(crate) fn crypt_err(msg: impl Into<String>) -> AppError {
    AppError::Encryption(EncryptionError::Container(msg.into()))
}

/// Whether `err` represents `ENOTCONN` (e.g., a crashed Linux FUSE daemon leaving a stale mount).
pub(crate) fn is_enotconn(err: &io::Error) -> bool {
    err.kind() == io::ErrorKind::NotConnected || err.raw_os_error() == Some(libc::ENOTCONN)
}

pub(crate) fn reject_symlink(path: &Path) -> Result<(), AppError> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => {
            Err(crypt_err("refusing symlink at encrypted container path"))
        }
        Ok(_) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(crypt_err(format!("cannot inspect container path: {}", e.kind()))),
    }
}

#[cfg(any(target_os = "macos", test))]
pub(crate) fn safe_volname(id: &ProfileId) -> String {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0100_0000_01b3;
    let hash = id
        .as_str()
        .bytes()
        .fold(OFFSET, |h, b| (h ^ u64::from(b)).wrapping_mul(PRIME));
    let hex = format!("{hash:016x}");
    format!("{VOLNAME_PREFIX}{}", &hex[..VOLNAME_HASH_HEX])
}

/// Sums actual on-disk allocated bytes of files inside `bundle` without following symlinks.
pub(crate) fn bundle_allocated_bytes(bundle: &Path) -> io::Result<u64> {
    fn walk(dir: &Path, depth: usize) -> io::Result<u64> {
        if depth > MAX_WALK_DEPTH {
            return Ok(0);
        }
        let mut total = 0u64;
        let entries = match fs::read_dir(dir) {
            Ok(e) => e,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(0),
            Err(e) => return Err(e),
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            if meta.file_type().is_symlink() {
                continue;
            }
            if meta.is_dir() {
                total = total.saturating_add(walk(&path, depth + 1)?);
            } else if meta.is_file() {
                total = total.saturating_add(allocated_bytes(&meta));
            }
        }
        Ok(total)
    }
    match fs::symlink_metadata(bundle) {
        Ok(meta) if !meta.file_type().is_symlink() && meta.is_dir() => walk(bundle, 0),
        Ok(_) => Ok(0),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(0),
        Err(e) => Err(e),
    }
}

#[cfg(target_os = "macos")]
impl HdiutilLocalCrypt {
    /// Where profile `id`'s container is mounted: its recorded place
    /// ([`crate::local_crypt_place`]), or the old one in its folder (a machine an
    /// older version started).
    fn mounted_at(&self, id: &ProfileId) -> Option<PathBuf> {
        crate::local_crypt_place::recorded(&self.layout, id).or_else(|| {
            let legacy = self.layout.vault_mount(id);
            self.is_mounted(id).then_some(legacy)
        })
    }
}

impl LocalCrypt for HdiutilLocalCrypt {
    fn available(&self) -> Result<(), AppError> {
        #[cfg(target_os = "macos")]
        {
            crate::local_crypt_macos::available()
        }
        #[cfg(not(target_os = "macos"))]
        {
            crate::local_crypt_linux::available()
        }
    }

    fn create(&self, id: &ProfileId, key: &DiskKey, max_size_gib: u32) -> Result<(), AppError> {
        #[cfg(target_os = "macos")]
        {
            crate::local_crypt_macos::create(&self.layout, id, key, max_size_gib)
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = max_size_gib;
            crate::local_crypt_linux::create(&self.layout, id, key)
        }
    }

    fn mount(&self, id: &ProfileId, key: &DiskKey) -> Result<PathBuf, AppError> {
        let profile_dir = self.layout.profile(id);
        crate::snapshots::undo_interrupted_restore(&profile_dir)
            .map_err(|e| crypt_err(format!("cannot recover interrupted restore: {e}")))?;
        #[cfg(target_os = "macos")]
        {
            crate::local_crypt_macos::mount(&self.layout, id, key, || self.mounted_at(id))
        }
        #[cfg(not(target_os = "macos"))]
        {
            crate::local_crypt_linux::mount(&self.layout, id, key, || self.is_mounted(id))
        }
    }

    fn detach(&self, id: &ProfileId) -> Result<(), AppError> {
        #[cfg(target_os = "macos")]
        {
            crate::local_crypt_macos::detach(&self.layout, id, || self.mounted_at(id))
        }
        #[cfg(not(target_os = "macos"))]
        {
            crate::local_crypt_linux::detach(&self.layout, id, || self.is_mounted(id))
        }
    }

    fn is_mounted(&self, id: &ProfileId) -> bool {
        #[cfg(target_os = "macos")]
        if crate::local_crypt_place::recorded(&self.layout, id).is_some() {
            return true;
        }
        let mnt = self.layout.vault_mount(id);
        let Some(parent) = mnt.parent() else {
            return false;
        };
        let Ok(parent_meta) = fs::symlink_metadata(parent) else {
            return false;
        };
        if parent_meta.file_type().is_symlink() || !parent_meta.is_dir() {
            return false;
        }
        match fs::symlink_metadata(&mnt) {
            Ok(mnt_meta) => {
                !mnt_meta.file_type().is_symlink() && mnt_meta.is_dir() && mnt_meta.dev() != parent_meta.dev()
            }
            // A crashed Linux FUSE daemon leaves a stale mountpoint returning ENOTCONN on lstat.
            Err(e) => is_enotconn(&e),
        }
    }

    fn disk_usage_bytes(&self, id: &ProfileId) -> u64 {
        bundle_allocated_bytes(&self.layout.vault_bundle(id)).unwrap_or(0)
    }

    fn has_container(&self, id: &ProfileId) -> bool {
        fs::symlink_metadata(self.layout.vault_bundle(id)).is_ok()
    }

    fn remove_container(&self, id: &ProfileId) -> Result<(), AppError> {
        let profile_dir = self.layout.profile(id);
        let bundle = self.layout.vault_bundle(id);
        reject_symlink(&profile_dir)?;
        reject_symlink(&bundle)?;
        #[cfg(not(target_os = "macos"))]
        crate::local_crypt_linux::recover_stale_mount(&self.layout, id)?;
        if self.is_mounted(id) {
            return Err(crypt_err("cannot remove mounted encrypted container"));
        }
        match fs::symlink_metadata(&bundle) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(crypt_err(format!("cannot inspect container: {}", e.kind()))),
            Ok(meta) if meta.file_type().is_symlink() => {
                Err(crypt_err("refusing symlink at encrypted container path"))
            }
            Ok(meta) if !meta.is_dir() => Err(crypt_err("encrypted container path is not a directory")),
            Ok(_) => fs::remove_dir_all(&bundle)
                .map_err(|e| crypt_err(format!("cannot remove container: {}", e.kind()))),
        }
    }
}

#[cfg(test)]
#[path = "local_crypt_tests.rs"]
mod tests;
