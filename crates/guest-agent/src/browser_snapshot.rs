//! Private read-only snapshot of the browser's cookie database for live export.
//! Uses `SQLite`'s online `.backup` API (`PRAGMA busy_timeout = 2000; .backup`)
//! into a `0700` temporary directory to avoid checkpoint races between
//! `cookies.sqlite` and `cookies.sqlite-wal`, falling back safely to bounded
//! `O_NOFOLLOW` file copies when `sqlite3` is absent (e.g. minimal test hosts).
//! Removes the snapshot automatically on drop.
#![cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "used by the Linux-only browser_data module")
)]

use std::fs::{self, File};
#[cfg(test)]
use std::io::{self, Read, Write};
use std::os::fd::OwnedFd;
use std::os::unix::fs::fchown;
use std::path::{Path, PathBuf};
#[cfg(test)]
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use rustix::fs::{CWD, Mode, OFlags, fchmod, mkdirat, openat};
use rustix::io::Errno;

use crate::browser_plan::PROFILE_SUBDIR;

/// Maximum size of any single `SQLite` database or WAL file copied into a live
/// snapshot (64 MiB), protecting guest RAM/tmpfs from unbounded copies.
pub const SNAPSHOT_FILE_MAX_BYTES: u64 = 64 << 20;
const SNAPSHOT_DIR_TRIES: u32 = 64;
const DEFAULT_TMP_ROOT: &str = "/tmp";
const COOKIES_DB: &str = "cookies.sqlite";
const COOKIES_WAL: &str = "cookies.sqlite-wal";

const DIR_MODE: Mode = Mode::RWXU;
const FILE_MODE: Mode = Mode::RUSR.union(Mode::WUSR);

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

/// Result of attempting a WAL-consistent online `SQLite` `.backup`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BackupAttempt {
    /// Backup succeeded and produced a self-contained snapshot at `dst`.
    BackedUp,
    /// `sqlite3` is absent in this environment; fall back to bounded file copies.
    #[cfg(test)]
    Unavailable,
}

/// Builds the `sqlite3` stdin script for a WAL-consistent online `.backup`.
pub(crate) fn sqlite_backup_sql(dst: &Path) -> Result<String> {
    let dst_str = dst.to_str().context("snapshot path is not valid UTF-8")?;
    if dst_str.chars().any(|c| c.is_control() || c == '\'') {
        bail!("snapshot path contains disallowed characters");
    }
    Ok(format!("PRAGMA busy_timeout = 2000;\n.backup '{dst_str}'\n"))
}

/// Private temporary snapshot of `cookies.sqlite`, removed automatically when dropped.
#[derive(Debug)]
pub struct CookieSnapshot {
    dir: PathBuf,
    db: PathBuf,
}

impl CookieSnapshot {
    /// Snapshots `home`'s browser cookies into a private `0700` directory in
    /// `/tmp` owned by `uid:gid` using `backup` to run `sqlite3 .backup`.
    /// Returns `Ok(None)` when the browser has no `cookies.sqlite` yet.
    pub(crate) fn take_with<F>(home: &Path, uid: u32, gid: u32, backup: F) -> Result<Option<Self>>
    where
        F: FnOnce(&Path, &Path) -> Result<BackupAttempt>,
    {
        Self::take_in_with(
            home,
            Path::new(DEFAULT_TMP_ROOT),
            uid,
            gid,
            SNAPSHOT_FILE_MAX_BYTES,
            backup,
        )
    }

    #[cfg(test)]
    pub(crate) fn take_in(
        home: &Path,
        tmp_root: &Path,
        uid: u32,
        gid: u32,
        max_bytes: u64,
    ) -> Result<Option<Self>> {
        Self::take_in_with(home, tmp_root, uid, gid, max_bytes, run_local_sqlite_backup)
    }

    pub(crate) fn take_in_with<F>(
        home: &Path,
        tmp_root: &Path,
        uid: u32,
        gid: u32,
        max_bytes: u64,
        backup: F,
    ) -> Result<Option<Self>>
    where
        F: FnOnce(&Path, &Path) -> Result<BackupAttempt>,
    {
        let Some(profile_fd) = open_profile_dir(home)? else {
            return Ok(None);
        };
        let Some(db_src) = open_regular_at(&profile_fd, COOKIES_DB)? else {
            return Ok(None);
        };
        if db_src.metadata()?.len() > max_bytes {
            bail!("{COOKIES_DB} exceeds snapshot size limit");
        }
        let wal_src = open_regular_at(&profile_fd, COOKIES_WAL)?;
        if let Some(ref wal) = wal_src
            && wal.metadata()?.len() > max_bytes
        {
            bail!("{COOKIES_WAL} exceeds snapshot size limit");
        }

        let (dir, snap_fd) = create_private_dir(tmp_root)?;
        let snapshot = Self {
            db: dir.join(COOKIES_DB),
            dir,
        };
        // Grant directory ownership so an unprivileged `sqlite3 .backup` process
        // running as `uid:gid` can create the snapshot database inside it.
        fchown(&snap_fd, Some(uid), Some(gid)).context("chown snapshot directory")?;

        let src_path = home.join(PROFILE_SUBDIR).join(COOKIES_DB);
        match backup(&src_path, &snapshot.db)? {
            BackupAttempt::BackedUp => {
                let dst = open_regular_at(&snap_fd, COOKIES_DB)?
                    .context("sqlite3 backup did not create cookies snapshot")?;
                if dst.metadata()?.len() > max_bytes {
                    bail!("{COOKIES_DB} snapshot exceeds size limit");
                }
                fchmod(&dst, FILE_MODE).context("chmod cookies snapshot")?;
                fchown(&dst, Some(uid), Some(gid)).context("chown cookies snapshot")?;
            }
            #[cfg(test)]
            BackupAttempt::Unavailable => {
                copy_bounded(db_src, &snap_fd, COOKIES_DB, uid, gid, max_bytes)
                    .context("copy cookies database")?;
                if let Some(wal_src) = wal_src {
                    copy_bounded(wal_src, &snap_fd, COOKIES_WAL, uid, gid, max_bytes)
                        .context("copy cookies WAL")?;
                }
            }
        }
        Ok(Some(snapshot))
    }

    pub fn db_path(&self) -> &Path {
        &self.db
    }
}

#[cfg(test)]
fn run_local_sqlite_backup(src: &Path, dst: &Path) -> Result<BackupAttempt> {
    let sql = sqlite_backup_sql(dst)?;
    let mut child = match Command::new("sqlite3")
        .arg("-bail")
        .arg(src)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(child) => child,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(BackupAttempt::Unavailable),
        Err(e) => return Err(e).context("spawn sqlite3 for cookie backup"),
    };
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(sql.as_bytes())
            .context("write sqlite3 backup command")?;
    }
    let out = child.wait_with_output().context("wait for sqlite3 backup")?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let last = err.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("");
        bail!(
            "sqlite3 backup failed ({}): {}",
            out.status,
            last.chars().take(200).collect::<String>()
        );
    }
    Ok(BackupAttempt::BackedUp)
}

impl Drop for CookieSnapshot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// Steps from `home` through `PROFILE_SUBDIR` with `O_NOFOLLOW` on every
/// directory component. Returns `Ok(None)` if any segment does not exist yet.
fn open_profile_dir(home: &Path) -> Result<Option<OwnedFd>> {
    let mut cur = match openat(
        CWD,
        home,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    ) {
        Ok(fd) => fd,
        Err(Errno::NOENT) => return Ok(None),
        Err(e) => return Err(e).context("open user home"),
    };
    for part in Path::new(PROFILE_SUBDIR).components() {
        let seg = part.as_os_str();
        cur = match openat(
            &cur,
            seg,
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::empty(),
        ) {
            Ok(fd) => fd,
            Err(Errno::NOENT) => return Ok(None),
            Err(e) => return Err(e).context("open browser profile folder"),
        };
    }
    Ok(Some(cur))
}

/// Opens a regular file inside `dir` without following symlinks.
fn open_regular_at(dir: &OwnedFd, name: &str) -> Result<Option<File>> {
    let fd = match openat(
        dir,
        name,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    ) {
        Ok(fd) => fd,
        Err(Errno::NOENT) => return Ok(None),
        Err(e) => return Err(e).with_context(|| format!("open {name}")),
    };
    let file = File::from(fd);
    let meta = file.metadata()?;
    if !meta.is_file() {
        bail!("expected regular file at {name}");
    }
    Ok(Some(file))
}

fn create_private_dir(tmp_root: &Path) -> Result<(PathBuf, OwnedFd)> {
    let root_fd = openat(
        CWD,
        tmp_root,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .context("open temporary root")?;
    let pid = std::process::id();
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() ^ u64::from(d.subsec_nanos()));

    for _ in 0..SNAPSHOT_DIR_TRIES {
        let seq = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let name = format!("browser-snap-{pid}-{stamp:x}-{seq}");
        match mkdirat(&root_fd, &name, DIR_MODE) {
            Ok(()) => {
                let path = tmp_root.join(&name);
                let fd = match openat(
                    &root_fd,
                    &name,
                    OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
                    Mode::empty(),
                ) {
                    Ok(fd) => fd,
                    Err(e) => {
                        let _ = fs::remove_dir(&path);
                        return Err(e).context("open snapshot directory");
                    }
                };
                if let Err(e) = fchmod(&fd, DIR_MODE) {
                    let _ = fs::remove_dir(&path);
                    return Err(e).context("chmod snapshot directory");
                }
                return Ok((path, fd));
            }
            Err(Errno::EXIST) => {}
            Err(e) => return Err(e).context("create snapshot directory"),
        }
    }
    bail!("could not allocate a private snapshot directory")
}

#[cfg(test)]
fn copy_bounded(src: File, dst_dir: &OwnedFd, name: &str, uid: u32, gid: u32, max_bytes: u64) -> Result<()> {
    if src.metadata()?.len() > max_bytes {
        bail!("{name} exceeds snapshot size limit");
    }
    let dst_fd = openat(
        dst_dir,
        name,
        OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        FILE_MODE,
    )?;
    let mut dst = File::from(dst_fd);
    fchmod(&dst, FILE_MODE)?;
    fchown(&dst, Some(uid), Some(gid))?;
    let copied = io::copy(&mut src.take(max_bytes + 1), &mut dst)?;
    if copied > max_bytes {
        bail!("{name} grew beyond snapshot size limit");
    }
    Ok(())
}

#[cfg(test)]
#[path = "browser_snapshot_tests.rs"]
mod tests;
