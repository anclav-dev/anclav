//! Installs and removes unpacked browser extensions under the profile user's
//! `~/.local/share/browser-addons/<id>/` while the browser is closed.
//!
//! Incoming `.xpi` chunks are staged inside a root-owned `0o700` directory and
//! verified by reading back from the already-open file descriptor (never
//! re-opened by path). Unpacking (`Finish`) and deletion (`Remove`) run in an
//! unprivileged child spawned via [`AsUser::this`], so the kernel enforces
//! `uid:gid` permissions with zero root `chown` or root deletions in user dirs.
#![cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "used by the Linux-only agent loop and host tests")
)]

use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use anclav_domain::{
    ADDON_BYTES_MAX, ADDON_CHUNK_BYTES, AddonAnswer, AddonId, BROWSER_ADDONS_DIR, extract_xpi, is_sha256_hex,
    sha256_hex,
};
use anyhow::{Context, Result, bail};

#[cfg(target_os = "linux")]
use anclav_domain::{AddonAsk, DataRefusal};

#[cfg(target_os = "linux")]
use crate::as_user::AsUser;
#[cfg(target_os = "linux")]
use crate::browser::Browser;
#[cfg(target_os = "linux")]
use crate::browser_data::Refused;
#[cfg(target_os = "linux")]
use crate::work::{Deadline, output_by};

/// Root-owned `0o700` staging directory for incoming `.xpi` chunks.
pub const ADDON_STAGE_DIR: &str = "/run/browser/addon-stage";
/// Subcommand arguments for the unprivileged `AsUser` child processes.
pub const ADDON_UNPACK_ARG: &str = "browser-addon-unpack";
pub const ADDON_REMOVE_ARG: &str = "browser-addon-remove";

const MAX_INFLIGHT: usize = 4;
/// Idle transfers older than this are swept so abandoned uploads never exhaust slots.
const TRANSFER_IDLE_TTL: Duration = Duration::from_secs(5 * 60);

struct Staging {
    id: AddonId,
    expected_size: u64,
    written: u64,
    sha256: String,
    file: File,
    path: PathBuf,
    last_active: Instant,
}

/// Active chunked `.xpi` uploads staged in a root-owned `0o700` directory.
pub struct AddonTransfers {
    stage_dir: PathBuf,
    next: Mutex<u64>,
    open: Mutex<HashMap<u64, Staging>>,
}

impl Default for AddonTransfers {
    fn default() -> Self {
        Self::in_dir(PathBuf::from(ADDON_STAGE_DIR))
    }
}

impl AddonTransfers {
    pub fn in_dir(stage_dir: PathBuf) -> Self {
        let _ = fs::remove_dir_all(&stage_dir);
        Self {
            stage_dir,
            next: Mutex::new(0),
            open: Mutex::new(HashMap::new()),
        }
    }

    /// Handles one host ask on the browser lane while the browser is closed.
    #[cfg(target_os = "linux")]
    pub fn work(
        &self,
        browser: &Browser,
        as_user: &AsUser,
        ask: AddonAsk,
        deadline: &Deadline,
    ) -> Result<AddonAnswer> {
        browser
            .closed(|_, _| match ask {
                AddonAsk::Begin { id, size, sha256 } => self.begin(id, size, sha256, Instant::now()),
                AddonAsk::Chunk { transfer, bytes } => self.chunk(transfer, &bytes.0, Instant::now()),
                AddonAsk::Cancel { transfer } => Ok(self.cancel(transfer)),
                AddonAsk::Finish { transfer } => {
                    let (id, bytes) = self.take_verified(transfer)?;
                    run_as_user(as_user, [ADDON_UNPACK_ARG, id.as_str()], Some(bytes), deadline)?;
                    Ok(AddonAnswer::Done)
                }
                AddonAsk::Remove { id } => {
                    run_as_user(as_user, [ADDON_REMOVE_ARG, id.as_str()], None, deadline)?;
                    Ok(AddonAnswer::Done)
                }
            })
            .ok_or(Refused(DataRefusal::BrowserRunning))?
    }

    pub fn begin(&self, id: AddonId, size: u64, sha256: String, now: Instant) -> Result<AddonAnswer> {
        if size == 0 || size > ADDON_BYTES_MAX as u64 {
            bail!("extension archive size out of bounds");
        }
        if !is_sha256_hex(&sha256) {
            bail!("invalid sha256");
        }
        ensure_stage_dir(&self.stage_dir)?;
        let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        sweep_expired(&mut open, now);
        if open.len() >= MAX_INFLIGHT {
            bail!("too many concurrent extension uploads");
        }
        let mut next = self.next.lock().unwrap_or_else(PoisonError::into_inner);
        *next += 1;
        let transfer = *next;
        let path = self.stage_dir.join(format!("stage-{transfer}.xpi"));
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)
            .context("create staging archive")?;
        open.insert(
            transfer,
            Staging {
                id,
                expected_size: size,
                written: 0,
                sha256,
                file,
                path,
                last_active: now,
            },
        );
        Ok(AddonAnswer::Transfer { transfer })
    }

    pub fn chunk(&self, transfer: u64, data: &[u8], now: Instant) -> Result<AddonAnswer> {
        if data.len() > ADDON_CHUNK_BYTES {
            bail!("extension chunk too large");
        }
        let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(st) = open.get_mut(&transfer) else {
            bail!("unknown extension transfer");
        };
        let next_written = st.written.saturating_add(data.len() as u64);
        if next_written > st.expected_size {
            bail!("extension upload exceeds declared size");
        }
        st.file.write_all(data).context("write extension chunk")?;
        st.written = next_written;
        st.last_active = now;
        Ok(AddonAnswer::Done)
    }

    /// Removes `transfer`, reads the staged bytes back from the open file
    /// descriptor, verifies size and SHA-256, and unlinks the staging file.
    pub fn take_verified(&self, transfer: u64) -> Result<(AddonId, Vec<u8>)> {
        let mut st = {
            let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
            open.remove(&transfer)
        }
        .context("unknown extension transfer")?;
        let outcome = (|| -> Result<(AddonId, Vec<u8>)> {
            if st.written != st.expected_size {
                bail!("incomplete extension upload");
            }
            st.file.flush()?;
            st.file.seek(SeekFrom::Start(0))?;
            let mut bytes = Vec::with_capacity(usize::try_from(st.expected_size).unwrap_or(0));
            Read::by_ref(&mut st.file)
                .take(ADDON_BYTES_MAX as u64 + 1)
                .read_to_end(&mut bytes)
                .context("read staged extension")?;
            if bytes.len() as u64 != st.expected_size {
                bail!("staged extension size mismatch");
            }
            if sha256_hex(&bytes) != st.sha256 {
                bail!("extension sha256 mismatch");
            }
            Ok((st.id, bytes))
        })();
        drop(st.file);
        let _ = fs::remove_file(&st.path);
        outcome
    }

    pub fn cancel(&self, transfer: u64) -> AddonAnswer {
        let removed = {
            let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
            open.remove(&transfer)
        };
        if let Some(st) = removed {
            drop(st.file);
            let _ = fs::remove_file(&st.path);
        }
        AddonAnswer::Done
    }
}

fn sweep_expired(open: &mut HashMap<u64, Staging>, now: Instant) {
    let expired: Vec<u64> = open
        .iter()
        .filter_map(|(&k, st)| {
            (now.saturating_duration_since(st.last_active) >= TRANSFER_IDLE_TTL).then_some(k)
        })
        .collect();
    for k in expired {
        if let Some(st) = open.remove(&k) {
            drop(st.file);
            let _ = fs::remove_file(&st.path);
        }
    }
}

fn ensure_stage_dir(dir: &Path) -> Result<()> {
    fs::create_dir_all(dir)?;
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    Ok(())
}

#[cfg(target_os = "linux")]
fn run_as_user<const N: usize>(
    as_user: &AsUser,
    args: [&str; N],
    input: Option<Vec<u8>>,
    deadline: &Deadline,
) -> Result<()> {
    let mut cmd = as_user.this(args);
    let out = output_by(&mut cmd, input, deadline).context("run browser addon worker")?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let last = err.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("");
        bail!("addon worker failed ({}): {}", out.status, last);
    }
    Ok(())
}

/// Child entrypoint (`AsUser`): reads verified `.xpi` bytes from stdin and unpacks them.
pub fn serve_unpack(id: &str) -> Result<()> {
    let id = AddonId::try_from(id)?;
    let home = std::env::var_os("HOME").map(PathBuf::from).context("HOME")?;
    let mut bytes = Vec::new();
    io::stdin()
        .take(ADDON_BYTES_MAX as u64 + 1)
        .read_to_end(&mut bytes)?;
    unpack_as_user(&home, &id, &bytes)
}

/// Child entrypoint (`AsUser`): removes `~/.local/share/browser-addons/<id>`.
pub fn serve_remove(id: &str) -> Result<()> {
    let id = AddonId::try_from(id)?;
    let home = std::env::var_os("HOME").map(PathBuf::from).context("HOME")?;
    remove_as_user(&home, &id)
}

/// Unpacks `archive` into `<home>/.local/share/browser-addons/<id>` running as
/// the profile user. Uses `symlink_metadata` everywhere so dangling symlinks
/// are replaced and symlinked parent folders are refused.
pub fn unpack_as_user(home: &Path, id: &AddonId, archive: &[u8]) -> Result<()> {
    let base_dir = ensure_user_addons_dir(home)?;
    let unpack_dir = base_dir.join(format!(".unpack-{}", id.as_str()));
    remove_path_if_present(&unpack_dir)?;
    fs::create_dir(&unpack_dir)?;
    fs::set_permissions(&unpack_dir, fs::Permissions::from_mode(0o755))?;
    let extract_res = extract_xpi(archive, |rel, data| -> Result<()> {
        write_extracted_file(&unpack_dir, rel, data)
    });
    match extract_res {
        Ok(Ok(())) => {}
        Ok(Err(e)) => {
            let _ = remove_path_if_present(&unpack_dir);
            return Err(e);
        }
        Err(e) => {
            let _ = remove_path_if_present(&unpack_dir);
            return Err(e.into());
        }
    }
    let target = base_dir.join(id.as_str());
    remove_path_if_present(&target)?;
    fs::rename(&unpack_dir, &target).context("move unpacked extension into place")?;
    Ok(())
}

/// Removes `<home>/.local/share/browser-addons/<id>` running as the profile user.
pub fn remove_as_user(home: &Path, id: &AddonId) -> Result<()> {
    let base_dir = check_existing_user_addons_dir(home)?;
    let Some(base) = base_dir else {
        return Ok(());
    };
    remove_path_if_present(&base.join(id.as_str()))
}

fn write_extracted_file(root: &Path, rel: &str, data: &[u8]) -> Result<()> {
    let mut cur = root.to_owned();
    let parts: Vec<&str> = rel.split('/').collect();
    for dir in &parts[..parts.len().saturating_sub(1)] {
        cur.push(dir);
        match fs::symlink_metadata(&cur) {
            Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => {
                bail!("unexpected non-directory or symlink while unpacking");
            }
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                fs::create_dir(&cur)?;
                fs::set_permissions(&cur, fs::Permissions::from_mode(0o755))?;
            }
            Err(e) => return Err(e.into()),
        }
    }
    let file_path = cur.join(parts.last().copied().unwrap_or_default());
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o644)
        .open(&file_path)?;
    f.write_all(data)?;
    Ok(())
}

fn ensure_user_addons_dir(home: &Path) -> Result<PathBuf> {
    let mut dir = home.to_owned();
    for part in Path::new(BROWSER_ADDONS_DIR).components() {
        dir.push(part);
        match fs::symlink_metadata(&dir) {
            Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => {
                bail!("addons directory component is not a real directory");
            }
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                fs::create_dir(&dir)?;
                fs::set_permissions(&dir, fs::Permissions::from_mode(0o755))?;
            }
            Err(e) => return Err(e.into()),
        }
    }
    Ok(dir)
}

fn check_existing_user_addons_dir(home: &Path) -> Result<Option<PathBuf>> {
    let mut dir = home.to_owned();
    for part in Path::new(BROWSER_ADDONS_DIR).components() {
        dir.push(part);
        match fs::symlink_metadata(&dir) {
            Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => {
                bail!("addons directory component is not a real directory");
            }
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        }
    }
    Ok(Some(dir))
}

/// Removes a file, directory, or symlink (including a dangling symlink) if present.
fn remove_path_if_present(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => fs::remove_file(path)?,
        Ok(_) => fs::remove_dir_all(path)?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    Ok(())
}

#[cfg(test)]
#[path = "browser_addons_tests.rs"]
mod tests;
