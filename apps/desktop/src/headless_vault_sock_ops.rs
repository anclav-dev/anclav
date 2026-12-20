//! Filesystem helpers for `headless_vault_sock.rs`: private `run/` setup,
//! Panic Lock sentinel (`vault.locked`), safe socket ownership checks, and
//! stale `vault-key-cli-<pid>.sock` sweeping.

use std::fs::{self, DirBuilder, OpenOptions, Permissions};
use std::io;
use std::os::unix::fs::{DirBuilderExt, FileTypeExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

const VAULT_LOCKED_FILE: &str = "vault.locked";
const CLI_SOCK_PREFIX: &str = "vault-key-cli-";
const CLI_SOCK_SUFFIX: &str = ".sock";

/// Returns the Panic Lock sentinel path `<ANCLAV_HOME>/run/vault.locked`.
pub(crate) fn vault_locked_marker_path(home: &Path) -> PathBuf {
    home.join("run").join(VAULT_LOCKED_FILE)
}

/// Returns `true` if `<ANCLAV_HOME>/run/vault.locked` exists (failing closed on symlinks too).
pub(crate) fn is_vault_locked(home: &Path) -> bool {
    fs::symlink_metadata(vault_locked_marker_path(home)).is_ok()
}

/// Atomically creates `<ANCLAV_HOME>/run/vault.locked` (`0600`) after verifying
/// that `<ANCLAV_HOME>/run` is a same-UID non-symlink directory (`0700`).
pub(crate) fn write_vault_locked_marker(home: &Path) -> io::Result<()> {
    let expected_uid = anclav_store_fs::current_uid();
    let run_dir = home.join("run");
    prepare_private_run_dir(&run_dir, expected_uid)?;

    let marker = vault_locked_marker_path(home);
    match OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&marker)
    {
        Ok(_) => {
            fs::set_permissions(&marker, Permissions::from_mode(0o600))?;
            Ok(())
        }
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            let meta = fs::symlink_metadata(&marker)?;
            if meta.file_type().is_symlink() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("refusing symlink at {}", marker.display()),
                ));
            }
            if !meta.is_file() || meta.uid() != expected_uid {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    format!("refusing vault.locked not owned by current user: {}", marker.display()),
                ));
            }
            fs::set_permissions(&marker, Permissions::from_mode(0o600))?;
            Ok(())
        }
        Err(e) => Err(e),
    }
}

/// Removes `<ANCLAV_HOME>/run/vault.locked` after verifying it is a same-UID regular file.
pub(super) fn remove_vault_locked_marker(home: &Path, expected_uid: u32) -> io::Result<()> {
    let marker = vault_locked_marker_path(home);
    match fs::symlink_metadata(&marker) {
        Ok(meta) if meta.file_type().is_symlink() => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("refusing symlink at {}", marker.display()),
        )),
        Ok(meta) if meta.uid() != expected_uid => Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("refusing vault.locked owned by another uid at {}", marker.display()),
        )),
        Ok(meta) if !meta.is_file() => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("refusing non-file entry at {}", marker.display()),
        )),
        Ok(_) => fs::remove_file(&marker),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// Sweeps dead `vault-key-cli-<pid>.sock` sockets whose `/proc/<pid>` entry no longer exists.
pub(super) fn sweep_stale_cli_sockets(run_dir: &Path, expected_uid: u32) {
    let proc_root = Path::new("/proc");
    if !proc_root.is_dir() {
        return;
    }
    sweep_stale_cli_sockets_with_proc(run_dir, expected_uid, proc_root);
}

pub(super) fn sweep_stale_cli_sockets_with_proc(
    run_dir: &Path,
    expected_uid: u32,
    proc_root: &Path,
) {
    let Ok(entries) = fs::read_dir(run_dir) else {
        return;
    };
    let my_pid = std::process::id();
    for entry in entries.flatten() {
        let file_name = entry.file_name();
        let Some(name) = file_name.to_str() else {
            continue;
        };
        let Some(pid_str) = name
            .strip_prefix(CLI_SOCK_PREFIX)
            .and_then(|rest| rest.strip_suffix(CLI_SOCK_SUFFIX))
        else {
            continue;
        };
        if pid_str.is_empty() || !pid_str.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let Ok(pid) = pid_str.parse::<u32>() else {
            continue;
        };
        if pid == my_pid || proc_root.join(pid_str).exists() {
            continue;
        }
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink()
            || meta.uid() != expected_uid
            || !meta.file_type().is_socket()
        {
            continue;
        }
        let _ = fs::remove_file(&path);
    }
}

pub(super) fn prepare_private_run_dir(run_dir: &Path, expected_uid: u32) -> io::Result<()> {
    if let Ok(meta) = fs::symlink_metadata(run_dir)
        && meta.file_type().is_symlink()
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("refusing symlink at {}", run_dir.display()),
        ));
    }
    DirBuilder::new().recursive(true).mode(0o700).create(run_dir)?;
    let meta = fs::symlink_metadata(run_dir)?;
    if meta.file_type().is_symlink() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("refusing symlink at {}", run_dir.display()),
        ));
    }
    if !meta.is_dir() || meta.uid() != expected_uid {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("refusing run dir not owned by current user: {}", run_dir.display()),
        ));
    }
    fs::set_permissions(run_dir, Permissions::from_mode(0o700))?;
    Ok(())
}

pub(super) fn remove_stale_socket(path: &Path, expected_uid: u32) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("refusing symlink at {}", path.display()),
        )),
        Ok(meta) if meta.uid() != expected_uid => Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("refusing socket owned by another uid at {}", path.display()),
        )),
        Ok(meta) if !(meta.file_type().is_socket() || meta.is_file()) => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("refusing non-socket entry at {}", path.display()),
        )),
        Ok(_) => fs::remove_file(path),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

pub(super) fn remove_owned_socket(path: &Path, expected_id: (u64, u64)) {
    if let Ok(meta) = fs::symlink_metadata(path)
        && !meta.file_type().is_symlink()
        && (meta.dev(), meta.ino()) == expected_id
    {
        let _ = fs::remove_file(path);
    }
}
