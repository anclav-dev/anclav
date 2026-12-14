//! Private socket staging and `O_NOFOLLOW` `console.log` tailing for the
//! debug-only guest console stream.

use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{ErrorKind, Read, Seek, SeekFrom};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result, bail};

use super::ConsoleHub;

/// Owner-only permissions for the temporary socket staging directory.
const PRIVATE_DIR_MODE: u32 = 0o700;
/// Short staging subdir name under `run_dir` (`.c/s` is shorter than `console.sock`,
/// avoiding any `SUN_LEN` path-length penalty).
const STAGING_DIR_NAME: &str = ".c";
const STAGING_SOCKET_NAME: &str = "s";
/// Interval between `console.log` tail polls while at EOF.
const TAIL_POLL: Duration = Duration::from_millis(25);
/// Chunk size for reading `console.log`.
pub(super) const READ_BUF_BYTES: usize = 4096;

struct StageDirGuard {
    dir: PathBuf,
}

impl Drop for StageDirGuard {
    fn drop(&mut self) {
        if let Ok(meta) = fs::symlink_metadata(&self.dir)
            && !meta.file_type().is_symlink()
        {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }
}

pub(super) fn reject_symlink(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => bail!("refusing symlink at {}", path.display()),
        Ok(_) => Ok(()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e).with_context(|| format!("stat {}", path.display())),
    }
}

/// Binds a Unix listener inside a private `0o700` staging directory, sets `mode`
/// (`0o600`) before exposing it, and atomically renames it to `socket_path` so no
/// umask-dependent permission window ever occurs.
pub(super) fn bind_private_socket(run_dir: &Path, socket_path: &Path, mode: u32) -> Result<UnixListener> {
    reject_symlink(run_dir)?;
    reject_symlink(socket_path)?;

    let stage_dir = run_dir.join(STAGING_DIR_NAME);
    reject_symlink(&stage_dir)?;
    if stage_dir.exists() {
        let _ = fs::remove_dir_all(&stage_dir);
    }
    DirBuilder::new()
        .mode(PRIVATE_DIR_MODE)
        .create(&stage_dir)
        .with_context(|| format!("create staging dir {}", stage_dir.display()))?;
    let _stage_guard = StageDirGuard {
        dir: stage_dir.clone(),
    };

    let staged_socket = stage_dir.join(STAGING_SOCKET_NAME);
    let listener = UnixListener::bind(&staged_socket)
        .with_context(|| format!("bind staged socket {}", staged_socket.display()))?;
    fs::set_permissions(&staged_socket, fs::Permissions::from_mode(mode))
        .with_context(|| format!("chmod {mode:o} {}", staged_socket.display()))?;

    reject_symlink(socket_path)?;
    fs::rename(&staged_socket, socket_path)
        .with_context(|| format!("install {} -> {}", staged_socket.display(), socket_path.display()))?;
    Ok(listener)
}

struct OpenLog {
    file: File,
    dev: u64,
    ino: u64,
    offset: u64,
}

/// Opens `path` atomically with `O_NOFOLLOW` and verifies the opened descriptor is a
/// regular file (eliminating symlink TOCTOU races).
fn open_if_regular(path: &Path) -> Option<OpenLog> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)
        .ok()?;
    let meta = file.metadata().ok()?;
    if !meta.file_type().is_file() {
        return None;
    }
    Some(OpenLog {
        file,
        dev: meta.dev(),
        ino: meta.ino(),
        offset: 0,
    })
}

pub(super) fn tail_console_log(log_path: &Path, hub: &ConsoleHub, stop: &AtomicBool) {
    let mut open: Option<OpenLog> = None;
    let mut buf = [0_u8; READ_BUF_BYTES];

    while !stop.load(Ordering::Acquire) {
        if let Some(cur) = open.as_mut() {
            match fs::symlink_metadata(log_path) {
                Ok(meta) if meta.file_type().is_file() => {
                    if meta.dev() != cur.dev || meta.ino() != cur.ino {
                        open = open_if_regular(log_path);
                    } else if meta.len() < cur.offset {
                        if cur.file.seek(SeekFrom::Start(0)).is_ok() {
                            cur.offset = 0;
                        } else {
                            open = None;
                        }
                    }
                }
                _ => open = None,
            }
        } else {
            open = open_if_regular(log_path);
        }

        let mut read_any = false;
        if let Some(cur) = open.as_mut() {
            while !stop.load(Ordering::Acquire) {
                match cur.file.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        read_any = true;
                        cur.offset = cur.offset.saturating_add(n as u64);
                        hub.publish(&buf[..n]);
                    }
                    Err(e) if e.kind() == ErrorKind::Interrupted => {}
                    Err(_) => {
                        open = None;
                        break;
                    }
                }
            }
        }

        if !read_any {
            thread::sleep(TAIL_POLL);
        }
    }
}
