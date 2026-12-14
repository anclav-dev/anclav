//! Ephemeral workspace creation, APFS clone/safe copy, and forced cleanup helpers.

use std::fs::{self, DirBuilder, OpenOptions, Permissions};
use std::io;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
#[cfg(target_os = "macos")]
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::error::HostBuildError;
use crate::policy::{MAX_DIR_DEPTH, is_top_level_skipped_dir};

/// Monotonic counter ensuring unique ephemeral build directories per process.
static SNAPSHOT_SEQ: AtomicU64 = AtomicU64::new(1);
/// Mode applied to ephemeral build work directories (owner read/write/exec only).
const WORK_DIR_MODE: u32 = 0o700;
/// Owner permission mask preserved when copying files in the non-CoW fallback.
const OWNER_FILE_MODE_MASK: u32 = 0o700;
/// Minimum owner read/write bits kept on copied snapshot files.
const MIN_COPIED_FILE_MODE: u32 = 0o600;
/// Maximum top-level entries passed to a single `/bin/cp -cPR` invocation.
#[cfg(target_os = "macos")]
const COW_BATCH_SIZE: usize = 256;

pub(crate) fn create_unique_work_dir(scratch_root: &Path) -> Result<PathBuf, HostBuildError> {
    let pid = std::process::id();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let seq = SNAPSHOT_SEQ.fetch_add(1, Ordering::Relaxed);
    let candidate = scratch_root.join(format!("build-{pid}-{nanos}-{seq}"));
    create_private_dir(&candidate, "create unique build work directory")?;
    Ok(candidate)
}

pub(crate) fn create_private_dir(path: &Path, context: &'static str) -> Result<(), HostBuildError> {
    DirBuilder::new()
        .mode(WORK_DIR_MODE)
        .create(path)
        .map_err(|e| HostBuildError::io(context, e))
}

pub(crate) fn clone_or_copy(src: &Path, dst: &Path) -> Result<bool, HostBuildError> {
    #[cfg(target_os = "macos")]
    {
        if try_clone_cow_excluding_skipped(src, dst)? {
            return Ok(true);
        }
        remove_tree_force(dst);
    }

    copy_tree_safe(src, dst, 0)?;
    Ok(false)
}

/// Clones top-level project entries with macOS APFS copy-on-write (`cp -cPR`), excluding
/// top-level skipped build/VCS directories (`.git`, `target`, `.build`, `DerivedData`)
/// so unapproved scripts inside them can never exist inside `snapshot_dir`.
#[cfg(target_os = "macos")]
fn try_clone_cow_excluding_skipped(src: &Path, dst: &Path) -> Result<bool, HostBuildError> {
    create_private_dir(dst, "create snapshot project directory")?;
    let entries = fs::read_dir(src).map_err(|e| HostBuildError::io("read source project directory", e))?;
    let mut sources = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| HostBuildError::io("read source project entry", e))?;
        let path = entry.path();
        let meta = fs::symlink_metadata(&path).map_err(|e| HostBuildError::io("stat source entry", e))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if meta.file_type().is_dir() && is_top_level_skipped_dir(&name) {
            continue;
        }
        sources.push(path);
    }
    for chunk in sources.chunks(COW_BATCH_SIZE) {
        let status = Command::new("/bin/cp")
            .args(["-cPR", "--"])
            .args(chunk)
            .arg(dst)
            .output();
        match status {
            Ok(output) if output.status.success() => {}
            _ => return Ok(false),
        }
    }
    Ok(true)
}

fn copy_tree_safe(src: &Path, dst: &Path, depth: usize) -> Result<(), HostBuildError> {
    if depth > MAX_DIR_DEPTH {
        return Err(HostBuildError::InvalidPath {
            path: src.to_path_buf(),
            reason: "project directory nesting exceeds maximum depth",
        });
    }
    create_private_dir(dst, "create snapshot subdirectory")?;
    let mut subdirs = Vec::new();
    {
        let entries = fs::read_dir(src).map_err(|e| HostBuildError::io("read source directory", e))?;
        for entry in entries {
            let entry = entry.map_err(|e| HostBuildError::io("read source entry", e))?;
            let from = entry.path();
            let file_name = entry.file_name();
            let to = dst.join(&file_name);
            let meta = fs::symlink_metadata(&from).map_err(|e| HostBuildError::io("stat source entry", e))?;
            let ft = meta.file_type();

            if ft.is_dir() {
                if depth == 0 && is_top_level_skipped_dir(&file_name.to_string_lossy()) {
                    continue;
                }
                subdirs.push((from, to));
            } else if ft.is_file() {
                copy_regular_file_nofollow(&from, &to)?;
            } else if ft.is_symlink() {
                let target =
                    fs::read_link(&from).map_err(|e| HostBuildError::io("read project symlink", e))?;
                std::os::unix::fs::symlink(&target, &to)
                    .map_err(|e| HostBuildError::io("recreate relative symlink", e))?;
            } else {
                return Err(HostBuildError::SpecialFileRejected { path: from });
            }
        }
    }
    for (from, to) in subdirs {
        copy_tree_safe(&from, &to, depth + 1)?;
    }
    Ok(())
}

fn copy_regular_file_nofollow(from: &Path, to: &Path) -> Result<(), HostBuildError> {
    let mut src_file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(from)
        .map_err(|e| HostBuildError::io("open source file with O_NOFOLLOW", e))?;
    let fd_meta = src_file
        .metadata()
        .map_err(|e| HostBuildError::io("fstat source file", e))?;
    if !fd_meta.file_type().is_file() {
        return Err(HostBuildError::SpecialFileRejected {
            path: from.to_path_buf(),
        });
    }
    if fd_meta.nlink() > 1 {
        return Err(HostBuildError::HardlinkRejected {
            path: from.to_path_buf(),
            nlink: fd_meta.nlink(),
        });
    }

    let mode = (fd_meta.permissions().mode() & OWNER_FILE_MODE_MASK) | MIN_COPIED_FILE_MODE;
    let mut dst_file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .open(to)
        .map_err(|e| HostBuildError::io("create snapshot file", e))?;
    io::copy(&mut src_file, &mut dst_file).map_err(|e| HostBuildError::io("copy project file bytes", e))?;
    Ok(())
}

pub(crate) fn remove_tree_force(root: &Path) {
    if fs::remove_dir_all(root).is_ok() {
        return;
    }
    relax_dir_permissions(root);
    let _ = fs::remove_dir_all(root);
}

fn relax_dir_permissions(dir: &Path) {
    let Ok(meta) = fs::symlink_metadata(dir) else {
        return;
    };
    if !meta.file_type().is_dir() {
        return;
    }
    let _ = fs::set_permissions(dir, Permissions::from_mode(WORK_DIR_MODE));
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        relax_dir_permissions(&entry.path());
    }
}
