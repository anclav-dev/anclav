//! Staging host-cached harness artifacts in the guest so they install without
//! touching the network. Incoming chunks land in a root-owned `0o700` directory
//! under `/opt/harness/.stage` (on the root disk, avoiding small tmpfs `/run`)
//! and are verified directly from the open file descriptor, which is kept open
//! and piped straight into unpack with zero path re-open or double-hashing.
#![cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "used by the Linux-only agent loop and host tests")
)]

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use anclav_domain::{
    Digest, DigestHasher, HARNESS_ARTIFACT_MAX_BYTES, HARNESS_CHUNK_BYTES, HARNESS_ROOT, HarnessStageAnswer,
    Install, InstallStep, PlainName, progress_due,
};
use anyhow::{Context, Result, bail};
use rustix::fs::{Mode, OFlags, open as open_fd};

/// Root-owned `0o700` staging folder on the root disk (same filesystem as `/opt/harness`).
pub const HARNESS_STAGE_DIR: &str = "/opt/harness/.stage";
const MAX_INFLIGHT: usize = 2;
/// Abandoned transfers are swept after this idle window so they never leak disk space.
const TRANSFER_IDLE_TTL: Duration = Duration::from_secs(10 * 60);
const HASH_BUF_BYTES: usize = 64 * 1024;

/// Unlinks the staged file automatically when dropped so nothing leaks on error or panic.
#[derive(Debug)]
pub struct UnlinkGuard(PathBuf);

impl Drop for UnlinkGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// Verified staging FD rewound to byte 0, paired with its automatic cleanup guard.
#[derive(Debug)]
pub struct VerifiedStage {
    pub file: File,
    _guard: UnlinkGuard,
}

struct Staged {
    package: PlainName,
    version: PlainName,
    digest: Digest,
    expected_size: u64,
    written: u64,
    file: File,
    path: PathBuf,
    last_active: Instant,
    last_progress: Option<Instant>,
}

/// Active chunked host-cache uploads awaiting verification and installation.
pub struct HarnessStages {
    stage_dir: PathBuf,
    next: Mutex<u64>,
    open: Mutex<HashMap<u64, Staged>>,
}

impl Default for HarnessStages {
    fn default() -> Self {
        Self::in_dir(PathBuf::from(HARNESS_STAGE_DIR))
    }
}

impl Drop for HarnessStages {
    fn drop(&mut self) {
        let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        for (_, st) in open.drain() {
            drop(st.file);
            let _ = fs::remove_file(&st.path);
        }
    }
}

impl HarnessStages {
    pub fn in_dir(stage_dir: PathBuf) -> Self {
        let _ = fs::remove_dir_all(&stage_dir);
        Self {
            stage_dir,
            next: Mutex::new(0),
            open: Mutex::new(HashMap::new()),
        }
    }

    pub fn begin(
        &self,
        package: PlainName,
        version: PlainName,
        digest: Digest,
        size: u64,
        now: Instant,
    ) -> Result<HarnessStageAnswer> {
        if size == 0 || size > HARNESS_ARTIFACT_MAX_BYTES {
            bail!("staged artifact size out of bounds");
        }
        ensure_private_dir(&self.stage_dir)?;
        let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        sweep_expired(&mut open, now);
        if open.len() >= MAX_INFLIGHT {
            bail!("too many concurrent artifact uploads");
        }
        let mut next = self.next.lock().unwrap_or_else(PoisonError::into_inner);
        *next += 1;
        let transfer = *next;
        let path = self.stage_dir.join(format!("stage-{transfer}.part"));
        let flags = OFlags::RDWR | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW;
        let mode = Mode::RUSR | Mode::WUSR;
        let fd = open_fd(&path, flags, mode)
            .map_err(io::Error::from)
            .context("create staging file")?;
        let file = File::from(fd);
        open.insert(
            transfer,
            Staged {
                package,
                version,
                digest,
                expected_size: size,
                written: 0,
                file,
                path,
                last_active: now,
                last_progress: None,
            },
        );
        Ok(HarnessStageAnswer::Transfer { transfer })
    }

    /// Appends one chunk and optionally returns a throttled `(package, step)`
    /// progress update for the host. On any error, removes and unlinks the
    /// active transfer immediately so no staging file leaks.
    pub fn chunk(
        &self,
        transfer: u64,
        data: &[u8],
        now: Instant,
    ) -> Result<(HarnessStageAnswer, Option<(PlainName, InstallStep)>)> {
        let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        if data.len() > HARNESS_CHUNK_BYTES {
            remove_and_unlink(&mut open, transfer);
            bail!("artifact chunk too large");
        }
        let Some(st) = open.get_mut(&transfer) else {
            bail!("unknown artifact transfer");
        };
        let next_written = st.written.saturating_add(data.len() as u64);
        if next_written > st.expected_size {
            remove_and_unlink(&mut open, transfer);
            bail!("artifact upload exceeds declared size");
        }
        if let Err(e) = st.file.write_all(data) {
            remove_and_unlink(&mut open, transfer);
            return Err(e).context("write artifact chunk");
        }
        st.written = next_written;
        st.last_active = now;
        let progress = if progress_due(st.last_progress, now) || st.written == st.expected_size {
            st.last_progress = Some(now);
            Some((
                st.package.clone(),
                InstallStep::FromCache {
                    done: st.written,
                    total: st.expected_size,
                },
            ))
        } else {
            None
        };
        Ok((HarnessStageAnswer::Ack, progress))
    }

    /// Removes `transfer`, verifies that `install` matches `Begin`, hashes the
    /// already-open FD from offset 0 fail-closed, rewinds it to offset 0, and
    /// returns the open FD paired with an unlink-on-drop guard.
    pub fn finish_verified(&self, transfer: u64, install: &Install) -> Result<VerifiedStage> {
        let mut st = {
            let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
            open.remove(&transfer)
        }
        .context("unknown artifact transfer")?;

        let check = (|| -> Result<()> {
            if install.id != st.package || install.version != st.version || install.digest != st.digest {
                bail!("staged artifact does not match install plan");
            }
            if st.written != st.expected_size {
                bail!("incomplete artifact upload");
            }
            st.file.flush()?;
            st.file.seek(SeekFrom::Start(0))?;
            let mut hasher = DigestHasher::new(st.digest.clone());
            let mut buf = vec![0u8; HASH_BUF_BYTES];
            let mut total = 0u64;
            loop {
                let n = st.file.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                total = total.saturating_add(n as u64);
                if total > st.expected_size {
                    bail!("staged artifact grew past declared size");
                }
                hasher.update(&buf[..n]);
            }
            if total != st.expected_size {
                bail!("staged artifact size mismatch");
            }
            if !hasher.finish().vendor_matches {
                bail!("staged artifact digest mismatch; refused");
            }
            st.file.seek(SeekFrom::Start(0))?;
            Ok(())
        })();

        if let Err(e) = check {
            drop(st.file);
            let _ = fs::remove_file(&st.path);
            return Err(e);
        }
        Ok(VerifiedStage {
            file: st.file,
            _guard: UnlinkGuard(st.path),
        })
    }

    pub fn cancel(&self, transfer: u64) -> HarnessStageAnswer {
        let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        remove_and_unlink(&mut open, transfer);
        HarnessStageAnswer::Ack
    }
}

fn remove_and_unlink(open: &mut HashMap<u64, Staged>, transfer: u64) {
    if let Some(st) = open.remove(&transfer) {
        drop(st.file);
        let _ = fs::remove_file(&st.path);
    }
}

fn sweep_expired(open: &mut HashMap<u64, Staged>, now: Instant) {
    let expired: Vec<u64> = open
        .iter()
        .filter_map(|(&k, st)| {
            (now.saturating_duration_since(st.last_active) >= TRANSFER_IDLE_TTL).then_some(k)
        })
        .collect();
    for k in expired {
        remove_and_unlink(open, k);
    }
}

fn ensure_private_dir(dir: &Path) -> Result<()> {
    if let Some(parent) = dir.parent() {
        match fs::symlink_metadata(parent) {
            Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => {
                bail!("staging parent directory is not a real directory");
            }
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound && parent == Path::new(HARNESS_ROOT) => {
                fs::create_dir_all(parent)?;
                fs::set_permissions(parent, fs::Permissions::from_mode(0o755))?;
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                fs::create_dir_all(parent)?;
            }
            Err(e) => return Err(e.into()),
        }
    }
    match fs::DirBuilder::new().mode(0o700).create(dir) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            let meta = fs::symlink_metadata(dir)?;
            if meta.file_type().is_symlink() || !meta.is_dir() {
                bail!("staging directory is not a real directory");
            }
        }
        Err(e) => return Err(e.into()),
    }
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    Ok(())
}

#[cfg(test)]
#[path = "harness_stage_tests.rs"]
mod tests;
