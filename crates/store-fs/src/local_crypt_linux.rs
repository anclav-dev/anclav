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

#![cfg_attr(
    target_os = "macos",
    allow(dead_code, reason = "Linux backend tested on all Unix hosts")
)]

use std::ffi::OsStr;
use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::Duration;

use anclav_app::AppError;
use anclav_domain::{DiskKey, EncryptionError, ProfileId};

use crate::json::{PRIVATE_DIR, private_dir};
use crate::layout::Layout;
use crate::local_crypt::{crypt_err, is_enotconn, reject_symlink};

const GOCRYPTFS_CANDIDATES: &[&str] = &["/usr/bin/gocryptfs", "/usr/local/bin/gocryptfs", "/bin/gocryptfs"];
const FUSERMOUNT3_CANDIDATES: &[&str] = &["/usr/bin/fusermount3", "/bin/fusermount3"];
const FUSERMOUNT_LEGACY_CANDIDATES: &[&str] = &["/usr/bin/fusermount", "/bin/fusermount"];
const GOCRYPTFS_CONF: &str = "gocryptfs.conf";
const FUSE_DEV: &str = "/dev/fuse";
const DETACH_RETRY_ATTEMPTS: usize = 10;
const DETACH_RETRY_DELAY: Duration = Duration::from_millis(400);

/// Ensures `mnt` exists as a private `0o700` directory and is not a symlink.
fn ensure_mount_dir(mnt: &Path) -> Result<(), AppError> {
    reject_symlink(mnt)?;
    match fs::DirBuilder::new().mode(PRIVATE_DIR).create(mnt) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(crypt_err(format!("cannot create mountpoint: {}", e.kind()))),
    }
    let meta = fs::symlink_metadata(mnt)
        .map_err(|e| crypt_err(format!("cannot inspect mountpoint: {}", e.kind())))?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err(crypt_err("mountpoint is not a regular directory"));
    }
    fs::set_permissions(mnt, fs::Permissions::from_mode(PRIVATE_DIR))
        .map_err(|e| crypt_err(format!("cannot set mountpoint permissions: {}", e.kind())))?;
    Ok(())
}

fn find_program(candidates: &[&'static str]) -> Option<&'static Path> {
    candidates.iter().copied().map(Path::new).find(|p| p.is_file())
}

fn available_fusermount_bins() -> Vec<&'static Path> {
    [
        find_program(FUSERMOUNT3_CANDIDATES),
        find_program(FUSERMOUNT_LEGACY_CANDIDATES),
    ]
    .into_iter()
    .flatten()
    .collect()
}

pub(crate) fn available() -> Result<(), AppError> {
    if find_program(GOCRYPTFS_CANDIDATES).is_some()
        && !available_fusermount_bins().is_empty()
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

fn exec_fusermount(bin: &Path, flag: &str, mnt: &Path) -> Result<bool, io::ErrorKind> {
    let status = Command::new(bin)
        .env_clear()
        .args([OsStr::new(flag), OsStr::new("--"), mnt.as_os_str()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| e.kind())?;
    Ok(status.success())
}

fn unmount_with_fallback(
    bins: &[&Path],
    flag: &str,
    mnt: &Path,
    mut run: impl FnMut(&Path, &str, &Path) -> Result<bool, io::ErrorKind>,
) -> Result<(), AppError> {
    if bins.is_empty() {
        return Err(AppError::Encryption(EncryptionError::LocalUnsupported));
    }
    let mut last_err = String::from("fusermount failed");
    for bin in bins {
        match run(bin, flag, mnt) {
            Ok(true) => return Ok(()),
            Ok(false) => last_err = format!("{} {flag} failed", bin.display()),
            Err(kind) => last_err = format!("could not run {}: {kind}", bin.display()),
        }
    }
    Err(crypt_err(last_err))
}

fn run_fusermount(mnt: &Path) -> Result<(), AppError> {
    let bins = available_fusermount_bins();
    unmount_with_fallback(&bins, "-u", mnt, exec_fusermount)
}

fn run_fusermount_lazy(mnt: &Path) -> Result<(), AppError> {
    let bins = available_fusermount_bins();
    unmount_with_fallback(&bins, "-uz", mnt, exec_fusermount)
}

fn is_stale_fuse_mount(mnt: &Path) -> bool {
    matches!(fs::symlink_metadata(mnt), Err(ref e) if is_enotconn(e))
}

/// If `mnt` returns `ENOTCONN` (crashed `gocryptfs`), lazily unmounts it with
/// `fusermount3 -uz` (falling back to `fusermount -uz`) before continuing.
fn recover_stale_fuse_mount(mnt: &Path) -> Result<bool, AppError> {
    if !is_stale_fuse_mount(mnt) {
        return Ok(false);
    }
    run_fusermount_lazy(mnt)?;
    if is_stale_fuse_mount(mnt) {
        return Err(crypt_err(
            "stale encrypted FUSE mountpoint remained disconnected after lazy unmount",
        ));
    }
    Ok(true)
}

/// Recovers a crashed `gocryptfs` mountpoint before removing an encrypted container.
pub(crate) fn recover_stale_mount(layout: &Layout, id: &ProfileId) -> Result<(), AppError> {
    let profile_dir = layout.profile(id);
    let mnt = layout.vault_mount(id);
    reject_symlink(&profile_dir)?;
    if recover_stale_fuse_mount(&mnt)? {
        let _ = fs::remove_dir(&mnt);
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
    recover_stale_fuse_mount(&mnt)?;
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
    recover_stale_fuse_mount(&mnt)?;
    reject_symlink(&mnt)?;
    if !is_mounted() {
        let _ = fs::remove_dir(&mnt);
        return Ok(());
    }
    for attempt in 0..DETACH_RETRY_ATTEMPTS {
        if is_stale_fuse_mount(&mnt) {
            let _ = run_fusermount_lazy(&mnt);
        } else {
            let _ = run_fusermount(&mnt);
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enotconn_helper_detects_not_connected_and_rejects_other_errors() {
        assert!(is_enotconn(&io::Error::new(
            io::ErrorKind::NotConnected,
            "transport endpoint is not connected",
        )));
        assert!(is_enotconn(&io::Error::from_raw_os_error(libc::ENOTCONN)));
        assert!(!is_enotconn(&io::Error::from(io::ErrorKind::NotFound)));
        assert!(!is_enotconn(&io::Error::from(io::ErrorKind::PermissionDenied)));
    }

    #[test]
    fn lazy_unmount_tries_fusermount3_first_then_falls_back_to_fusermount() {
        let mnt = Path::new("/tmp/profile/mnt");
        let fm3 = Path::new("/usr/bin/fusermount3");
        let fm = Path::new("/usr/bin/fusermount");

        // Primary fusermount3 succeeds -> stops immediately without calling legacy fusermount.
        let mut seen = Vec::new();
        unmount_with_fallback(&[fm3, fm], "-uz", mnt, |bin, flag, path| {
            seen.push((bin.to_path_buf(), flag.to_owned(), path.to_path_buf()));
            Ok(true)
        })
        .unwrap();
        assert_eq!(
            seen,
            vec![(fm3.to_path_buf(), "-uz".to_owned(), mnt.to_path_buf())]
        );

        // fusermount3 fails (exit != 0) -> falls back to fusermount -uz.
        let mut calls = Vec::new();
        unmount_with_fallback(&[fm3, fm], "-uz", mnt, |bin, flag, _| {
            calls.push((bin.to_path_buf(), flag.to_owned()));
            Ok(bin == fm)
        })
        .unwrap();
        assert_eq!(
            calls,
            vec![
                (fm3.to_path_buf(), "-uz".to_owned()),
                (fm.to_path_buf(), "-uz".to_owned()),
            ]
        );

        // fusermount3 missing (NotFound) -> falls back to fusermount -uz.
        let mut spawn_calls = Vec::new();
        unmount_with_fallback(&[fm3, fm], "-uz", mnt, |bin, flag, _| {
            spawn_calls.push((bin.to_path_buf(), flag.to_owned()));
            if bin == fm3 {
                Err(io::ErrorKind::NotFound)
            } else {
                Ok(true)
            }
        })
        .unwrap();
        assert_eq!(spawn_calls.len(), 2);

        // Both failing returns Container error; empty candidates returns LocalUnsupported.
        let err = unmount_with_fallback(&[fm3, fm], "-uz", mnt, |_, _, _| Ok(false)).unwrap_err();
        assert!(matches!(err, AppError::Encryption(EncryptionError::Container(_))));
        let missing = unmount_with_fallback(&[], "-uz", mnt, |_, _, _| Ok(true)).unwrap_err();
        assert!(matches!(
            missing,
            AppError::Encryption(EncryptionError::LocalUnsupported)
        ));
    }
}
