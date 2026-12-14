//! Linux userspace AES-256-GCM encrypted profile containers via `gocryptfs` + `fusermount3`.
//!
//! Security invariants:
//! - `gocryptfs` and `fusermount3`/`fusermount` are resolved only from fixed trusted system
//!   directories (never from arbitrary `PATH`) and run with a cleared environment.
//! - Passphrases (`DiskKey`) are piped strictly over `stdin` with a trailing newline — never
//!   in argv, env, files, logs, or error messages; stdout/stderr are discarded.
//! - Symlinks at profile/container/mountpoint paths are rejected before creating, mounting,
//!   or detaching.
//! - Ciphertext directories (`<profile_dir>/vault.crypt`) and mountpoints (`<profile_dir>/mnt`)
//!   use owner-only `0o700` permissions.

use std::ffi::OsStr;
use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::Duration;

use anclav_app::AppError;
use anclav_domain::{DiskKey, EncryptionError, ProfileId};

use crate::json::{PRIVATE_DIR, private_dir};
use crate::layout::Layout;
use crate::local_crypt::{crypt_err, ensure_mount_dir, reject_symlink};

const GOCRYPTFS_CANDIDATES: &[&str] = &["/usr/bin/gocryptfs", "/usr/local/bin/gocryptfs", "/bin/gocryptfs"];
const FUSERMOUNT_CANDIDATES: &[&str] = &[
    "/usr/bin/fusermount3",
    "/bin/fusermount3",
    "/usr/bin/fusermount",
    "/bin/fusermount",
];
const GOCRYPTFS_CONF: &str = "gocryptfs.conf";
const FUSE_DEV: &str = "/dev/fuse";
const DETACH_RETRY_ATTEMPTS: usize = 10;
const DETACH_RETRY_DELAY: Duration = Duration::from_millis(400);

fn find_program(candidates: &[&'static str]) -> Option<&'static Path> {
    candidates.iter().copied().map(Path::new).find(|p| p.is_file())
}

pub(crate) fn available() -> Result<(), AppError> {
    if find_program(GOCRYPTFS_CANDIDATES).is_some()
        && find_program(FUSERMOUNT_CANDIDATES).is_some()
        && Path::new(FUSE_DEV).exists()
    {
        Ok(())
    } else {
        Err(AppError::Encryption(EncryptionError::LocalUnsupported))
    }
}

fn run_gocryptfs<S: AsRef<OsStr>>(args: &[S], stdin_key: &DiskKey, action: &str) -> Result<(), AppError> {
    let bin =
        find_program(GOCRYPTFS_CANDIDATES).ok_or(AppError::Encryption(EncryptionError::LocalUnsupported))?;
    let mut cmd = Command::new(bin);
    // `gocryptfs` locates `fusermount3`/`fusermount` via PATH on Linux.
    cmd.env_clear()
        .env("PATH", "/usr/bin:/bin")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut child = cmd
        .spawn()
        .map_err(|e| crypt_err(format!("could not run gocryptfs {action}: {}", e.kind())))?;
    if let Some(mut stdin) = child.stdin.take() {
        let write_res = stdin
            .write_all(stdin_key.as_bytes())
            .and_then(|()| stdin.write_all(b"\n"))
            .and_then(|()| stdin.flush());
        drop(stdin);
        if let Err(e) = write_res {
            let _ = child.wait();
            return Err(crypt_err(format!(
                "could not pass key to gocryptfs {action}: {}",
                e.kind()
            )));
        }
    }
    let status = child
        .wait()
        .map_err(|e| crypt_err(format!("waiting for gocryptfs {action} failed: {}", e.kind())))?;
    if !status.success() {
        let code = status
            .code()
            .map_or_else(|| "signal".to_owned(), |c| c.to_string());
        return Err(crypt_err(format!("gocryptfs {action} failed (exit {code})")));
    }
    Ok(())
}

fn run_fusermount(mnt: &Path) -> Result<(), AppError> {
    let bin =
        find_program(FUSERMOUNT_CANDIDATES).ok_or(AppError::Encryption(EncryptionError::LocalUnsupported))?;
    let status = Command::new(bin)
        .env_clear()
        .args([OsStr::new("-u"), OsStr::new("--"), mnt.as_os_str()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| crypt_err(format!("could not run fusermount: {}", e.kind())))?;
    if !status.success() {
        let code = status
            .code()
            .map_or_else(|| "signal".to_owned(), |c| c.to_string());
        return Err(crypt_err(format!("fusermount failed (exit {code})")));
    }
    Ok(())
}

pub(crate) fn create(layout: &Layout, id: &ProfileId, key: &DiskKey) -> Result<(), AppError> {
    available()?;
    let profile_dir = layout.profile(id);
    reject_symlink(&profile_dir)?;
    private_dir(&profile_dir).map_err(|e| crypt_err(format!("cannot prepare profile dir: {}", e.kind())))?;
    let bundle = layout.vault_bundle(id);
    reject_symlink(&bundle)?;
    if bundle.exists() {
        return Err(crypt_err("encrypted container already exists"));
    }
    private_dir(&bundle).map_err(|e| crypt_err(format!("cannot create container dir: {}", e.kind())))?;
    let args = [
        OsStr::new("-init"),
        OsStr::new("-q"),
        OsStr::new("--"),
        bundle.as_os_str(),
    ];
    if let Err(err) = run_gocryptfs(&args, key, "init") {
        if !bundle.join(GOCRYPTFS_CONF).exists() {
            let _ = fs::remove_dir_all(&bundle);
        }
        return Err(err);
    }
    let _ = fs::set_permissions(&bundle, fs::Permissions::from_mode(PRIVATE_DIR));
    Ok(())
}

pub(crate) fn mount(
    layout: &Layout,
    id: &ProfileId,
    key: &DiskKey,
    is_mounted: impl Fn() -> bool,
) -> Result<PathBuf, AppError> {
    available()?;
    let profile_dir = layout.profile(id);
    let bundle = layout.vault_bundle(id);
    let mnt = layout.vault_mount(id);
    reject_symlink(&profile_dir)?;
    reject_symlink(&bundle)?;
    reject_symlink(&mnt)?;
    let bundle_meta =
        fs::symlink_metadata(&bundle).map_err(|_| crypt_err("encrypted container is missing"))?;
    if bundle_meta.file_type().is_symlink() || !bundle_meta.is_dir() {
        return Err(crypt_err("encrypted container is not a valid directory"));
    }
    if !bundle.join(GOCRYPTFS_CONF).is_file() {
        return Err(crypt_err("encrypted container is missing gocryptfs.conf"));
    }
    if is_mounted() {
        return Ok(mnt);
    }
    ensure_mount_dir(&mnt)?;
    let args = [
        OsStr::new("-q"),
        OsStr::new("--"),
        bundle.as_os_str(),
        mnt.as_os_str(),
    ];
    if let Err(err) = run_gocryptfs(&args, key, "mount") {
        let _ = fs::remove_dir(&mnt);
        return Err(err);
    }
    reject_symlink(&mnt)?;
    if !is_mounted() {
        let _ = fs::remove_dir(&mnt);
        return Err(crypt_err("encrypted container did not mount at mountpoint"));
    }
    Ok(mnt)
}

pub(crate) fn detach(layout: &Layout, id: &ProfileId, is_mounted: impl Fn() -> bool) -> Result<(), AppError> {
    let profile_dir = layout.profile(id);
    let mnt = layout.vault_mount(id);
    reject_symlink(&profile_dir)?;
    reject_symlink(&mnt)?;
    if !is_mounted() {
        let _ = fs::remove_dir(&mnt);
        return Ok(());
    }
    for attempt in 0..DETACH_RETRY_ATTEMPTS {
        let _ = run_fusermount(&mnt);
        if !is_mounted() {
            let _ = fs::remove_dir(&mnt);
            return Ok(());
        }
        if attempt + 1 < DETACH_RETRY_ATTEMPTS {
            sleep(DETACH_RETRY_DELAY);
        }
    }
    Err(crypt_err(
        "encrypted container is still busy and could not be detached",
    ))
}
