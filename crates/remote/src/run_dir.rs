//! Short private runtime folder for server sockets and macOS `sun_path`
//! length checks (ADR 0019).
//!
//! macOS limits Unix socket paths to 104 bytes (103 usable + NUL), and OpenSSH
//! appends a 17-character suffix when binding `ControlPath`. Putting sockets
//! under `~/Library/Application Support/Anclav/run/srv` overflows 103 bytes
//! for usernames of 13+ characters. Placing them in a short, per-`ANCLAV_HOME`
//! directory under `/tmp` (`/tmp/anclav-<uid>-<8-hex>`, mode `0o700`, verified
//! owned and not a symlink) keeps every socket path well within the limit
//! without colliding across separate data directories or tests.

use std::fs::{self, DirBuilder};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};

/// `sockaddr_un.sun_path` on macOS (104 bytes) minus the trailing NUL.
pub const SUN_PATH_MAX: usize = 103;
/// OpenSSH appends `.` plus 16 random characters when creating `ControlPath`.
pub const CONTROL_TEMP_SUFFIX: usize = 17;
/// Maximum length of a `ControlPath` itself.
pub const CONTROL_PATH_MAX: usize = SUN_PATH_MAX - CONTROL_TEMP_SUFFIX;
/// Directory permission bits for private socket folders.
const PRIVATE_DIR_MODE: u32 = 0o700;
/// Number of hex characters of the scope path hash in the folder name.
const SCOPE_HEX: usize = 8;

/// Canonicalizes `path` when it exists; otherwise anchors relative paths
/// against the current directory, canonicalizes the deepest existing ancestor,
/// and re-appends the remaining components so symlinked prefixes (such as
/// `/var` -> `/private/var` on macOS) and bare relative paths hash identically
/// before and after `path` is created.
fn canonicalize_best_effort(path: &Path) -> PathBuf {
    if let Ok(c) = fs::canonicalize(path) {
        return c;
    }
    let anchored = if path.is_relative() {
        match std::env::current_dir() {
            Ok(cwd) => cwd.join(path),
            Err(_) => path.to_path_buf(),
        }
    } else {
        path.to_path_buf()
    };
    if let Ok(c) = fs::canonicalize(&anchored) {
        return c;
    }
    let mut suffix = Vec::new();
    let mut cur = anchored.as_path();
    while let Some(name) = cur.file_name() {
        suffix.push(name.to_os_string());
        let Some(parent) = cur.parent() else {
            break;
        };
        cur = parent;
        let probe = if cur.as_os_str().is_empty() {
            Path::new(".")
        } else {
            cur
        };
        if let Ok(mut base) = fs::canonicalize(probe) {
            for part in suffix.into_iter().rev() {
                base.push(part);
            }
            return base;
        }
    }
    anchored
}

/// Returns a short, private (`0o700`) directory in `/tmp` uniquely scoped to
/// `scope` (e.g. `<ANCLAV_HOME>/run/srv`), refusing symlinks or folders owned
/// by another user.
pub fn short_run_dir(scope: &Path) -> io::Result<PathBuf> {
    let uid = rustix::process::getuid().as_raw();
    let canonical = canonicalize_best_effort(scope);
    let digest = ring::digest::digest(&ring::digest::SHA256, canonical.as_os_str().as_bytes());
    let hex = anclav_domain::hex_encode(&digest.as_ref()[..SCOPE_HEX / 2]);
    let dir = PathBuf::from(format!("/tmp/anclav-{uid}-{hex}"));
    ensure_private_owned(&dir, uid)?;
    Ok(dir)
}

fn ensure_private_owned(dir: &Path, uid: u32) -> io::Result<()> {
    match DirBuilder::new().mode(PRIVATE_DIR_MODE).create(dir) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            let meta = fs::symlink_metadata(dir)?;
            if !meta.file_type().is_dir() {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    format!("{} is not a directory", dir.display()),
                ));
            }
            if meta.uid() != uid {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    format!("{} is owned by another user", dir.display()),
                ));
            }
            if meta.permissions().mode() & 0o777 != PRIVATE_DIR_MODE {
                fs::set_permissions(dir, fs::Permissions::from_mode(PRIVATE_DIR_MODE))?;
            }
            Ok(())
        }
        Err(e) => Err(e),
    }
}

/// The run folder and the folder of a server's pinned host key, made and
/// kept private (0700).
pub fn private_dirs(run: &Path, known_hosts: &Path) -> io::Result<()> {
    for dir in [Some(run), known_hosts.parent()].into_iter().flatten() {
        fs::create_dir_all(dir)?;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// Checks that a Unix socket path fits within `SUN_PATH_MAX` bytes.
pub fn check_socket_path(path: &Path) -> io::Result<()> {
    let len = path.as_os_str().as_bytes().len();
    if len > SUN_PATH_MAX {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "socket path too long ({len} > {SUN_PATH_MAX} bytes): {}",
                path.display()
            ),
        ));
    }
    Ok(())
}

/// Checks that an OpenSSH `ControlPath` plus its 17-byte temp suffix fits
/// within `SUN_PATH_MAX` bytes.
pub fn check_control_path(path: &Path) -> io::Result<()> {
    let len = path.as_os_str().as_bytes().len();
    if len > CONTROL_PATH_MAX {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "control socket path too long ({len} + {CONTROL_TEMP_SUFFIX} > {SUN_PATH_MAX} bytes): {}",
                path.display()
            ),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distinct_scopes_get_distinct_short_owned_dirs() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        let da = short_run_dir(a.path()).unwrap();
        let db = short_run_dir(b.path()).unwrap();
        assert_ne!(da, db);
        assert!(da.as_os_str().len() < 40, "{}", da.display());
        let meta = fs::symlink_metadata(&da).unwrap();
        assert!(meta.file_type().is_dir());
        assert_eq!(meta.permissions().mode() & 0o777, PRIVATE_DIR_MODE);
        // Idempotent on second call.
        assert_eq!(short_run_dir(a.path()).unwrap(), da);
        let _ = fs::remove_dir(&da);
        let _ = fs::remove_dir(&db);
    }

    #[test]
    fn symlink_at_run_dir_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let target = tmp.path().join("real");
        let link = tmp.path().join("link");
        fs::create_dir(&target).unwrap();
        std::os::unix::fs::symlink(&target, &link).unwrap();
        let uid = rustix::process::getuid().as_raw();
        let err = ensure_private_owned(&link, uid).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::PermissionDenied);
    }

    #[test]
    fn overly_long_socket_and_control_paths_are_rejected() {
        let ok_ctl = PathBuf::from(format!("/{}", "a".repeat(CONTROL_PATH_MAX - 1)));
        assert!(check_control_path(&ok_ctl).is_ok());
        let long_ctl = PathBuf::from(format!("/{}", "a".repeat(CONTROL_PATH_MAX)));
        assert!(check_control_path(&long_ctl).is_err());

        let ok_sock = PathBuf::from(format!("/{}", "a".repeat(SUN_PATH_MAX - 1)));
        assert!(check_socket_path(&ok_sock).is_ok());
        let long_sock = PathBuf::from(format!("/{}", "a".repeat(SUN_PATH_MAX)));
        assert!(check_socket_path(&long_sock).is_err());
    }

    #[test]
    fn symlinked_nonexistent_scope_hashes_identically_before_and_after_creation() {
        let tmp = tempfile::tempdir().unwrap();
        let real = tmp.path().join("real");
        let link = tmp.path().join("link");
        fs::create_dir(&real).unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();

        let scope = link.join("run/srv");
        assert!(!scope.exists());
        let before = short_run_dir(&scope).unwrap();

        fs::create_dir_all(&scope).unwrap();
        let after = short_run_dir(&scope).unwrap();

        assert_eq!(before, after);
        assert_eq!(short_run_dir(&real.join("run/srv")).unwrap(), before);
        let _ = fs::remove_dir(&before);
    }

    #[test]
    fn bare_relative_nonexistent_scope_anchors_to_canonical_cwd() {
        let cwd = fs::canonicalize(std::env::current_dir().unwrap()).unwrap();
        let bare = Path::new("anclav-nonexistent-bare-rel-scope");
        assert!(!bare.exists());
        assert_eq!(canonicalize_best_effort(bare), cwd.join(bare));

        let nested = Path::new("anclav-nonexistent-bare-rel-scope/run/srv");
        assert_eq!(canonicalize_best_effort(nested), cwd.join(nested));

        let d_rel = short_run_dir(bare).unwrap();
        let d_abs = short_run_dir(&cwd.join(bare)).unwrap();
        assert_eq!(d_rel, d_abs);
        let _ = fs::remove_dir(&d_rel);
    }
}
