//! Storage, key, diff, disk, and guest shell port traits re-exported by [`crate::ports`].

use std::path::{Path, PathBuf};

use anclav_domain::{FontSystem, Profile, ProfileId, ProfileSecrets, VaultId};

use crate::image_ports::BaseImage;
use crate::ports::PortResult;
use crate::ports_fonts::FontDisk;

/// Where a profile's secrets (its exit's password or keys, its providers' API keys)
/// are kept, apart from the profile: in the system's secret store, not in a file.
/// Items are named by the profile's [`VaultId`], never by its id, so two data
/// directories with a profile of the same name never share one.
pub trait SecretVault {
    /// The secrets kept under `key`; empty when there are none.
    fn get(&self, key: &VaultId) -> PortResult<ProfileSecrets>;
    /// Keeps `secrets` in place of what was kept; empty secrets remove it.
    fn set(&self, key: &VaultId, secrets: &ProfileSecrets) -> PortResult<()>;
    /// Every key this data directory keeps secrets under.
    fn keys(&self) -> PortResult<Vec<VaultId>>;
}

/// Shows how a file on this computer differs from a text (the machine's version
/// of it).
pub trait TextDiff {
    /// The unified diff of the file at `here` (none yet: empty) against `text`,
    /// both labelled with `path`; empty when they are the same.
    fn unified(&self, here: &Path, path: &str, text: &str) -> PortResult<String>;
}

pub trait MachineDisks {
    /// Makes the disk from the image if it does not exist, and grows it to `size_mib`.
    fn ensure(&self, id: &ProfileId, image: &BaseImage, size_mib: u32) -> PortResult<PathBuf>;
    /// Makes or grows the disk inside a mounted encrypted container directory (`<mnt>/data.img`).
    fn ensure_in(&self, mount_dir: &Path, image: &BaseImage, size_mib: u32) -> PortResult<PathBuf> {
        let _ = (mount_dir, image, size_mib);
        Err("encrypted local disks are not supported by this disk store".into())
    }
    /// Sparsely copies an existing unencrypted local disk (`disk.raw`) into `mount_dir/data.img`
    /// with mode `0o600`. Returns `Ok(true)` if `disk.raw` existed and was copied, or `Ok(false)`
    /// if the profile has no `disk.raw` yet.
    fn copy_to_encrypted_dir(&self, id: &ProfileId, mount_dir: &Path) -> PortResult<bool> {
        let _ = (id, mount_dir);
        Err("encrypted disk migration is not supported by this disk store".into())
    }
    /// Removes an unencrypted local disk (`disk.raw`) after encryption commits (ignoring
    /// `NotFound` and rejecting symlinks).
    fn remove_unencrypted_disk(&self, id: &ProfileId) -> PortResult<()> {
        let _ = id;
        Ok(())
    }
    /// Clones an unencrypted local disk (`src/disk.raw` → `dst/disk.raw`, `0o600`,
    /// APFS `CoW` when on the same volume, Time Machine excluded). Returns `Ok(true)` if
    /// `src` had a disk to clone, or `Ok(false)` if `src` has not been booted yet.
    fn clone_disk(&self, src: &ProfileId, dst: &ProfileId) -> PortResult<bool> {
        let _ = (src, dst);
        Err("local disk cloning is not supported by this disk store".into())
    }
    /// Sparsely copies `src_mount_dir/data.img` into `dst_mount_dir/data.img` (`0o600`)
    /// for cloning an encrypted local profile into a fresh container with an independent key.
    /// Returns `Ok(true)` if `data.img` existed and was copied, or `Ok(false)` if absent.
    fn copy_encrypted_disk(
        &self,
        src_mount_dir: &Path,
        dst_id: &ProfileId,
        dst_mount_dir: &Path,
    ) -> PortResult<bool> {
        let _ = (src_mount_dir, dst_id, dst_mount_dir);
        Err("encrypted disk cloning is not supported by this disk store".into())
    }
    /// The UUID of the root filesystem as it is on the disk now; `None` if unreadable.
    fn root_fs_uuid(&self, id: &ProfileId) -> PortResult<Option<String>>;
    /// The UUID of the root filesystem on a specific disk file (such as `<mnt>/data.img`).
    fn root_fs_uuid_at(&self, disk: &Path) -> PortResult<Option<String>> {
        let _ = disk;
        Ok(None)
    }
    /// What the disk really takes on this computer (its allocated size, not
    /// its nominal one); `None` before it was made.
    fn used_bytes(&self, id: &ProfileId) -> PortResult<Option<u64>>;
    fn delete(&self, id: &ProfileId) -> PortResult<()>;
    /// The font disk of `system`; `None` before its fonts were taken.
    fn fonts(&self, system: FontSystem) -> PortResult<Option<FontDisk>>;
    /// Makes the font disk of `system` of the font files in `from` (searched
    /// through) that hold a family `keep` takes, in place of the one before;
    /// `None`, and nothing changed, when no file does.
    fn take_fonts(
        &self,
        system: FontSystem,
        from: &[PathBuf],
        keep: &dyn Fn(&str) -> bool,
    ) -> PortResult<Option<FontDisk>>;
}

pub trait SshKeys {
    /// The profile's public key, made on first use.
    fn ensure(&self, id: &ProfileId) -> PortResult<String>;
    fn private_key(&self, id: &ProfileId) -> PathBuf;
    fn delete(&self, id: &ProfileId) -> PortResult<()>;
    /// The machine applied identifiers anew, and with a new machine-id come new
    /// host keys: what was recorded of the old ones is dropped, so the next login
    /// records the new ones rather than warn of an attack.
    fn forget_host_keys(&self, id: &ProfileId) -> PortResult<()>;
}

/// Runs a script inside a running machine (over its ssh, as the profile's user).
pub trait GuestShell {
    /// Runs `script` with bash in the profile's machine; returns its standard output.
    fn run_script(&self, profile: &Profile, script: &str) -> PortResult<String>;
}
