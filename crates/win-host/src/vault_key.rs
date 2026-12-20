//! Windows-side master key storage for `vault.enc`.
//!
//! Security properties:
//! - The 32-byte master key is sealed on the Windows host (via DPAPI `Scope::User`
//!   through [`MasterKeyProtector`]) and sent to `anclav-daemon` solely in RAM.
//! - Rejects symlinks *and* Windows NTFS directory junctions (`FILE_ATTRIBUTE_REPARSE_POINT`)
//!   on `parent.parent()`, `parent`, and the key path before creating or reading.
//!   `%LOCALAPPDATA%\anclav\vault.key` must live on a local NTFS directory and never
//!   on a symlink, junction, or reparse point (kernel-only Cloud Files placeholder
//!   attributes on an outer ancestor are tolerated to avoid `OneDrive` false positives).
//! - `load_or_create` uses non-clobbering creation (`create_new`), reloading on
//!   `AlreadyExists` so concurrent startup never overwrites an existing vault key.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use anclav_win_bridge::VaultKeyMaterial;
use rand::RngCore;
use thiserror::Error;
use zeroize::Zeroizing;

const BLOB_MAGIC: &[u8; 8] = b"ANCLVK01";
const MASTER_KEY_LEN: usize = 32;
const MAX_SEALED_BYTES: usize = 16 * 1024;

#[derive(Debug, Error)]
pub enum VaultKeyError {
    #[error("i/o error: {0}")]
    Io(#[from] io::Error),
    #[error("refusing symlink or reparse point at key path: {0}")]
    SymlinkRejected(PathBuf),
    #[error("corrupted sealed key blob")]
    CorruptedBlob,
    #[error("key protector failed: {0}")]
    Protector(String),
}

/// Pluggable OS key protector (implemented with Windows DPAPI `Scope::User`
/// on Windows builds; mocked cleanly in cross-platform tests).
pub trait MasterKeyProtector: Send + Sync {
    fn protect(&self, plaintext: &[u8]) -> Result<Vec<u8>, String>;
    fn unprotect(&self, ciphertext: &[u8]) -> Result<Zeroizing<Vec<u8>>, String>;
}

/// Manages a single sealed master-key blob on the host filesystem.
#[derive(Debug)]
pub struct SealedKeyStore<P: MasterKeyProtector> {
    path: PathBuf,
    protector: P,
}

impl<P: MasterKeyProtector> SealedKeyStore<P> {
    pub fn new(path: PathBuf, protector: P) -> Self {
        Self { path, protector }
    }

    /// Loads the existing master key if present, or creates and seals a fresh
    /// 256-bit key without clobbering a concurrent creator.
    pub fn load_or_create(&self) -> Result<VaultKeyMaterial, VaultKeyError> {
        if let Some(existing) = self.load()? {
            return Ok(existing);
        }
        let mut raw = Zeroizing::new(vec![0u8; MASTER_KEY_LEN]);
        rand::rng().fill_bytes(raw.as_mut_slice());
        match self.create_new_sealed(raw.as_slice()) {
            Ok(()) => Ok(VaultKeyMaterial::new(raw.to_vec())),
            Err(VaultKeyError::Io(e)) if e.kind() == io::ErrorKind::AlreadyExists => {
                self.load()?.ok_or(VaultKeyError::CorruptedBlob)
            }
            Err(e) => Err(e),
        }
    }

    /// Loads and unseals the stored master key, returning `Ok(None)` if absent.
    pub fn load(&self) -> Result<Option<VaultKeyMaterial>, VaultKeyError> {
        self.check_ancestors()?;
        reject_reparse(&self.path, false)?;
        let file = match fs::File::open(&self.path) {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        let mut raw = Vec::new();
        io::Read::read_to_end(&mut io::Read::take(file, MAX_SEALED_BYTES as u64 + 1), &mut raw)?;
        if raw.len() < BLOB_MAGIC.len() || raw.len() > MAX_SEALED_BYTES {
            return Err(VaultKeyError::CorruptedBlob);
        }
        if &raw[..BLOB_MAGIC.len()] != BLOB_MAGIC {
            return Err(VaultKeyError::CorruptedBlob);
        }
        let plain = self
            .protector
            .unprotect(&raw[BLOB_MAGIC.len()..])
            .map_err(VaultKeyError::Protector)?;
        if plain.len() != MASTER_KEY_LEN {
            return Err(VaultKeyError::CorruptedBlob);
        }
        Ok(Some(VaultKeyMaterial::new(plain.to_vec())))
    }

    /// Non-clobbering sealed write: creates a temporary file, writes+fsyncs, then
    /// publishes via `hard_link` (never overwriting an existing key) and unlinks tmp.
    fn create_new_sealed(&self, key_bytes: &[u8]) -> Result<(), VaultKeyError> {
        let blob = self.build_blob(key_bytes)?;
        self.prepare_parent()?;
        reject_reparse(&self.path, false)?;

        let tmp_path = self.write_temp_blob(&blob)?;
        let link_res = fs::hard_link(&tmp_path, &self.path);
        let _ = fs::remove_file(&tmp_path);
        link_res.map_err(VaultKeyError::Io)
    }

    /// Explicitly replaces the stored key (e.g. during deliberate key rotation).
    pub fn save(&self, key_bytes: &[u8]) -> Result<(), VaultKeyError> {
        let blob = self.build_blob(key_bytes)?;
        self.prepare_parent()?;
        reject_reparse(&self.path, false)?;

        let tmp_path = self.write_temp_blob(&blob)?;
        let mut last_err = None;
        for attempt in 0..4 {
            match fs::rename(&tmp_path, &self.path) {
                Ok(()) => return Ok(()),
                Err(err)
                    if attempt < 3
                        && (err.kind() == io::ErrorKind::PermissionDenied
                            || matches!(err.raw_os_error(), Some(5 | 32))) =>
                {
                    last_err = Some(err);
                    std::thread::sleep(std::time::Duration::from_millis(40));
                }
                Err(err) => {
                    let _ = fs::remove_file(&tmp_path);
                    return Err(err.into());
                }
            }
        }
        let _ = fs::remove_file(&tmp_path);
        Err(last_err
            .unwrap_or_else(|| io::Error::other("rename failed"))
            .into())
    }

    fn build_blob(&self, key_bytes: &[u8]) -> Result<Vec<u8>, VaultKeyError> {
        if key_bytes.len() != MASTER_KEY_LEN {
            return Err(VaultKeyError::CorruptedBlob);
        }
        let sealed = self
            .protector
            .protect(key_bytes)
            .map_err(VaultKeyError::Protector)?;
        if sealed.len() > MAX_SEALED_BYTES - BLOB_MAGIC.len() {
            return Err(VaultKeyError::CorruptedBlob);
        }
        let mut blob = Vec::with_capacity(BLOB_MAGIC.len() + sealed.len());
        blob.extend_from_slice(BLOB_MAGIC);
        blob.extend_from_slice(&sealed);
        Ok(blob)
    }

    fn check_ancestors(&self) -> Result<(), VaultKeyError> {
        crate::paths::reject_host_path_lexical(&self.path)
            .map_err(|_| VaultKeyError::SymlinkRejected(self.path.clone()))?;
        if self.path.file_name().is_none() {
            return Err(VaultKeyError::SymlinkRejected(self.path.clone()));
        }
        #[cfg(target_os = "windows")]
        {
            let immediate = self.path.parent();
            let ancestors: Vec<&Path> = self
                .path
                .ancestors()
                .skip(1)
                .take_while(|a| a.parent().is_some() && !a.as_os_str().is_empty())
                .collect();
            for ancestor in ancestors.into_iter().rev() {
                reject_reparse(ancestor, Some(ancestor) != immediate)?;
            }
        }
        #[cfg(not(target_os = "windows"))]
        if let Some(parent) = self.path.parent()
            && !parent.as_os_str().is_empty()
        {
            if let Some(grandparent) = parent.parent()
                && !grandparent.as_os_str().is_empty()
            {
                reject_reparse(grandparent, true)?;
            }
            reject_reparse(parent, false)?;
        }
        Ok(())
    }

    fn prepare_parent(&self) -> Result<(), VaultKeyError> {
        self.check_ancestors()?;
        if let Some(parent) = self.path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)?;
            self.check_ancestors()?;
        }
        Ok(())
    }

    fn write_temp_blob(&self, blob: &[u8]) -> Result<PathBuf, VaultKeyError> {
        let mut nonce = [0u8; 8];
        rand::rng().fill_bytes(&mut nonce);
        let tmp_name = format!(".key-{}.tmp", hex::encode(nonce));
        let tmp_path = self.path.with_file_name(tmp_name);

        let mut opts = OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }

        let mut file = opts.open(&tmp_path)?;
        if let Err(err) = file.write_all(blob).and_then(|()| file.sync_all()) {
            drop(file);
            let _ = fs::remove_file(&tmp_path);
            return Err(err.into());
        }
        Ok(tmp_path)
    }
}

/// Returns `true` iff `path` passes lexical host validation, exists as a regular
/// non-symlink file (and on Windows is not a non-cloud reparse point and has clean
/// ancestors). Used before reading host config files such as `.wslconfig`.
pub(crate) fn is_safe_regular_file(path: &Path) -> bool {
    if crate::paths::reject_host_path_lexical(path).is_err() || path.file_name().is_none() {
        return false;
    }
    #[cfg(target_os = "windows")]
    {
        let ancestors: Vec<&Path> = path
            .ancestors()
            .skip(1)
            .take_while(|a| a.parent().is_some() && !a.as_os_str().is_empty())
            .collect();
        for ancestor in ancestors.into_iter().rev() {
            if reject_reparse(ancestor, true).is_err() {
                return false;
            }
        }
    }
    let norm = crate::paths::strip_non_root_trailing_seps(path);
    if reject_reparse(norm.as_ref(), true).is_err() {
        return false;
    }
    fs::symlink_metadata(norm.as_ref()).is_ok_and(|m| m.file_type().is_file())
}

/// Validates `path` lexically and rejects symlinks / non-cloud NTFS reparse points
/// top-down from shallowest existing ancestor to `path` before `create_dir_all` or `wsl --import`.
pub fn check_path_and_ancestors_safe(path: &Path) -> io::Result<()> {
    crate::paths::reject_host_path_lexical(path)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    #[cfg(target_os = "windows")]
    {
        let immediate = path.parent();
        let ancestors: Vec<&Path> = path
            .ancestors()
            .skip(1)
            .take_while(|a| a.parent().is_some() && !a.as_os_str().is_empty())
            .collect();
        for ancestor in ancestors.into_iter().rev() {
            reject_reparse(ancestor, Some(ancestor) != immediate)
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
        }
    }
    #[cfg(not(target_os = "windows"))]
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        reject_reparse(parent, false)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    }
    reject_reparse(path, false).map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))
}

/// Rejects symlinks (all OS) and NTFS reparse points / directory junctions
/// (`FILE_ATTRIBUTE_REPARSE_POINT`).
///
/// `%LOCALAPPDATA%\anclav\vault.key` and its immediate directory must never live
/// on a symlink, junction, or reparse point (`allow_cloud_placeholder = false`).
/// When inspecting an outer ancestor (`parent.parent()`), kernel-managed Cloud
/// Files placeholder attributes (`RECALL_ON_OPEN` / `RECALL_ON_DATA_ACCESS`) are
/// permitted while symlinks and NTFS junctions (`is_symlink()`) remain rejected.
fn reject_reparse(path: &Path, allow_cloud_placeholder: bool) -> Result<(), VaultKeyError> {
    #[cfg(not(target_os = "windows"))]
    let _ = allow_cloud_placeholder;

    let path = crate::paths::strip_non_root_trailing_seps(path);
    match fs::symlink_metadata(path.as_ref()) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(VaultKeyError::SymlinkRejected(path.to_path_buf()));
            }
            #[cfg(target_os = "windows")]
            {
                use std::os::windows::fs::MetadataExt;
                const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
                const FILE_ATTRIBUTE_RECALL_ON_OPEN: u32 = 0x0004_0000;
                const FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;
                let attrs = meta.file_attributes();
                if (attrs & FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
                    let is_cloud_placeholder = allow_cloud_placeholder
                        && (attrs
                            & (FILE_ATTRIBUTE_RECALL_ON_OPEN
                                | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS))
                            != 0;
                    if !is_cloud_placeholder {
                        return Err(VaultKeyError::SymlinkRejected(path.to_path_buf()));
                    }
                }
            }
            Ok(())
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    struct NoopProtector;
    impl MasterKeyProtector for NoopProtector {
        fn protect(&self, plaintext: &[u8]) -> Result<Vec<u8>, String> {
            Ok(plaintext.to_vec())
        }
        fn unprotect(&self, ciphertext: &[u8]) -> Result<Zeroizing<Vec<u8>>, String> {
            Ok(Zeroizing::new(ciphertext.to_vec()))
        }
    }

    #[test]
    fn reject_unc_lexical_blocks_unc_device_and_empty_before_syscalls() {
        for bad in [
            "",
            r"\\attacker.example\share\vault.key",
            "//attacker.example/share/vault.key",
            r"\/attacker/share/vault.key",
            r"/\attacker/share/vault.key",
            r"\\.\pipe\vault.key",
            r"\\?\UNC\attacker.example\share\vault.key",
            r"\\?\GLOBALROOT\Device\vault.key",
        ] {
            let store = SealedKeyStore::new(PathBuf::from(bad), NoopProtector);
            assert!(
                matches!(store.load(), Err(VaultKeyError::SymlinkRejected(_))),
                "must lexically reject {bad:?}"
            );
        }
        assert!(crate::paths::reject_host_path_lexical(Path::new(r"\\?\C:\Users\dev\anclav\vault.key")).is_ok());
        #[cfg(not(target_os = "windows"))]
        assert!(crate::paths::reject_host_path_lexical(Path::new("/tmp/anclav/vault.key")).is_ok());
        #[cfg(target_os = "windows")]
        for win_bad in [
            "C:",
            r"C:vault.key",
            r"relative\vault.key",
            r"\root\vault.key",
            r"C:\Users\dev\vault.key:ads",
            r"C:\Users\dev\vault*.key",
            r"C:\Users\dev\anclav.\vault.key",
        ] {
            let store = SealedKeyStore::new(PathBuf::from(win_bad), NoopProtector);
            assert!(
                matches!(store.load(), Err(VaultKeyError::SymlinkRejected(_))),
                "windows must lexically reject {win_bad:?}"
            );
        }
    }
}
