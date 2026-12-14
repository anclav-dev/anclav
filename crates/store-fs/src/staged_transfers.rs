//! Encrypted local storage for staged browser session transfers (`pending-transfers/`):
//! mode 0700 directory (excluded from backups), mode 0600 `XChaCha20-Poly1305` files
//! bound via AAD to `(magic = "ANCLTRN1", version = 1, transfer_id)`, atomic temp+rename
//! writes, `O_NOFOLLOW` reads, strict 1 MiB plaintext cap, max 16 pending files,
//! automatic 15-minute TTL cleanup, and fail-closed deletion of legacy plaintext files.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use anclav_app::{STAGED_TRANSFERS_MAX, StagedTransfer, is_staged_expired, is_valid_transfer_id};
use rustix::fs::{Mode, OFlags, open as open_fd};
use thiserror::Error;
use zeroize::Zeroizing;

use crate::backup;
use crate::json::{PRIVATE_DIR, PRIVATE_FILE};
use crate::staged_transfers_crypto::{
    OVERHEAD_BYTES, StagedTransferKey, StagedTransferKeyProvider, best_effort_zero_file, encrypt_transfer,
    has_magic,
};

#[path = "staged_transfers_serde.rs"]
mod wire;

use wire::{DecodeError, StoredTransfer, decode_encrypted};

/// Maximum allowed plaintext JSON size for a single staged transfer (1 MiB).
pub const MAX_STAGED_FILE_BYTES: usize = 1 << 20;
const MAX_STAGED_CIPHERTEXT_BYTES: usize = MAX_STAGED_FILE_BYTES + OVERHEAD_BYTES;
const FILE_EXT: &str = ".enc";
const LEGACY_FILE_EXT: &str = ".json";
static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Error)]
pub enum StagedTransferStoreError {
    #[error("invalid staged transfer identifier")]
    InvalidId,
    #[error("staged transfer exceeds {} MiB limit", MAX_STAGED_FILE_BYTES >> 20)]
    FileTooLarge,
    #[error("refused symlink in staged transfers directory: {0}")]
    Symlink(PathBuf),
    #[error("corrupt staged transfer")]
    Corrupt,
    #[error("staged transfer encryption key unavailable")]
    KeyUnavailable,
    #[error(transparent)]
    Io(#[from] io::Error),
}

/// Filesystem adapter managing encrypted blobs in `ANCLAV_HOME/pending-transfers/`.
#[derive(Debug, Clone)]
pub struct FsStagedTransferStore {
    dir: PathBuf,
    keys: Arc<dyn StagedTransferKeyProvider>,
}

impl FsStagedTransferStore {
    pub fn new(dir: impl Into<PathBuf>, keys: impl StagedTransferKeyProvider + 'static) -> Self {
        Self {
            dir: dir.into(),
            keys: Arc::new(keys),
        }
    }

    /// Convenience constructor bound to a fixed [`StagedTransferKey`].
    pub fn with_key(dir: impl Into<PathBuf>, key: StagedTransferKey) -> Self {
        Self::new(dir, key)
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Encrypts and saves `staged` atomically with mode 0600, pruning expired/legacy
    /// files and enforcing the maximum pending count.
    pub fn save(&self, staged: &StagedTransfer) -> Result<(), StagedTransferStoreError> {
        self.save_at(staged, now_unix())
    }

    pub fn save_at(&self, staged: &StagedTransfer, now: u64) -> Result<(), StagedTransferStoreError> {
        if !is_valid_transfer_id(&staged.id) {
            return Err(StagedTransferStoreError::InvalidId);
        }
        self.ensure_dir()?;
        let plaintext = Zeroizing::new(
            serde_json::to_vec(&StoredTransfer::from(staged))
                .map_err(|_| StagedTransferStoreError::Corrupt)?,
        );
        if plaintext.len() > MAX_STAGED_FILE_BYTES {
            return Err(StagedTransferStoreError::FileTooLarge);
        }
        let key = self.load_key()?;
        let ciphertext =
            encrypt_transfer(&key, &staged.id, &plaintext).map_err(|()| StagedTransferStoreError::Corrupt)?;
        let mut live = self.list_at(now)?;
        live.retain(|item| item.id != staged.id);
        while live.len() >= STAGED_TRANSFERS_MAX {
            if let Some(oldest) = live.pop() {
                let _ = self.delete(&oldest.id);
            }
        }
        let _ = secure_remove_regular_file(&self.legacy_path_for(&staged.id));
        let dest = self.path_for(&staged.id);
        write_atomic_private(&self.dir, &dest, &ciphertext)
    }

    /// Loads one non-expired staged transfer by ID, securely deleting any legacy
    /// plaintext file and removing expired blobs immediately.
    pub fn get(&self, id: &str) -> Result<Option<StagedTransfer>, StagedTransferStoreError> {
        self.get_at(id, now_unix())
    }

    pub fn get_at(&self, id: &str, now: u64) -> Result<Option<StagedTransfer>, StagedTransferStoreError> {
        if !is_valid_transfer_id(id) {
            return Err(StagedTransferStoreError::InvalidId);
        }
        if !self.check_existing_dir()? {
            return Ok(None);
        }
        let _ = secure_remove_regular_file(&self.legacy_path_for(id));
        let path = self.path_for(id);
        let Some(raw) = read_raw_file(&path)? else {
            return Ok(None);
        };
        if !has_magic(&raw.bytes) {
            let _ = secure_remove_regular_file(&path);
            return Err(StagedTransferStoreError::Corrupt);
        }
        let mut key = self.load_key()?;
        let mut reloaded = false;
        let transfer = self
            .decode_with_retry(&mut key, &mut reloaded, id, &raw.bytes)?
            .map_err(|_| StagedTransferStoreError::Corrupt)?;
        if transfer.id != id || is_staged_expired(transfer.created_at_unix, now) {
            let _ = secure_remove_regular_file(&path);
            return Ok(None);
        }
        Ok(Some(transfer))
    }

    /// Lists all non-expired staged transfers newest-first, securely deleting
    /// legacy unencrypted files and expired blobs. Never reads the encryption
    /// key when no encrypted files exist.
    pub fn list(&self) -> Result<Vec<StagedTransfer>, StagedTransferStoreError> {
        self.list_at(now_unix())
    }

    pub fn list_at(&self, now: u64) -> Result<Vec<StagedTransfer>, StagedTransferStoreError> {
        if !self.check_existing_dir()? {
            return Ok(Vec::new());
        }
        let mut candidates = Vec::new();
        for entry in fs::read_dir(&self.dir)? {
            let entry = entry?;
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            let path = entry.path();
            if name.ends_with(LEGACY_FILE_EXT) {
                let _ = secure_remove_regular_file(&path);
                continue;
            }
            let Some(stem) = name.strip_suffix(FILE_EXT) else {
                continue;
            };
            if is_valid_transfer_id(stem) {
                candidates.push((stem.to_owned(), path));
            }
        }
        if candidates.is_empty() {
            return Ok(Vec::new());
        }
        let mut key = self.load_key()?;
        let mut reloaded = false;
        let mut out = Vec::new();
        for (stem, path) in candidates {
            let Ok(Some(raw)) = read_raw_file(&path) else {
                continue;
            };
            if !has_magic(&raw.bytes) {
                let _ = secure_remove_regular_file(&path);
                continue;
            }
            let Ok(decoded) = self.decode_with_retry(&mut key, &mut reloaded, &stem, &raw.bytes) else {
                continue;
            };
            match decoded {
                Ok(item) if item.id == stem && !is_staged_expired(item.created_at_unix, now) => {
                    out.push(item);
                }
                Ok(_) => {
                    let _ = secure_remove_regular_file(&path);
                }
                Err(_) if raw.mtime_unix.is_some_and(|m| is_staged_expired(m, now)) => {
                    let _ = secure_remove_regular_file(&path);
                }
                Err(_) => {}
            }
        }
        out.sort_by(|a, b| {
            b.created_at_unix
                .cmp(&a.created_at_unix)
                .then_with(|| a.id.cmp(&b.id))
        });
        Ok(out)
    }

    /// Updates `preferred_profile_id` on an existing live staged transfer.
    pub fn set_preferred_profile(
        &self,
        id: &str,
        profile_id: Option<String>,
    ) -> Result<Option<StagedTransfer>, StagedTransferStoreError> {
        let Some(mut transfer) = self.get(id)? else {
            return Ok(None);
        };
        transfer.preferred_profile_id = profile_id;
        self.save(&transfer)?;
        Ok(Some(transfer))
    }

    /// Immediately removes one staged transfer file (and any legacy `.json`) if present.
    pub fn delete(&self, id: &str) -> Result<(), StagedTransferStoreError> {
        if !is_valid_transfer_id(id) {
            return Err(StagedTransferStoreError::InvalidId);
        }
        if !self.check_existing_dir()? {
            return Ok(());
        }
        let _ = secure_remove_regular_file(&self.legacy_path_for(id));
        secure_remove_regular_file(&self.path_for(id))
    }

    fn load_key(&self) -> Result<StagedTransferKey, StagedTransferStoreError> {
        self.keys
            .staged_transfer_key()
            .map_err(|_| StagedTransferStoreError::KeyUnavailable)
    }

    fn reload_key(&self) -> Result<Option<StagedTransferKey>, StagedTransferStoreError> {
        self.keys
            .reload_staged_transfer_key()
            .map_err(|_| StagedTransferStoreError::KeyUnavailable)
    }

    fn decode_with_retry(
        &self,
        key: &mut StagedTransferKey,
        reloaded: &mut bool,
        id: &str,
        raw: &[u8],
    ) -> Result<Result<StagedTransfer, DecodeError>, StagedTransferStoreError> {
        let first = decode_encrypted(key, id, raw);
        if !matches!(first, Err(DecodeError::Aead)) || *reloaded {
            return Ok(first);
        }
        *reloaded = true;
        let Some(fresh) = self.reload_key()? else {
            return Ok(first);
        };
        *key = fresh;
        Ok(decode_encrypted(key, id, raw))
    }

    fn path_for(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}{FILE_EXT}"))
    }

    fn legacy_path_for(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}{LEGACY_FILE_EXT}"))
    }

    fn check_existing_dir(&self) -> Result<bool, StagedTransferStoreError> {
        match fs::symlink_metadata(&self.dir) {
            Ok(meta) if meta.file_type().is_symlink() || !meta.file_type().is_dir() => {
                Err(StagedTransferStoreError::Symlink(self.dir.clone()))
            }
            Ok(_) => Ok(true),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e.into()),
        }
    }

    fn ensure_dir(&self) -> Result<(), StagedTransferStoreError> {
        if !self.check_existing_dir()? {
            fs::DirBuilder::new()
                .recursive(true)
                .mode(PRIVATE_DIR)
                .create(&self.dir)?;
        }
        fs::set_permissions(&self.dir, fs::Permissions::from_mode(PRIVATE_DIR))?;
        let _ = backup::exclude(&self.dir);
        Ok(())
    }
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

struct RawBlob {
    bytes: Vec<u8>,
    mtime_unix: Option<u64>,
}

fn read_raw_file(path: &Path) -> Result<Option<RawBlob>, StagedTransferStoreError> {
    let fd = match open_fd(path, OFlags::RDONLY | OFlags::NOFOLLOW, Mode::empty()) {
        Ok(fd) => fd,
        Err(e) if e == rustix::io::Errno::NOENT => return Ok(None),
        Err(e) if e == rustix::io::Errno::LOOP => {
            return Err(StagedTransferStoreError::Symlink(path.to_owned()));
        }
        Err(e) => return Err(io::Error::from(e).into()),
    };
    let file = File::from(fd);
    let meta = file.metadata()?;
    if !meta.is_file() {
        return Err(StagedTransferStoreError::Symlink(path.to_owned()));
    }
    if meta.len() > MAX_STAGED_CIPHERTEXT_BYTES as u64 {
        return Err(StagedTransferStoreError::FileTooLarge);
    }
    let mtime_unix = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs());
    let mut bytes = Vec::new();
    file.take((MAX_STAGED_CIPHERTEXT_BYTES + 1) as u64)
        .read_to_end(&mut bytes)?;
    if bytes.len() > MAX_STAGED_CIPHERTEXT_BYTES {
        return Err(StagedTransferStoreError::FileTooLarge);
    }
    Ok(Some(RawBlob { bytes, mtime_unix }))
}

fn write_atomic_private(dir: &Path, dest: &Path, bytes: &[u8]) -> Result<(), StagedTransferStoreError> {
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = dir.join(format!(".staged-{}-{seq}.tmp", std::process::id()));
    let fd = open_fd(
        &tmp,
        OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW,
        Mode::RUSR | Mode::WUSR,
    )
    .map_err(io::Error::from)?;
    let mut file = File::from(fd);
    let write_res = (|| -> io::Result<()> {
        file.write_all(bytes)?;
        file.sync_all()?;
        file.set_permissions(fs::Permissions::from_mode(PRIVATE_FILE))
    })();
    drop(file);
    if let Err(e) = write_res.and_then(|()| fs::rename(&tmp, dest)) {
        let _ = fs::remove_file(&tmp);
        return Err(e.into());
    }
    Ok(())
}

/// Refuses symlinks, best-effort overwrites small regular files with zeros, then unlinks.
fn secure_remove_regular_file(path: &Path) -> Result<(), StagedTransferStoreError> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => Err(StagedTransferStoreError::Symlink(path.to_owned())),
        Ok(meta) => {
            if meta.is_file() && meta.len() > 0 && meta.len() <= MAX_STAGED_CIPHERTEXT_BYTES as u64 {
                best_effort_zero_file(path, meta.len());
            }
            match fs::remove_file(path) {
                Ok(()) => Ok(()),
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
                Err(e) => Err(e.into()),
            }
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}

#[cfg(test)]
#[path = "staged_transfers_tests.rs"]
mod tests;
