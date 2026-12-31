//! Disk cloning for local profiles:
//! - Unencrypted local profiles: hardened APFS `CoW` / `O_NOFOLLOW` copy (`disk.raw`, `0o600`,
//!   `sync_all`, Time Machine excluded).
//! - Encrypted local profiles: sparse-aware copy of `<src_mnt>/data.img` into a brand-new
//!   encrypted container's `<dst_mnt>/data.img` (`0o600`) so source and clone never share
//!   an AES-256 volume key.

use std::fs::{self, OpenOptions};
use std::io;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use anclav_domain::ProfileId;

use crate::bundle::PENDING_USER_DATA_FILE;
use crate::disks::{DISK_FILE, ENCRYPTED_DISK_FILE, allocated_bytes};
use crate::disks_migrate::{check_volume_free_space, reject_symlink, sparse_copy_atomic};
use crate::layout::Layout;

type Result<T> = std::result::Result<T, anclav_app::AdapterError>;

/// Copies `file_name` atomically from `src_dir` to `dst_dir` (`0o600`, `O_NOFOLLOW`,
/// `sync_all`, Time Machine excluded). Returns `Ok(false)` when absent in `src_dir`.
fn copy_profile_file(src_dir: &Path, dst_dir: &Path, file_name: &str) -> Result<bool> {
    let src_path = src_dir.join(file_name);
    match fs::symlink_metadata(&src_path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e.into()),
        Ok(meta) if meta.file_type().is_symlink() => {
            return Err(format!("refusing symlink at source {file_name} path").into());
        }
        Ok(meta) if !meta.is_file() => {
            return Err(format!("source {file_name} path is not a regular file").into());
        }
        Ok(_) => {}
    }

    crate::json::private_dir(dst_dir)?;
    let tmp_path = dst_dir.join(format!(".{file_name}.copying"));
    let dst_path = dst_dir.join(file_name);
    reject_symlink(&tmp_path)?;
    reject_symlink(&dst_path)?;
    if let Ok(meta) = fs::symlink_metadata(&tmp_path)
        && meta.is_file()
    {
        fs::remove_file(&tmp_path)?;
    }

    let copied: Result<()> = (|| {
        crate::snapshots::cow_clone_file(&src_path, &tmp_path)?;
        fs::rename(&tmp_path, &dst_path)?;
        let _ = crate::snapshots::sync_path(dst_dir);
        let _ = crate::backup::exclude(&dst_path);
        Ok(())
    })();
    if let Err(err) = copied {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }
    Ok(true)
}

/// Clones `<src>/disk.raw` and any unapplied `<src>/pending-data.tar.gz` to `<dst>/`
/// (`0o600`, APFS `CoW` when on the same volume, Time Machine excluded).
/// Returns `Ok(false)` when `src` has neither `disk.raw` nor `pending-data.tar.gz`.
pub(crate) fn clone_unencrypted_disk(layout: &Layout, src: &ProfileId, dst: &ProfileId) -> Result<bool> {
    let src_dir = layout.profile(src);
    let dst_dir = layout.profile(dst);
    reject_symlink(&src_dir)?;
    reject_symlink(&dst_dir)?;
    crate::snapshots::undo_interrupted_restore(&src_dir)?;

    let copied_disk = copy_profile_file(&src_dir, &dst_dir, DISK_FILE)?;
    let copied_pending = copy_profile_file(&src_dir, &dst_dir, PENDING_USER_DATA_FILE)?;
    Ok(copied_disk || copied_pending)
}

/// Sparsely copies `<src_mount_dir>/data.img` into `<dst_mount_dir>/data.img` (`0o600`),
/// verifying free space on the host volume of `dst_id`.
/// Returns `Ok(false)` when the source encrypted profile has no `data.img` yet.
pub(crate) fn copy_encrypted_disk(
    layout: &Layout,
    src_mount_dir: &Path,
    dst_id: &ProfileId,
    dst_mount_dir: &Path,
) -> Result<bool> {
    reject_symlink(src_mount_dir)?;
    reject_symlink(dst_mount_dir)?;
    let dst_profile_dir = layout.profile(dst_id);
    reject_symlink(&dst_profile_dir)?;

    let src_path = src_mount_dir.join(ENCRYPTED_DISK_FILE);
    match fs::symlink_metadata(&src_path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e.into()),
        Ok(meta) if meta.file_type().is_symlink() => {
            return Err("refusing symlink at source encrypted disk path".into());
        }
        Ok(meta) if !meta.is_file() => {
            return Err("source encrypted disk path is not a regular file".into());
        }
        Ok(_) => {}
    }

    let mut src = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(&src_path)?;
    let src_meta = src.metadata()?;
    if !src_meta.is_file() {
        return Err("source encrypted disk path is not a regular file".into());
    }
    let src_len = src_meta.len();
    check_volume_free_space(&dst_profile_dir, allocated_bytes(&src_meta))?;

    let dst_mount_meta = fs::symlink_metadata(dst_mount_dir)?;
    if !dst_mount_meta.is_dir() {
        return Err("destination encrypted container mountpoint is not a directory".into());
    }

    let tmp_path = dst_mount_dir.join(format!(".{ENCRYPTED_DISK_FILE}.copying"));
    let dst_path = dst_mount_dir.join(ENCRYPTED_DISK_FILE);
    reject_symlink(&tmp_path)?;
    reject_symlink(&dst_path)?;

    if let Err(err) = sparse_copy_atomic(&mut src, src_len, &tmp_path, &dst_path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use std::fs::File;
    use std::io::{Seek, SeekFrom, Write};
    use std::os::unix::fs::PermissionsExt;

    use anclav_app::MachineDisks;

    use super::*;
    use crate::disks::{FsDisks, MIB, PRIVATE_FILE};

    #[test]
    fn clone_unencrypted_disk_copies_bytes_sets_0600_and_handles_missing_source() {
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        let src = ProfileId::try_from("src-prof").unwrap();
        let dst = ProfileId::try_from("dst-prof").unwrap();
        fs::create_dir_all(layout.profile(&src)).unwrap();
        fs::create_dir_all(layout.profile(&dst)).unwrap();

        let disks = FsDisks::new(layout.clone());
        // Unbooted source has no disk.raw yet -> returns Ok(false).
        assert!(!disks.clone_disk(&src, &dst).unwrap());
        assert!(!layout.profile(&dst).join(DISK_FILE).exists());

        let src_disk = layout.profile(&src).join(DISK_FILE);
        fs::write(&src_disk, b"original-disk-contents").unwrap();
        fs::set_permissions(&src_disk, fs::Permissions::from_mode(0o644)).unwrap();

        assert!(disks.clone_disk(&src, &dst).unwrap());
        let dst_disk = layout.profile(&dst).join(DISK_FILE);
        assert_eq!(fs::read(&dst_disk).unwrap(), b"original-disk-contents");
        assert_eq!(
            fs::symlink_metadata(&dst_disk).unwrap().permissions().mode() & 0o777,
            PRIVATE_FILE
        );
        assert!(
            !layout
                .profile(&dst)
                .join(format!(".{DISK_FILE}.copying"))
                .exists()
        );

        // Writing to clone never mutates source.
        fs::write(&dst_disk, b"mutated-clone").unwrap();
        assert_eq!(fs::read(&src_disk).unwrap(), b"original-disk-contents");
    }

    #[test]
    fn clone_unencrypted_disk_rejects_symlink_source() {
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        let src = ProfileId::try_from("sym-src").unwrap();
        let dst = ProfileId::try_from("sym-dst").unwrap();
        fs::create_dir_all(layout.profile(&src)).unwrap();
        fs::create_dir_all(layout.profile(&dst)).unwrap();

        let secret = dir.path().join("outside.raw");
        fs::write(&secret, b"do-not-copy").unwrap();
        std::os::unix::fs::symlink(&secret, layout.profile(&src).join(DISK_FILE)).unwrap();

        let disks = FsDisks::new(layout.clone());
        assert!(disks.clone_disk(&src, &dst).is_err());
        assert!(!layout.profile(&dst).join(DISK_FILE).exists());
    }

    #[test]
    fn copy_encrypted_disk_preserves_bytes_sparse_holes_and_mode() {
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        let dst = ProfileId::try_from("enc-clone").unwrap();
        fs::create_dir_all(layout.profile(&dst)).unwrap();
        let src_mnt = dir.path().join("src-mnt");
        let dst_mnt = dir.path().join("dst-mnt");
        fs::create_dir_all(&src_mnt).unwrap();
        fs::create_dir_all(&dst_mnt).unwrap();

        let disks = FsDisks::new(layout);
        // Missing source data.img -> Ok(false).
        assert!(!disks.copy_encrypted_disk(&src_mnt, &dst, &dst_mnt).unwrap());

        let src_img = src_mnt.join(ENCRYPTED_DISK_FILE);
        let total = 32 * MIB;
        {
            let mut f = File::create(&src_img).unwrap();
            f.write_all(b"ENC-HEAD").unwrap();
            f.seek(SeekFrom::Start(16 * MIB)).unwrap();
            f.write_all(b"ENC-MID").unwrap();
            f.set_len(total).unwrap();
        }

        assert!(disks.copy_encrypted_disk(&src_mnt, &dst, &dst_mnt).unwrap());
        let dst_img = dst_mnt.join(ENCRYPTED_DISK_FILE);
        let meta = fs::symlink_metadata(&dst_img).unwrap();
        assert_eq!(meta.len(), total);
        assert_eq!(meta.permissions().mode() & 0o777, PRIVATE_FILE);
        assert_eq!(fs::read(&dst_img).unwrap(), fs::read(&src_img).unwrap());
    }

    #[test]
    fn clone_unencrypted_disk_copies_pending_user_data_with_0600_and_recovers_interrupted_restore() {
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        let src = ProfileId::try_from("v3-import").unwrap();
        let dst = ProfileId::try_from("v3-clone").unwrap();
        fs::create_dir_all(layout.profile(&src)).unwrap();
        fs::create_dir_all(layout.profile(&dst)).unwrap();

        let src_pending = layout.profile(&src).join(PENDING_USER_DATA_FILE);
        fs::write(&src_pending, b"pending-home-tar-gz").unwrap();
        fs::set_permissions(&src_pending, fs::Permissions::from_mode(0o644)).unwrap();

        let disks = FsDisks::new(layout.clone());
        assert!(disks.clone_disk(&src, &dst).unwrap());
        let dst_pending = layout.profile(&dst).join(PENDING_USER_DATA_FILE);
        assert_eq!(fs::read(&dst_pending).unwrap(), b"pending-home-tar-gz");
        assert_eq!(
            fs::symlink_metadata(&dst_pending).unwrap().permissions().mode() & 0o777,
            PRIVATE_FILE
        );
        assert!(!layout.profile(&dst).join(DISK_FILE).exists());

        // Symlinked pending-data.tar.gz must be rejected.
        let bad_src = ProfileId::try_from("v3-sym").unwrap();
        let bad_dst = ProfileId::try_from("v3-sym-dst").unwrap();
        fs::create_dir_all(layout.profile(&bad_src)).unwrap();
        std::os::unix::fs::symlink(&src_pending, layout.profile(&bad_src).join(PENDING_USER_DATA_FILE))
            .unwrap();
        assert!(disks.clone_disk(&bad_src, &bad_dst).is_err());

        // Interrupted restore backup on source is recovered before cloning.
        let rec_src = ProfileId::try_from("rec-src").unwrap();
        let rec_dst = ProfileId::try_from("rec-dst").unwrap();
        fs::create_dir_all(layout.profile(&rec_src)).unwrap();
        fs::write(layout.profile(&rec_src).join(".pre-restore-backup-1"), b"recovered-disk").unwrap();
        assert!(disks.clone_disk(&rec_src, &rec_dst).unwrap());
        assert_eq!(fs::read(layout.profile(&rec_src).join(DISK_FILE)).unwrap(), b"recovered-disk");
        assert_eq!(fs::read(layout.profile(&rec_dst).join(DISK_FILE)).unwrap(), b"recovered-disk");
    }
}
