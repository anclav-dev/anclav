//! Per-profile disks: a copy of the image's raw disk, grown (sparse) to the profile's size.
//! A raw disk is any whole number of 512-byte sectors; the profile's size is a
//! whole number of MiB, so the file is always sector-aligned (the guest grows its
//! partition and filesystem to the end of whatever it is given).

use std::fs::{self, OpenOptions};
use std::io;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};

use anclav_app::{BaseImage, FontDisk, MachineDisks};
use anclav_domain::{FontSystem, ProfileId};

use crate::layout::Layout;

type Result<T> = std::result::Result<T, anclav_app::AdapterError>;

pub(crate) const DISK_FILE: &str = "disk.raw";
pub(crate) const ENCRYPTED_DISK_FILE: &str = "data.img";
pub(crate) const MIB: u64 = 1 << 20;
/// Leave room for other host writes during disk migration and bundle import.
pub(crate) const FREE_SPACE_HEADROOM_BYTES: u64 = 512 * MIB;
pub(crate) const PRIVATE_FILE: u32 = 0o600;
/// `st_blocks` counts in these.
const BLOCK: u64 = 512;

/// What a file really takes on the disk (clones' shared blocks included), not
/// its nominal size.
pub(crate) fn allocated_bytes(file: &fs::Metadata) -> u64 {
    file.blocks() * BLOCK
}

#[derive(Debug, Clone)]
pub struct FsDisks {
    layout: Layout,
}

impl FsDisks {
    pub fn new(layout: Layout) -> Self {
        Self { layout }
    }
}

/// Ensures `dir/<file_name>` exists (copied from `image.rootfs` with mode `0o600`)
/// and is grown to `size_mib` without shrinking.
fn ensure_disk_file(
    dir: &Path,
    file_name: &str,
    image: &BaseImage,
    size_mib: u32,
    exclude_backup: bool,
) -> Result<PathBuf> {
    let path = dir.join(file_name);
    if !path.exists() {
        // std::fs::copy clones on APFS when on the same volume, or copies cleanly across volumes.
        let tmp = dir.join(format!(".{file_name}.copying"));
        fs::copy(&image.rootfs, &tmp)?;
        // The image is world-readable; a profile's disk is the person's alone.
        fs::set_permissions(&tmp, fs::Permissions::from_mode(PRIVATE_FILE))?;
        fs::rename(&tmp, &path)?;
        if exclude_backup {
            // Best effort: a disk that does get backed up is still the person's alone.
            let _ = crate::backup::exclude(&path);
        }
    }
    let want = u64::from(size_mib) * MIB;
    let file = OpenOptions::new().write(true).open(&path)?;
    let have = file.metadata()?.len();
    if want < have {
        return Err(format!(
            "the disk is {} MiB and cannot shrink to {size_mib} MiB",
            have / MIB
        )
        .into());
    }
    if want > have {
        file.set_len(want)?;
    }
    Ok(path)
}

fn read_root_fs_uuid(path: &Path) -> Result<Option<String>> {
    match fs::File::open(path) {
        Ok(mut disk) => Ok(crate::rootfs::root_fs_uuid(&mut disk)?),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

impl MachineDisks for FsDisks {
    fn ensure(&self, id: &ProfileId, image: &BaseImage, size_mib: u32) -> Result<PathBuf> {
        let dir = self.layout.profile(id);
        crate::json::private_dir(&dir)?;
        // A restore cut short left the disk aside: it goes back, never a fresh one.
        crate::snapshots::undo_interrupted_restore(&dir)?;
        ensure_disk_file(&dir, DISK_FILE, image, size_mib, true)
    }

    fn ensure_in(&self, mount_dir: &Path, image: &BaseImage, size_mib: u32) -> Result<PathBuf> {
        ensure_disk_file(mount_dir, ENCRYPTED_DISK_FILE, image, size_mib, false)
    }

    fn copy_to_encrypted_dir(&self, id: &ProfileId, mount_dir: &Path) -> Result<bool> {
        crate::disks_migrate::copy_to_encrypted_dir(&self.layout, id, mount_dir)
    }

    fn remove_unencrypted_disk(&self, id: &ProfileId) -> Result<()> {
        crate::disks_migrate::remove_unencrypted_disk(&self.layout, id)
    }

    fn clone_disk(&self, src: &ProfileId, dst: &ProfileId) -> Result<bool> {
        crate::disks_clone::clone_unencrypted_disk(&self.layout, src, dst)
    }

    fn copy_encrypted_disk(
        &self,
        src_mount_dir: &Path,
        dst_id: &ProfileId,
        dst_mount_dir: &Path,
    ) -> Result<bool> {
        crate::disks_clone::copy_encrypted_disk(&self.layout, src_mount_dir, dst_id, dst_mount_dir)
    }

    fn root_fs_uuid(&self, id: &ProfileId) -> Result<Option<String>> {
        read_root_fs_uuid(&self.layout.profile(id).join(DISK_FILE))
    }

    fn root_fs_uuid_at(&self, disk: &Path) -> Result<Option<String>> {
        read_root_fs_uuid(disk)
    }

    fn used_bytes(&self, id: &ProfileId) -> Result<Option<u64>> {
        let bundle = self.layout.vault_bundle(id);
        if let Ok(meta) = fs::symlink_metadata(&bundle)
            && !meta.file_type().is_symlink()
            && meta.is_dir()
        {
            let bytes = crate::local_crypt::bundle_allocated_bytes(&bundle)?;
            return Ok((bytes > 0).then_some(bytes));
        }
        match fs::metadata(self.layout.profile(id).join(DISK_FILE)) {
            Ok(m) => Ok(Some(allocated_bytes(&m))),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    fn delete(&self, id: &ProfileId) -> Result<()> {
        match fs::remove_file(self.layout.profile(id).join(DISK_FILE)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
        let bundle = self.layout.vault_bundle(id);
        match fs::symlink_metadata(&bundle) {
            Ok(meta) if !meta.file_type().is_symlink() && meta.is_dir() => {
                fs::remove_dir_all(&bundle)?;
            }
            Ok(_) | Err(_) => {}
        }
        Ok(())
    }

    fn fonts(&self, system: FontSystem) -> Result<Option<FontDisk>> {
        crate::font_disks::fonts(&self.layout, system)
    }

    fn take_fonts(
        &self,
        system: FontSystem,
        from: &[PathBuf],
        keep: &dyn Fn(&str) -> bool,
    ) -> Result<Option<FontDisk>> {
        crate::font_disks::take(&self.layout, system, from, keep)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disk_is_copied_once_grown_and_never_shrunk() {
        let home = tempfile::tempdir().unwrap();
        let rootfs = home.path().join("rootfs.raw");
        fs::write(&rootfs, b"base").unwrap();
        let image = BaseImage {
            id: "i".into(),
            rootfs,
            kernel: PathBuf::new(),
            initrd: PathBuf::new(),
            kernel_release: String::new(),
            base_fs_uuid: String::new(),
            system_layer: None,
            browser_layer: None,
            guest_protocol: None,
        };
        let disks = FsDisks::new(Layout::new(home.path()));
        let id = ProfileId::try_from("work").unwrap();
        let p = disks.ensure(&id, &image, 1024).unwrap();
        assert_eq!(fs::metadata(&p).unwrap().len(), 1024 * MIB);
        fs::write(home.path().join("rootfs.raw"), b"changed").unwrap();
        // To the MiB: an odd size is its own, a MiB less is a shrink.
        disks.ensure(&id, &image, 1537).unwrap();
        assert_eq!(fs::metadata(&p).unwrap().len(), 1537 * MIB);
        assert_eq!(fs::metadata(&p).unwrap().len() % 512, 0, "whole sectors");
        disks.ensure(&id, &image, 1537).unwrap();
        assert!(disks.ensure(&id, &image, 1536).is_err());
        // Grown sparse: it takes far less than its nominal size.
        let used = disks.used_bytes(&id).unwrap().unwrap();
        assert!(used < 1537 * MIB, "{used}");
        disks.delete(&id).unwrap();
        assert!(!p.exists());
        assert_eq!(disks.used_bytes(&id).unwrap(), None);
    }
}
