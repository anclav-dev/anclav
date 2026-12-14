//! Low-level `O_NOFOLLOW`, atomic `0o600` temp+rename, and streaming digest
//! helpers for [`super::FsHarnessCache`].

use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use anclav_app::CachedArtifact;
use anclav_domain::{
    CachedHarnessManifest, Digest, DigestHasher, HARNESS_ARTIFACT_MAX_BYTES,
    HARNESS_CACHE_MANIFEST_MAX_BYTES, HarnessCacheError, HarnessCacheKey, HashedDigests,
};
use rustix::fs::{Mode, OFlags, open as open_fd};

use crate::json::{PRIVATE_DIR, PRIVATE_FILE};

use super::HarnessCacheFsError;

pub(super) const ARTIFACT_FILE: &str = "artifact";
pub(super) const MANIFEST_FILE: &str = "manifest.json";
const IO_BUF_BYTES: usize = 64 * 1024;

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

pub(super) enum ReadFail {
    Corrupt,
    Io(io::Error),
}

pub(super) fn verify_and_open(
    dir: &Path,
    key: &HarnessCacheKey,
    expected: &Digest,
) -> Result<CachedArtifact, ReadFail> {
    let manifest = read_manifest(&dir.join(MANIFEST_FILE)).ok_or(ReadFail::Corrupt)?;
    if !manifest.matches(key, expected) {
        return Err(ReadFail::Corrupt);
    }
    let mut file = open_regular_nofollow(&dir.join(ARTIFACT_FILE))?;
    let meta = file.metadata().map_err(ReadFail::Io)?;
    if !meta.is_file() || meta.len() != manifest.size {
        return Err(ReadFail::Corrupt);
    }
    let mut hasher = DigestHasher::new(expected.clone());
    let mut buf = vec![0u8; IO_BUF_BYTES];
    let mut total = 0u64;
    loop {
        let n = file.read(&mut buf).map_err(ReadFail::Io)?;
        if n == 0 {
            break;
        }
        total = total.saturating_add(n as u64);
        if total > manifest.size {
            return Err(ReadFail::Corrupt);
        }
        hasher.update(&buf[..n]);
    }
    if total != manifest.size {
        return Err(ReadFail::Corrupt);
    }
    let digests = hasher.finish();
    if digests.sha256 != manifest.sha256 || !digests.vendor_matches {
        return Err(ReadFail::Corrupt);
    }
    file.seek(SeekFrom::Start(0)).map_err(ReadFail::Io)?;
    Ok(CachedArtifact {
        manifest,
        reader: Box::new(file),
    })
}

pub(super) fn write_verified_stream(
    dir: &Path,
    dest: &Path,
    expected: &Digest,
    source: &mut dyn Read,
) -> Result<(u64, HashedDigests), HarnessCacheFsError> {
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = dir.join(format!(".artifact.{}.{seq}.tmp", std::process::id()));
    let flags = OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW;
    let mode = Mode::RUSR | Mode::WUSR;
    let fd = open_fd(&tmp, flags, mode).map_err(io::Error::from)?;
    let mut file = File::from(fd);

    let streamed = (|| -> Result<(u64, HashedDigests), HarnessCacheFsError> {
        let mut hasher = DigestHasher::new(expected.clone());
        let mut buf = vec![0u8; IO_BUF_BYTES];
        let mut total = 0u64;
        loop {
            let n = source.read(&mut buf)?;
            if n == 0 {
                break;
            }
            total = total.saturating_add(n as u64);
            if total > HARNESS_ARTIFACT_MAX_BYTES {
                return Err(HarnessCacheError::BadSize.into());
            }
            hasher.update(&buf[..n]);
            file.write_all(&buf[..n])?;
        }
        if total == 0 {
            return Err(HarnessCacheError::BadSize.into());
        }
        let digests = hasher.finish();
        if !digests.vendor_matches {
            return Err(HarnessCacheError::DigestMismatch.into());
        }
        file.sync_all()?;
        file.set_permissions(fs::Permissions::from_mode(PRIVATE_FILE))?;
        Ok((total, digests))
    })();
    drop(file);

    match streamed {
        Ok(res) => {
            if let Err(e) = fs::rename(&tmp, dest) {
                let _ = fs::remove_file(&tmp);
                return Err(e.into());
            }
            Ok(res)
        }
        Err(e) => {
            let _ = fs::remove_file(&tmp);
            Err(e)
        }
    }
}

pub(super) fn write_atomic_private(dir: &Path, dest: &Path, bytes: &[u8]) -> Result<(), HarnessCacheFsError> {
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = dir.join(format!(".manifest.{}.{seq}.tmp", std::process::id()));
    let flags = OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW;
    let mode = Mode::RUSR | Mode::WUSR;
    let fd = open_fd(&tmp, flags, mode).map_err(io::Error::from)?;
    let mut file = File::from(fd);
    let written = (|| -> io::Result<()> {
        file.write_all(bytes)?;
        file.sync_all()?;
        file.set_permissions(fs::Permissions::from_mode(PRIVATE_FILE))?;
        Ok(())
    })();
    drop(file);
    if let Err(e) = written {
        let _ = fs::remove_file(&tmp);
        return Err(e.into());
    }
    if let Err(e) = fs::rename(&tmp, dest) {
        let _ = fs::remove_file(&tmp);
        return Err(e.into());
    }
    Ok(())
}

pub(super) fn read_entry_manifest_if_intact(dir: &Path) -> Option<CachedHarnessManifest> {
    let manifest = read_manifest(&dir.join(MANIFEST_FILE))?;
    let artifact = open_regular_nofollow(&dir.join(ARTIFACT_FILE)).ok()?;
    let meta = artifact.metadata().ok()?;
    if !meta.is_file() || meta.len() != manifest.size {
        return None;
    }
    Some(manifest)
}

fn read_manifest(path: &Path) -> Option<CachedHarnessManifest> {
    let file = open_regular_nofollow(path).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() || meta.len() > HARNESS_CACHE_MANIFEST_MAX_BYTES as u64 {
        return None;
    }
    let mut buf = Vec::new();
    file.take(HARNESS_CACHE_MANIFEST_MAX_BYTES as u64 + 1)
        .read_to_end(&mut buf)
        .ok()?;
    if buf.len() > HARNESS_CACHE_MANIFEST_MAX_BYTES {
        return None;
    }
    let manifest: CachedHarnessManifest = serde_json::from_slice(&buf).ok()?;
    manifest.validate().ok()?;
    Some(manifest)
}

fn open_regular_nofollow(path: &Path) -> Result<File, ReadFail> {
    match open_fd(path, OFlags::RDONLY | OFlags::NOFOLLOW, Mode::empty()) {
        Ok(fd) => Ok(File::from(fd)),
        Err(e) if e == rustix::io::Errno::NOENT || e == rustix::io::Errno::LOOP => Err(ReadFail::Corrupt),
        Err(e) => Err(ReadFail::Io(io::Error::from(e))),
    }
}

pub(super) fn prune_siblings(arch_dir: &Path, keep_version: &str) {
    let Ok(entries) = fs::read_dir(arch_dir) else {
        return;
    };
    for entry in entries.flatten() {
        if entry.file_name() != keep_version {
            remove_path_nofollow(&entry.path());
        }
    }
}

pub(super) fn remove_path_nofollow(path: &Path) {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => {
            let _ = fs::remove_file(path);
        }
        Ok(_) => {
            let _ = fs::remove_dir_all(path);
        }
        Err(_) => {}
    }
}

/// Walks components from `root` to `target`. Unlinks the FIRST symlink
/// component encountered without ever traversing through it, preventing
/// deletions outside `root`.
pub(super) fn remove_corrupt_chain(root: &Path, target: &Path) {
    let Ok(rel) = target.strip_prefix(root) else {
        return;
    };
    let mut cur = root.to_owned();
    for comp in rel.components() {
        cur.push(comp);
        match fs::symlink_metadata(&cur) {
            Ok(meta) if meta.file_type().is_symlink() => {
                let _ = fs::remove_file(&cur);
                return;
            }
            Ok(_) => {}
            Err(_) => return,
        }
    }
    remove_path_nofollow(target);
}

pub(super) fn ensure_private_dir(dir: &Path) -> io::Result<()> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(PRIVATE_DIR)
        .create(dir)?;
    fs::set_permissions(dir, fs::Permissions::from_mode(PRIVATE_DIR))
}

pub(super) fn ensure_dir_chain(root: &Path, leaf: &Path) -> Result<(), HarnessCacheFsError> {
    ensure_private_dir(root)?;
    let rel = leaf
        .strip_prefix(root)
        .map_err(|_| HarnessCacheError::BadSegment(leaf.display().to_string()))?;
    let mut cur = root.to_owned();
    for comp in rel.components() {
        cur.push(comp);
        match fs::symlink_metadata(&cur) {
            Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => {
                return Err(HarnessCacheFsError::Symlink(cur));
            }
            Ok(_) => fs::set_permissions(&cur, fs::Permissions::from_mode(PRIVATE_DIR))?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => ensure_private_dir(&cur)?,
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}

pub(super) fn path_chain_safe(root: &Path, leaf: &Path) -> bool {
    let Ok(rel) = leaf.strip_prefix(root) else {
        return false;
    };
    let mut cur = root.to_owned();
    for comp in rel.components() {
        cur.push(comp);
        match fs::symlink_metadata(&cur) {
            Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => return false,
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => return true,
            Err(_) => return false,
        }
    }
    true
}

pub(super) fn exists_real_dir(dir: &Path) -> Result<bool, HarnessCacheFsError> {
    match fs::symlink_metadata(dir) {
        Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => {
            Err(HarnessCacheFsError::Symlink(dir.to_owned()))
        }
        Ok(_) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

pub(super) fn read_real_dirs(dir: &Path) -> Result<Vec<(String, PathBuf)>, HarnessCacheFsError> {
    let mut out = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        let path = entry.path();
        if let Ok(meta) = fs::symlink_metadata(&path)
            && !meta.file_type().is_symlink()
            && meta.is_dir()
        {
            out.push((name, path));
        }
    }
    Ok(out)
}
