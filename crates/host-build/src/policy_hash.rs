//! Streaming SHA-256 hashing helpers for `Script-Gated` trust snapshots.

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use sha2::{Digest, Sha256};

use crate::error::HostBuildError;
use crate::policy::{TrustDigest, TrustSnapshot};

/// Domain-separation prefix for [`TrustDigest`] SHA-256 hashing.
const DIGEST_DOMAIN_TAG: &[u8] = b"anclav-host-build:script-gated:v2\0";
/// Entry-kind discriminant byte for regular files.
const ENTRY_KIND_FILE: u8 = 0x00;
/// Entry-kind discriminant byte for symlinks (cannot collide with file bytes).
const ENTRY_KIND_SYMLINK: u8 = 0x01;

/// Opens a regular file without following symlinks and without blocking on FIFOs,
/// then verifies via `fstat` that the opened descriptor is a regular file.
pub(crate) fn open_regular_nofollow(path: &Path, context: &'static str) -> Result<File, HostBuildError> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .map_err(|e| HostBuildError::io(context, e))?;
    let fd_meta = file
        .metadata()
        .map_err(|e| HostBuildError::io("fstat build script", e))?;
    if !fd_meta.file_type().is_file() {
        return Err(HostBuildError::SpecialFileRejected {
            path: path.to_path_buf(),
        });
    }
    Ok(file)
}

pub(crate) fn hash_disk_entry(
    root: &Path,
    path: &Path,
    meta: &fs::Metadata,
) -> Result<String, HostBuildError> {
    if meta.file_type().is_symlink() {
        let target = fs::read_link(path).map_err(|e| HostBuildError::io("read symlink target", e))?;
        let mut h = Sha256::new();
        h.update([ENTRY_KIND_SYMLINK]);
        let target_bytes = target.to_string_lossy();
        h.update((target_bytes.len() as u64).to_be_bytes());
        h.update(target_bytes.as_bytes());

        if let Ok(resolved) = fs::canonicalize(path) {
            if !resolved.starts_with(root) {
                return Err(HostBuildError::SymlinkEscape {
                    link: path.to_path_buf(),
                    target,
                });
            }
            if let Ok(rmeta) = fs::symlink_metadata(&resolved) {
                if rmeta.file_type().is_file() {
                    let mut file = open_regular_nofollow(&resolved, "open symlink build script target")?;
                    let (content_hash, len) = stream_sha256(&mut file)?;
                    h.update([1u8]);
                    h.update(len.to_be_bytes());
                    h.update(content_hash);
                    return Ok(encode_hex(&h.finalize()));
                }
                if !rmeta.file_type().is_dir() {
                    return Err(HostBuildError::SpecialFileRejected {
                        path: path.to_path_buf(),
                    });
                }
            }
        }
        h.update([0u8]);
        return Ok(encode_hex(&h.finalize()));
    }

    if !meta.file_type().is_file() {
        return Err(HostBuildError::SpecialFileRejected {
            path: path.to_path_buf(),
        });
    }

    let mut file = open_regular_nofollow(path, "open build script")?;
    let (content_hash, len) = stream_sha256(&mut file)?;
    Ok(finalize_regular_hash(&content_hash, len))
}

fn stream_sha256<R: Read>(reader: &mut R) -> Result<([u8; 32], u64), HostBuildError> {
    let mut hasher = Sha256::new();
    let len = io::copy(reader, &mut hasher).map_err(|e| HostBuildError::io("stream build script hash", e))?;
    let digest: [u8; 32] = hasher.finalize().into();
    Ok((digest, len))
}

pub(crate) fn hash_regular_bytes(bytes: &[u8]) -> String {
    let content_hash: [u8; 32] = Sha256::digest(bytes).into();
    finalize_regular_hash(&content_hash, bytes.len() as u64)
}

fn finalize_regular_hash(content_hash: &[u8; 32], len: u64) -> String {
    let mut h = Sha256::new();
    h.update([ENTRY_KIND_FILE]);
    h.update(len.to_be_bytes());
    h.update(content_hash);
    encode_hex(&h.finalize())
}

pub(crate) fn finalize_snapshot(scripts: BTreeMap<String, String>) -> TrustSnapshot {
    let mut tree_hasher = Sha256::new();
    tree_hasher.update(DIGEST_DOMAIN_TAG);

    for (path, entry_hash) in &scripts {
        let path_bytes = path.as_bytes();
        tree_hasher.update((path_bytes.len() as u64).to_be_bytes());
        tree_hasher.update(path_bytes);
        tree_hasher.update(entry_hash.as_bytes());
    }

    let digest = TrustDigest::from_hex(encode_hex(&tree_hasher.finalize()));
    TrustSnapshot { digest, scripts }
}

fn encode_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}
