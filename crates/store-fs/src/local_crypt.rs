//! macOS-native AES-256 APFS sparsebundle containers via `/usr/bin/hdiutil`.
//!
//! Security invariants:
//! - `/usr/bin/hdiutil` is always invoked by absolute path with a cleared environment.
//! - Passphrases (`DiskKey`) are piped strictly over `stdin` (`-stdinpass`) with a
//!   trailing NUL byte — never in argv, env, files, logs, or error messages.
//! - Symlinks at profile/bundle/mountpoint paths are rejected before mounting or detaching.
//! - Bundle directories and mountpoints use mode `0o700`, bundle metadata uses `0o600`,
//!   and containers are excluded from Time Machine backups.

#[cfg(target_os = "macos")]
use std::ffi::OsStr;
use std::fs;
use std::io;
#[cfg(target_os = "macos")]
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
#[cfg(target_os = "macos")]
use std::process::{Command, Stdio};
#[cfg(target_os = "macos")]
use std::thread::sleep;
#[cfg(target_os = "macos")]
use std::time::Duration;

use anclav_app::{AppError, LocalCrypt};
use anclav_domain::{DiskKey, EncryptionError, ProfileId};

use crate::disks::allocated_bytes;
use crate::json::PRIVATE_DIR;
#[cfg(target_os = "macos")]
use crate::json::{PRIVATE_FILE, private_dir};
use crate::layout::Layout;

/// Absolute path to macOS `hdiutil` (never resolved via `PATH`).
#[cfg(target_os = "macos")]
const HDIUTIL_BIN: &str = "/usr/bin/hdiutil";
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
/// Normal detach retry attempts before failing closed if the volume remains busy.
#[cfg(target_os = "macos")]
const DETACH_RETRY_ATTEMPTS: usize = 10;
/// Pause between detach retries when the volume is briefly busy after VMM exit.
#[cfg(target_os = "macos")]
const DETACH_RETRY_DELAY: Duration = Duration::from_millis(400);
/// Maximum recursion depth when summing `vault.sparsebundle` disk usage.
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
fn safe_volname(id: &ProfileId) -> String {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0100_0000_01b3;
    let hash = id
        .as_str()
        .bytes()
        .fold(OFFSET, |h, b| (h ^ u64::from(b)).wrapping_mul(PRIME));
    let hex = format!("{hash:016x}");
    format!("{VOLNAME_PREFIX}{}", &hex[..VOLNAME_HASH_HEX])
}

/// Runs `/usr/bin/hdiutil` with a cleared environment, discarding stdout/stderr so
/// passphrase or diagnostic output can never leak into logs or errors.
#[cfg(target_os = "macos")]
fn run_hdiutil<S: AsRef<OsStr>>(
    args: &[S],
    stdin_key: Option<&DiskKey>,
    action: &str,
) -> Result<(), AppError> {
    let mut cmd = Command::new(HDIUTIL_BIN);
    cmd.env_clear()
        .args(args)
        .stdin(if stdin_key.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut child = cmd
        .spawn()
        .map_err(|e| crypt_err(format!("could not run hdiutil {action}: {}", e.kind())))?;
    if let Some(key) = stdin_key
        && let Some(mut stdin) = child.stdin.take()
    {
        let write_res = stdin
            .write_all(key.as_bytes())
            .and_then(|()| stdin.write_all(b"\0"))
            .and_then(|()| stdin.flush());
        drop(stdin);
        if let Err(e) = write_res {
            let _ = child.wait();
            return Err(crypt_err(format!(
                "could not pass key to hdiutil {action}: {}",
                e.kind()
            )));
        }
    }
    let status = child
        .wait()
        .map_err(|e| crypt_err(format!("waiting for hdiutil {action} failed: {}", e.kind())))?;
    if !status.success() {
        let code = status
            .code()
            .map_or_else(|| "signal".to_owned(), |c| c.to_string());
        return Err(crypt_err(format!("hdiutil {action} failed (exit {code})")));
    }
    Ok(())
}

/// Ensures `mnt` exists as a private `0o700` directory and is not a symlink.
pub(crate) fn ensure_mount_dir(mnt: &Path) -> Result<(), AppError> {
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

/// Applies private owner-only permissions (`0o700` dirs, `0o600` files) on a sparsebundle.
#[cfg(target_os = "macos")]
fn tighten_bundle_permissions(bundle: &Path) -> Result<(), AppError> {
    fs::set_permissions(bundle, fs::Permissions::from_mode(PRIVATE_DIR))
        .map_err(|e| crypt_err(format!("cannot set container permissions: {}", e.kind())))?;
    let Ok(entries) = fs::read_dir(bundle) else {
        return Ok(());
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        let mode = if meta.is_dir() { PRIVATE_DIR } else { PRIVATE_FILE };
        let _ = fs::set_permissions(&path, fs::Permissions::from_mode(mode));
    }
    Ok(())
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

impl LocalCrypt for HdiutilLocalCrypt {
    fn available(&self) -> Result<(), AppError> {
        #[cfg(target_os = "macos")]
        {
            if Path::new(HDIUTIL_BIN).is_file() {
                Ok(())
            } else {
                Err(AppError::Encryption(EncryptionError::LocalUnsupported))
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            crate::local_crypt_linux::available()
        }
    }

    fn create(&self, id: &ProfileId, key: &DiskKey, max_size_gib: u32) -> Result<(), AppError> {
        #[cfg(not(target_os = "macos"))]
        {
            let _ = max_size_gib;
            crate::local_crypt_linux::create(&self.layout, id, key)
        }
        #[cfg(target_os = "macos")]
        {
            self.available()?;
            let profile_dir = self.layout.profile(id);
            reject_symlink(&profile_dir)?;
            private_dir(&profile_dir)
                .map_err(|e| crypt_err(format!("cannot prepare profile dir: {}", e.kind())))?;
            let bundle = self.layout.vault_bundle(id);
            reject_symlink(&bundle)?;
            if bundle.exists() {
                return Err(crypt_err("encrypted container already exists"));
            }
            let size_arg = format!("{}g", max_size_gib.max(1));
            let volname = safe_volname(id);
            let args: Vec<&OsStr> = [
                "create",
                "-type",
                "SPARSEBUNDLE",
                "-fs",
                "APFS",
                "-encryption",
                "AES-256",
                "-nospotlight",
                "-size",
                &size_arg,
                "-volname",
                &volname,
                "-stdinpass",
            ]
            .into_iter()
            .map(OsStr::new)
            .chain(std::iter::once(bundle.as_os_str()))
            .collect();
            if let Err(err) =
                run_hdiutil(&args, Some(key), "create").and_then(|()| tighten_bundle_permissions(&bundle))
            {
                if let Ok(meta) = fs::symlink_metadata(&bundle)
                    && !meta.file_type().is_symlink()
                {
                    let _ = fs::remove_dir_all(&bundle);
                }
                return Err(err);
            }
            let _ = crate::backup::exclude(&bundle);
            Ok(())
        }
    }

    fn mount(&self, id: &ProfileId, key: &DiskKey) -> Result<PathBuf, AppError> {
        #[cfg(not(target_os = "macos"))]
        {
            crate::local_crypt_linux::mount(&self.layout, id, key, || self.is_mounted(id))
        }
        #[cfg(target_os = "macos")]
        {
            self.available()?;
            let profile_dir = self.layout.profile(id);
            let bundle = self.layout.vault_bundle(id);
            let mnt = self.layout.vault_mount(id);
            reject_symlink(&profile_dir)?;
            reject_symlink(&bundle)?;
            reject_symlink(&mnt)?;
            let bundle_meta =
                fs::symlink_metadata(&bundle).map_err(|_| crypt_err("encrypted container is missing"))?;
            if bundle_meta.file_type().is_symlink() || !bundle_meta.is_dir() {
                return Err(crypt_err("encrypted container is not a valid bundle"));
            }
            if self.is_mounted(id) {
                return Ok(mnt);
            }
            ensure_mount_dir(&mnt)?;
            let args = [
                OsStr::new("attach"),
                OsStr::new("-stdinpass"),
                OsStr::new("-mountpoint"),
                mnt.as_os_str(),
                OsStr::new("-nobrowse"),
                OsStr::new("-noautoopen"),
                OsStr::new("-owners"),
                OsStr::new("on"),
                bundle.as_os_str(),
            ];
            if let Err(err) = run_hdiutil(&args, Some(key), "attach") {
                let _ = fs::remove_dir(&mnt);
                return Err(err);
            }
            reject_symlink(&mnt)?;
            if !self.is_mounted(id) {
                return Err(crypt_err("encrypted container did not mount at mountpoint"));
            }
            let _ = fs::set_permissions(&mnt, fs::Permissions::from_mode(PRIVATE_DIR));
            Ok(mnt)
        }
    }

    fn detach(&self, id: &ProfileId) -> Result<(), AppError> {
        #[cfg(not(target_os = "macos"))]
        {
            crate::local_crypt_linux::detach(&self.layout, id, || self.is_mounted(id))
        }
        #[cfg(target_os = "macos")]
        {
            let profile_dir = self.layout.profile(id);
            let mnt = self.layout.vault_mount(id);
            reject_symlink(&profile_dir)?;
            reject_symlink(&mnt)?;
            if !self.is_mounted(id) {
                let _ = fs::remove_dir(&mnt);
                return Ok(());
            }
            for attempt in 0..DETACH_RETRY_ATTEMPTS {
                let _ = run_hdiutil(&[OsStr::new("detach"), mnt.as_os_str()], None, "detach");
                if !self.is_mounted(id) {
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
    }

    fn is_mounted(&self, id: &ProfileId) -> bool {
        let mnt = self.layout.vault_mount(id);
        let Ok(mnt_meta) = fs::symlink_metadata(&mnt) else {
            return false;
        };
        if mnt_meta.file_type().is_symlink() || !mnt_meta.is_dir() {
            return false;
        }
        let Some(parent) = mnt.parent() else {
            return false;
        };
        let Ok(parent_meta) = fs::symlink_metadata(parent) else {
            return false;
        };
        if parent_meta.file_type().is_symlink() || !parent_meta.is_dir() {
            return false;
        }
        mnt_meta.dev() != parent_meta.dev()
    }

    fn disk_usage_bytes(&self, id: &ProfileId) -> u64 {
        bundle_allocated_bytes(&self.layout.vault_bundle(id)).unwrap_or(0)
    }

    fn remove_container(&self, id: &ProfileId) -> Result<(), AppError> {
        let profile_dir = self.layout.profile(id);
        let bundle = self.layout.vault_bundle(id);
        reject_symlink(&profile_dir)?;
        reject_symlink(&bundle)?;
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
