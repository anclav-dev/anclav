//! Safe chunked `.xpi` browser extension staging and pure-Rust extraction for
//! `DirectHost` VPS profiles (mirrors `crates/guest-agent/src/browser_addons.rs`):
//! zero `unzip` / `sh` shell-outs, strict size/chunk/inflight bounds, verified
//! SHA-256 read back from the open staging fd, and `symlink_metadata` checks.

use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anclav_domain::{
    ADDON_BYTES_MAX, ADDON_CHUNK_BYTES, AddonAnswer, AddonAsk, AddonId, BROWSER_ADDONS_DIR, DataRefusal,
    extract_xpi, is_sha256_hex, sha256_hex,
};

const MAX_INFLIGHT: usize = 4;
const TRANSFER_IDLE_TTL: Duration = Duration::from_secs(5 * 60);

struct AddonStaging {
    id: AddonId,
    expected_size: u64,
    written: u64,
    sha256: String,
    path: PathBuf,
    file: File,
    last_active: Instant,
}

#[derive(Default)]
pub(crate) struct DirectAddons {
    next_transfer: u64,
    staging: HashMap<u64, AddonStaging>,
}

impl DirectAddons {
    pub(crate) fn handle(&mut self, home: &Path, ask: AddonAsk) -> Result<AddonAnswer, DataRefusal> {
        let now = Instant::now();
        match ask {
            AddonAsk::Begin { id, size, sha256 } => self.begin(home, id, size, sha256, now),
            AddonAsk::Chunk { transfer, bytes } => self.chunk(transfer, &bytes.0, now),
            AddonAsk::Cancel { transfer } => Ok(self.cancel(transfer)),
            AddonAsk::Finish { transfer } => self.finish(home, transfer),
            AddonAsk::Remove { id } => {
                remove_addon(home, &id).map_err(|_| DataRefusal::Failed)?;
                Ok(AddonAnswer::Done)
            }
        }
    }

    fn begin(
        &mut self,
        home: &Path,
        id: AddonId,
        size: u64,
        sha256: String,
        now: Instant,
    ) -> Result<AddonAnswer, DataRefusal> {
        if size == 0 || size > ADDON_BYTES_MAX as u64 || !is_sha256_hex(&sha256) {
            return Err(DataRefusal::Failed);
        }
        sweep_expired(&mut self.staging, now);
        if self.staging.len() >= MAX_INFLIGHT {
            return Err(DataRefusal::Failed);
        }
        let base_dir = ensure_addons_dir(home).map_err(|_| DataRefusal::Failed)?;
        self.next_transfer = self.next_transfer.saturating_add(1);
        let transfer = self.next_transfer;
        let path = base_dir.join(format!(".stage-{transfer}.xpi"));
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)
            .map_err(|_| DataRefusal::Failed)?;
        self.staging.insert(
            transfer,
            AddonStaging {
                id,
                expected_size: size,
                written: 0,
                sha256,
                path,
                file,
                last_active: now,
            },
        );
        Ok(AddonAnswer::Transfer { transfer })
    }

    fn chunk(&mut self, transfer: u64, data: &[u8], now: Instant) -> Result<AddonAnswer, DataRefusal> {
        if data.len() > ADDON_CHUNK_BYTES {
            return Err(DataRefusal::Failed);
        }
        let st = self.staging.get_mut(&transfer).ok_or(DataRefusal::Failed)?;
        let next_written = st.written.saturating_add(data.len() as u64);
        if next_written > st.expected_size {
            return Err(DataRefusal::Failed);
        }
        st.file.write_all(data).map_err(|_| DataRefusal::Failed)?;
        st.written = next_written;
        st.last_active = now;
        Ok(AddonAnswer::Done)
    }

    fn cancel(&mut self, transfer: u64) -> AddonAnswer {
        if let Some(st) = self.staging.remove(&transfer) {
            drop(st.file);
            let _ = fs::remove_file(&st.path);
        }
        AddonAnswer::Done
    }

    fn finish(&mut self, home: &Path, transfer: u64) -> Result<AddonAnswer, DataRefusal> {
        let mut st = self.staging.remove(&transfer).ok_or(DataRefusal::Failed)?;
        let verified = (|| -> io::Result<(AddonId, Vec<u8>)> {
            if st.written != st.expected_size {
                return Err(io::Error::new(io::ErrorKind::InvalidData, "incomplete upload"));
            }
            st.file.flush()?;
            st.file.seek(SeekFrom::Start(0))?;
            let cap = usize::try_from(st.expected_size).unwrap_or(0);
            let mut bytes = Vec::with_capacity(cap);
            Read::by_ref(&mut st.file)
                .take(ADDON_BYTES_MAX as u64 + 1)
                .read_to_end(&mut bytes)?;
            if bytes.len() as u64 != st.expected_size || sha256_hex(&bytes) != st.sha256 {
                return Err(io::Error::new(io::ErrorKind::InvalidData, "sha256 mismatch"));
            }
            Ok((st.id, bytes))
        })();
        drop(st.file);
        let _ = fs::remove_file(&st.path);
        let (id, bytes) = verified.map_err(|_| DataRefusal::Failed)?;
        unpack_addon(home, &id, &bytes).map_err(|_| DataRefusal::Failed)?;
        Ok(AddonAnswer::Done)
    }
}

fn sweep_expired(open: &mut HashMap<u64, AddonStaging>, now: Instant) {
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

fn unpack_addon(home: &Path, id: &AddonId, archive: &[u8]) -> io::Result<()> {
    let base_dir = ensure_addons_dir(home)?;
    let unpack_dir = base_dir.join(format!(".unpack-{}", id.as_str()));
    remove_path_if_present(&unpack_dir)?;
    fs::create_dir(&unpack_dir)?;
    fs::set_permissions(&unpack_dir, fs::Permissions::from_mode(0o755))?;
    let extract_res = extract_xpi(archive, |rel, data| -> io::Result<()> {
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
            return Err(io::Error::new(io::ErrorKind::InvalidData, e.to_string()));
        }
    }
    let target = base_dir.join(id.as_str());
    remove_path_if_present(&target)?;
    fs::rename(&unpack_dir, &target)
}

fn remove_addon(home: &Path, id: &AddonId) -> io::Result<()> {
    let mut dir = home.to_owned();
    for part in Path::new(BROWSER_ADDONS_DIR).components() {
        dir.push(part);
        match fs::symlink_metadata(&dir) {
            Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "symlink component",
                ));
            }
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e),
        }
    }
    remove_path_if_present(&dir.join(id.as_str()))
}

fn ensure_addons_dir(home: &Path) -> io::Result<PathBuf> {
    let mut dir = home.to_owned();
    for part in Path::new(BROWSER_ADDONS_DIR).components() {
        dir.push(part);
        match fs::symlink_metadata(&dir) {
            Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "symlink component",
                ));
            }
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                fs::create_dir(&dir)?;
                fs::set_permissions(&dir, fs::Permissions::from_mode(0o755))?;
            }
            Err(e) => return Err(e),
        }
    }
    Ok(dir)
}

fn write_extracted_file(root: &Path, rel: &str, data: &[u8]) -> io::Result<()> {
    let mut cur = root.to_owned();
    let parts: Vec<&str> = rel.split('/').collect();
    for dir in &parts[..parts.len().saturating_sub(1)] {
        cur.push(dir);
        match fs::symlink_metadata(&cur) {
            Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "symlink in archive",
                ));
            }
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                fs::create_dir(&cur)?;
                fs::set_permissions(&cur, fs::Permissions::from_mode(0o755))?;
            }
            Err(e) => return Err(e),
        }
    }
    let file_path = cur.join(parts.last().copied().unwrap_or_default());
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o644)
        .open(&file_path)?;
    f.write_all(data)
}

fn remove_path_if_present(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => fs::remove_file(path),
        Ok(_) => fs::remove_dir_all(path),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
#[path = "direct_browser_addons_tests.rs"]
mod tests;
