//! Low-level APFS copy-on-write cloning, symlink verification, permission tightening, and
//! crash-safe atomic swap helpers for local disk snapshots.

use std::fs::{self, DirBuilder, OpenOptions};
use std::io;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::Path;
#[cfg(any(target_os = "macos", target_os = "linux"))]
use std::process::{Command, Stdio};

use anclav_app::AdapterError;
use anclav_domain::{SnapshotError, SnapshotMeta};

use crate::backup;
use crate::json::{self, PRIVATE_DIR, PRIVATE_FILE};

pub(crate) type Result<T> = std::result::Result<T, AdapterError>;

/// Trusted absolute `cp` path (never resolved via `PATH`).
#[cfg(target_os = "macos")]
#[allow(clippy::unnecessary_wraps, reason = "matches Linux signature")]
fn cp_bin() -> Option<&'static Path> {
    Some(Path::new("/bin/cp"))
}

#[cfg(target_os = "linux")]
fn cp_bin() -> Option<&'static Path> {
    ["/usr/bin/cp", "/bin/cp"]
        .into_iter()
        .map(Path::new)
        .find(|p| p.is_file())
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn try_reflink_cp(src: &Path, dst: &Path, recursive: bool) -> bool {
    let Some(cp) = cp_bin() else {
        return false;
    };
    #[cfg(target_os = "macos")]
    let args: &[&str] = if recursive {
        &["-cPR", "--"]
    } else {
        &["-cP", "--"]
    };
    #[cfg(target_os = "linux")]
    let args: &[&str] = if recursive {
        &[
            "--reflink=auto",
            "--sparse=always",
            "--no-dereference",
            "-R",
            "--",
        ]
    } else {
        &["--reflink=auto", "--sparse=always", "--no-dereference", "--"]
    };
    Command::new(cp)
        .env_clear()
        .args(args)
        .arg(src)
        .arg(dst)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}
/// Maximum recursion depth when validating/copying a sparsebundle directory tree.
const MAX_BUNDLE_DEPTH: usize = 6;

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

pub(crate) fn ensure_absent(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
        Ok(_) => Err(format!("destination path already exists: {}", path.display()).into()),
    }
}

pub(crate) fn ensure_private_dir(dir: &Path) -> Result<()> {
    reject_symlink(dir)?;
    json::private_dir(dir)?;
    let meta = fs::symlink_metadata(dir)?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err(format!("{} is not a regular directory", dir.display()).into());
    }
    fs::set_permissions(dir, fs::Permissions::from_mode(PRIVATE_DIR))?;
    Ok(())
}

pub(crate) fn remove_path_best_effort(path: &Path) {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return;
    };
    if meta.file_type().is_symlink() {
        return;
    }
    if meta.is_dir() {
        let _ = fs::remove_dir_all(path);
    } else {
        let _ = fs::remove_file(path);
    }
}

/// Rejects any symlink or non-regular/non-directory entry inside `dir`.
fn verify_clean_bundle_tree(dir: &Path, depth: usize) -> Result<()> {
    if depth > MAX_BUNDLE_DEPTH {
        return Err("encrypted container directory exceeds maximum depth".into());
    }
    let meta = fs::symlink_metadata(dir)?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err(format!("refusing non-directory container entry {}", dir.display()).into());
    }
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let entry_meta = fs::symlink_metadata(&path)?;
        if entry_meta.file_type().is_symlink() {
            return Err(format!("refusing symlink inside container: {}", path.display()).into());
        }
        if entry_meta.is_dir() {
            verify_clean_bundle_tree(&path, depth + 1)?;
        } else if !entry_meta.is_file() {
            return Err(format!("refusing special file inside container: {}", path.display()).into());
        }
    }
    Ok(())
}

/// Applies `0o700` to directories and `0o600` to regular files recursively (refusing symlinks).
fn tighten_tree_permissions(root: &Path, depth: usize) -> Result<()> {
    if depth > MAX_BUNDLE_DEPTH {
        return Ok(());
    }
    let meta = fs::symlink_metadata(root)?;
    if meta.file_type().is_symlink() {
        return Err(format!("refusing symlink at {}", root.display()).into());
    }
    if meta.is_dir() {
        fs::set_permissions(root, fs::Permissions::from_mode(PRIVATE_DIR))?;
        for entry in fs::read_dir(root)? {
            let entry = entry?;
            tighten_tree_permissions(&entry.path(), depth + 1)?;
        }
    } else if meta.is_file() {
        fs::set_permissions(root, fs::Permissions::from_mode(PRIVATE_FILE))?;
    }
    Ok(())
}

/// Syncs a regular file or directory descriptor to durable storage.
pub(crate) fn sync_path(path: &Path) -> io::Result<()> {
    let f = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)?;
    f.sync_all()
}

/// The backup must survive the swap and remain accessible as a normal snapshot.
pub(super) fn verify_backup(root: &Path, live: &Path, saved: &SnapshotMeta) -> Result<()> {
    let dir = root.join(saved.id.as_str());
    if super::read_snapshot_meta(&dir, &saved.id)?.as_ref() != Some(saved) {
        return Err("cannot verify the backup snapshot".into());
    }
    if !saved.encrypted {
        let len = fs::symlink_metadata(dir.join(super::DISK_FILE))?.len();
        if saved.logical_bytes != Some(len) || fs::symlink_metadata(live)?.len() != len {
            return Err("disk size changed since the backup".into());
        }
    }
    sync_path(&dir)?;
    sync_path(root)?;
    Ok(())
}

/// Old snapshots recorded only allocated space. A shorter image could be
/// truncated or predate a disk expansion. Require a backup before replacing a larger disk.
pub(super) fn legacy_disk_len(snapshot: &Path, live: &Path, backup: Option<&SnapshotMeta>) -> Result<u64> {
    let len = fs::symlink_metadata(snapshot)?.len();
    if len == 0 {
        return Err("snapshot disk is empty".into());
    }
    match fs::symlink_metadata(live) {
        Ok(meta) if len < meta.len() => {
            backup.ok_or(SnapshotError::BackupRequired)?;
            Ok(len)
        }
        Ok(_) => Ok(len),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(len),
        Err(e) => Err(e.into()),
    }
}

/// Validate the copy before publishing a snapshot or replacing the live disk.
pub(super) fn clone_raw_disk(src: &Path, dst: &Path, expected: u64) -> Result<fs::Metadata> {
    if expected == 0 || fs::symlink_metadata(src)?.len() != expected {
        return Err("snapshot disk is empty or differs from its recorded size".into());
    }
    cow_clone_file(src, dst)?;
    let copied = fs::symlink_metadata(dst)?;
    if !copied.is_file() || copied.len() != expected || fs::symlink_metadata(src)?.len() != expected {
        return Err("disk size changed while copying the snapshot".into());
    }
    Ok(copied)
}

/// Clones a regular disk file with copy-on-write reflinks / sparse preservation
/// (`/bin/cp -cP` on macOS APFS, `cp --reflink=auto --sparse=always` on Linux
/// so Btrfs/XFS gets instant reflinks and ext4 preserves sparse holes), falling
/// back to `O_NOFOLLOW` `io::copy`, then sets `0o600` and syncs.
pub(crate) fn cow_clone_file(src: &Path, dst: &Path) -> Result<()> {
    reject_symlink(src)?;
    ensure_absent(dst)?;
    let src_meta = fs::symlink_metadata(src)?;
    if src_meta.file_type().is_symlink() || !src_meta.is_file() {
        return Err(format!("snapshot source {} is not a regular file", src.display()).into());
    }
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    let cloned = try_reflink_cp(src, dst, false);
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    let cloned = false;

    if !cloned {
        remove_path_best_effort(dst);
        let mut src_f = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW)
            .open(src)?;
        let mut dst_f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(PRIVATE_FILE)
            .custom_flags(libc::O_NOFOLLOW)
            .open(dst)?;
        io::copy(&mut src_f, &mut dst_f)?;
    }
    let dst_meta = fs::symlink_metadata(dst)?;
    if dst_meta.file_type().is_symlink() || !dst_meta.is_file() {
        return Err(format!("cloned snapshot {} is not a regular file", dst.display()).into());
    }
    fs::set_permissions(dst, fs::Permissions::from_mode(PRIVATE_FILE))?;
    sync_path(dst)?;
    let _ = backup::exclude(dst);
    Ok(())
}

/// Recursively copies a verified symlink-free directory tree (non-APFS fallback).
fn copy_dir_nofollow(src: &Path, dst: &Path, depth: usize) -> Result<()> {
    if depth > MAX_BUNDLE_DEPTH {
        return Err("encrypted container directory exceeds maximum depth".into());
    }
    DirBuilder::new().mode(PRIVATE_DIR).create(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        let meta = fs::symlink_metadata(&from)?;
        if meta.file_type().is_symlink() {
            return Err(format!("refusing symlink inside container: {}", from.display()).into());
        }
        if meta.is_dir() {
            copy_dir_nofollow(&from, &to, depth + 1)?;
        } else if meta.is_file() {
            let mut src_f = OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_NOFOLLOW)
                .open(&from)?;
            let mut dst_f = OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(PRIVATE_FILE)
                .custom_flags(libc::O_NOFOLLOW)
                .open(&to)?;
            io::copy(&mut src_f, &mut dst_f)?;
            dst_f.sync_all()?;
        } else {
            return Err(format!("refusing special file inside container: {}", from.display()).into());
        }
    }
    sync_path(dst)?;
    Ok(())
}

/// Clones an encrypted container directory with copy-on-write reflinks / sparse preservation
/// (`/bin/cp -cPR` on macOS APFS, `cp --reflink=auto --sparse=always -R` on Linux),
/// falling back cleanly, and tightens permissions.
pub(crate) fn cow_clone_bundle(src: &Path, dst: &Path) -> Result<()> {
    reject_symlink(src)?;
    ensure_absent(dst)?;
    verify_clean_bundle_tree(src, 0)?;

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    let cloned = try_reflink_cp(src, dst, true);
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    let cloned = false;

    if !cloned {
        remove_path_best_effort(dst);
        copy_dir_nofollow(src, dst, 0)?;
    }
    tighten_tree_permissions(dst, 0)?;
    sync_path(dst)?;
    let _ = backup::exclude(dst);
    Ok(())
}

/// Crash-safe swap: moves existing `live` -> `backup`, moves `staged` -> `live` via
/// `commit_rename`, rolls `backup` back to `live` if `commit_rename` fails, and deletes
/// `backup` ONLY after `commit_rename` succeeds.
pub(crate) fn swap_restored_in_place<F>(
    live: &Path,
    staged: &Path,
    backup_path: &Path,
    commit_rename: F,
) -> Result<()>
where
    F: FnOnce(&Path, &Path) -> io::Result<()>,
{
    let prep = (|| -> Result<bool> {
        reject_symlink(live)?;
        ensure_absent(backup_path)?;
        match fs::symlink_metadata(live) {
            Ok(_) => {
                fs::rename(live, backup_path)?;
                Ok(true)
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e.into()),
        }
    })();
    let had_live = match prep {
        Ok(v) => v,
        Err(err) => {
            remove_path_best_effort(staged);
            return Err(err);
        }
    };
    if let Err(err) = commit_rename(staged, live) {
        if had_live {
            let _ = fs::rename(backup_path, live);
        }
        remove_path_best_effort(staged);
        return Err(err.into());
    }
    let _ = backup::exclude(live);
    if let Some(parent) = live.parent() {
        let _ = sync_path(parent);
    }
    if had_live {
        remove_path_best_effort(backup_path);
    }
    Ok(())
}
