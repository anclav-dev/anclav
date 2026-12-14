//! Sparse-aware in-place migration of an unencrypted `disk.raw` into a mounted
//! encrypted local container (`<mnt>/data.img`).

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::Path;

use anclav_domain::ProfileId;

use crate::disks::{DISK_FILE, ENCRYPTED_DISK_FILE, MIB, PRIVATE_FILE, allocated_bytes};
use crate::layout::Layout;

type Result<T> = std::result::Result<T, anclav_app::AdapterError>;

/// Read/write chunk size for sparse-hole detection (1 MiB).
const SPARSE_CHUNK_BYTES: usize = 1 << 20;
/// Minimum extra host free space required beyond `allocated_bytes(disk.raw)` (512 MiB).
const FREE_SPACE_HEADROOM_BYTES: u64 = 512 * MIB;

pub(crate) fn reject_symlink(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => {
            Err(format!("refusing symlink at {}", path.display()).into())
        }
        Ok(_) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}

fn check_free_space_bytes(free: u64, src_allocated: u64) -> Result<()> {
    let needed = src_allocated.saturating_add(FREE_SPACE_HEADROOM_BYTES);
    if free < needed {
        return Err(format!(
            "not enough free space to encrypt disk: need at least {} MiB free, have {} MiB",
            needed.div_ceil(MIB),
            free / MIB
        )
        .into());
    }
    Ok(())
}

pub(crate) fn check_volume_free_space(dir: &Path, src_allocated: u64) -> Result<()> {
    let stats = rustix::fs::statvfs(dir).map_err(|e| io::Error::from_raw_os_error(e.raw_os_error()))?;
    let free = stats.f_frsize.saturating_mul(stats.f_bavail);
    check_free_space_bytes(free, src_allocated)
}

fn read_chunk(file: &mut File, buf: &mut [u8]) -> io::Result<usize> {
    let mut filled = 0;
    while filled < buf.len() {
        match file.read(&mut buf[filled..]) {
            Ok(0) => break,
            Ok(n) => filled += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(filled)
}

/// Sparsely copies `src` to `tmp_path` (`0o600`), syncs, verifies exact length, and
/// atomically renames `tmp_path` to `dst_path`.
pub(crate) fn sparse_copy_atomic(
    src: &mut File,
    src_len: u64,
    tmp_path: &Path,
    dst_path: &Path,
) -> Result<()> {
    let mut dst = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(PRIVATE_FILE)
        .custom_flags(libc::O_NOFOLLOW)
        .open(tmp_path)?;
    let mut buf = vec![0u8; SPARSE_CHUNK_BYTES];
    let mut offset = 0u64;
    let mut dst_pos = 0u64;
    loop {
        let n = read_chunk(src, &mut buf)?;
        if n == 0 {
            break;
        }
        let chunk = &buf[..n];
        if !chunk.iter().all(|&b| b == 0) {
            if dst_pos != offset {
                dst.seek(SeekFrom::Start(offset))?;
            }
            dst.write_all(chunk)?;
            dst_pos = offset.saturating_add(n as u64);
        }
        offset = offset.saturating_add(n as u64);
    }
    if offset != src_len {
        return Err(format!(
            "unencrypted disk size changed during copy: expected {src_len} bytes, read {offset}"
        )
        .into());
    }
    dst.set_len(src_len)?;
    dst.set_permissions(fs::Permissions::from_mode(PRIVATE_FILE))?;
    dst.sync_all()?;
    let got_len = dst.metadata()?.len();
    if got_len != src_len {
        return Err(format!("encrypted disk size mismatch: expected {src_len} bytes, got {got_len}").into());
    }
    drop(dst);
    fs::rename(tmp_path, dst_path)?;
    Ok(())
}

/// Copies `<profile_dir>/disk.raw` sparsely into `mount_dir/data.img` (`0o600`).
/// Returns `Ok(false)` if the profile has no `disk.raw` yet.
pub(crate) fn copy_to_encrypted_dir(layout: &Layout, id: &ProfileId, mount_dir: &Path) -> Result<bool> {
    let profile_dir = layout.profile(id);
    reject_symlink(&profile_dir)?;
    let src_path = profile_dir.join(DISK_FILE);
    match fs::symlink_metadata(&src_path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e.into()),
        Ok(meta) if meta.file_type().is_symlink() => {
            return Err("refusing symlink at unencrypted disk path".into());
        }
        Ok(meta) if !meta.is_file() => {
            return Err("unencrypted disk path is not a regular file".into());
        }
        Ok(_) => {}
    }

    let mut src = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(&src_path)?;
    let src_meta = src.metadata()?;
    if !src_meta.is_file() {
        return Err("unencrypted disk path is not a regular file".into());
    }
    let src_len = src_meta.len();
    check_volume_free_space(&profile_dir, allocated_bytes(&src_meta))?;

    reject_symlink(mount_dir)?;
    let mount_meta = fs::symlink_metadata(mount_dir)?;
    if !mount_meta.is_dir() {
        return Err("encrypted container mountpoint is not a directory".into());
    }

    let tmp_path = mount_dir.join(format!(".{ENCRYPTED_DISK_FILE}.copying"));
    let dst_path = mount_dir.join(ENCRYPTED_DISK_FILE);
    reject_symlink(&tmp_path)?;
    reject_symlink(&dst_path)?;

    if let Err(err) = sparse_copy_atomic(&mut src, src_len, &tmp_path, &dst_path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }
    Ok(true)
}

/// Removes `<profile_dir>/disk.raw` after encryption commits (ignoring `NotFound`,
/// rejecting symlinks).
pub(crate) fn remove_unencrypted_disk(layout: &Layout, id: &ProfileId) -> Result<()> {
    let profile_dir = layout.profile(id);
    reject_symlink(&profile_dir)?;
    let path = profile_dir.join(DISK_FILE);
    match fs::symlink_metadata(&path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
        Ok(meta) if meta.file_type().is_symlink() => Err("refusing symlink at unencrypted disk path".into()),
        Ok(meta) if !meta.is_file() => Err("unencrypted disk path is not a regular file".into()),
        Ok(_) => {
            fs::remove_file(&path)?;
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anclav_app::MachineDisks;

    use crate::disks::FsDisks;

    #[test]
    fn sparse_copy_preserves_exact_bytes_holes_mode_and_cleans_temp_file() {
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        let id = ProfileId::try_from("sparse-prof").unwrap();
        let profile_dir = layout.profile(&id);
        fs::create_dir_all(&profile_dir).unwrap();
        let mnt = dir.path().join("mnt");
        fs::create_dir_all(&mnt).unwrap();

        // Build a 64 MiB sparse disk with non-zero blocks at 0, 33 MiB, and 34 MiB + 4096,
        // leaving a >32 MiB middle hole and trailing zeroes so APFS keeps true sparse holes.
        let src_path = profile_dir.join(DISK_FILE);
        let total_len = 64 * MIB;
        {
            let mut f = File::create(&src_path).unwrap();
            f.write_all(b"HEADER-BLOCK-DATA").unwrap();
            f.seek(SeekFrom::Start(33 * MIB + 123)).unwrap();
            f.write_all(&[0xAB; 8192]).unwrap();
            f.seek(SeekFrom::Start(34 * MIB + 4096)).unwrap();
            f.write_all(b"TAIL-MARKER-99").unwrap();
            f.set_len(total_len).unwrap();
        }

        let disks = FsDisks::new(layout.clone());
        let copied = disks.copy_to_encrypted_dir(&id, &mnt).unwrap();
        assert!(copied);

        let dst_path = mnt.join(ENCRYPTED_DISK_FILE);
        assert!(dst_path.is_file());
        assert!(!mnt.join(format!(".{ENCRYPTED_DISK_FILE}.copying")).exists());

        let dst_meta = fs::symlink_metadata(&dst_path).unwrap();
        assert_eq!(dst_meta.len(), total_len);
        assert_eq!(dst_meta.permissions().mode() & 0o777, PRIVATE_FILE);
        assert!(
            allocated_bytes(&dst_meta) < total_len / 4,
            "sparse holes must not be materialized (allocated {} vs len {total_len})",
            allocated_bytes(&dst_meta)
        );
        assert_eq!(fs::read(&dst_path).unwrap(), fs::read(&src_path).unwrap());

        // `remove_unencrypted_disk` deletes disk.raw and is idempotent when already gone.
        disks.remove_unencrypted_disk(&id).unwrap();
        assert!(!src_path.exists());
        disks.remove_unencrypted_disk(&id).unwrap();
    }

    #[test]
    fn copy_returns_false_when_no_unencrypted_disk_exists() {
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        let id = ProfileId::try_from("unbooted").unwrap();
        fs::create_dir_all(layout.profile(&id)).unwrap();
        let mnt = dir.path().join("mnt");
        fs::create_dir_all(&mnt).unwrap();

        let disks = FsDisks::new(layout);
        assert!(!disks.copy_to_encrypted_dir(&id, &mnt).unwrap());
        assert!(!mnt.join(ENCRYPTED_DISK_FILE).exists());
    }

    #[test]
    fn symlink_disk_is_rejected_by_copy_and_remove() {
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        let id = ProfileId::try_from("symdisk").unwrap();
        let profile_dir = layout.profile(&id);
        fs::create_dir_all(&profile_dir).unwrap();
        let mnt = dir.path().join("mnt");
        fs::create_dir_all(&mnt).unwrap();

        let target = dir.path().join("secret.raw");
        fs::write(&target, b"do-not-read-or-delete").unwrap();
        std::os::unix::fs::symlink(&target, profile_dir.join(DISK_FILE)).unwrap();

        let disks = FsDisks::new(layout);
        assert!(disks.copy_to_encrypted_dir(&id, &mnt).is_err());
        assert!(disks.remove_unencrypted_disk(&id).is_err());
        assert!(target.exists(), "symlink target must never be removed");
    }

    #[test]
    fn free_space_check_enforces_allocated_plus_headroom() {
        let alloc = 2 * 1024 * MIB;
        assert!(check_free_space_bytes(alloc + FREE_SPACE_HEADROOM_BYTES, alloc).is_ok());
        assert!(check_free_space_bytes(alloc + FREE_SPACE_HEADROOM_BYTES - 1, alloc).is_err());
    }
}
