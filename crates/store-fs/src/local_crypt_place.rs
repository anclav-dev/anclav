//! Where a macOS environment is mounted while its machine runs.
//!
//! Every program on the Mac can list the mounted volumes (`df`, `getfsstat`), a
//! sandboxed host build too ([ADR 0030]): a mount point under the data directory
//! (`~/Library/Application Support/…/profiles/<profile>/mnt`) gave away the
//! person's user name and which profiles they have. So each mount gets a fresh
//! random folder under `/private/tmp`, named by nothing but 32 random hex
//! characters; the profile keeps the place in a record of its own (`mnt.at`),
//! removed with the folder when the environment is detached. A machine an older
//! version started keeps its old place (`profiles/<profile>/mnt`) until it stops.
//!
//! `/private/tmp` is the person's to create in and lists names only: the folder
//! is theirs alone (`0o700`, the sticky bit keeps others from renaming or
//! removing it), and the system's cleaning of `/tmp` never descends into mounted
//! volumes.
//!
//! [ADR 0030]: ../../docs/adr/0030-host-build-bridge.md

use std::fs;
use std::io;
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Path, PathBuf};

use anclav_app::AppError;
use anclav_domain::ProfileId;
use rand::RngCore;

use crate::json::{PRIVATE_DIR, write_text};
use crate::layout::Layout;
use crate::local_crypt::crypt_err;

/// Where the mount points are made.
pub(crate) const MOUNT_ROOT: &str = "/private/tmp";
/// Random bytes in a mount point's name (32 hex characters).
const NAME_BYTES: usize = 16;
/// The record of a profile's current mount point, in its folder.
const RECORD: &str = "mnt.at";

fn record(layout: &Layout, id: &ProfileId) -> PathBuf {
    layout.profile(id).join(RECORD)
}

/// Makes a fresh, private, empty mount point and records it for profile `id`.
pub(crate) fn fresh(layout: &Layout, id: &ProfileId) -> Result<PathBuf, AppError> {
    let mut bytes = [0u8; NAME_BYTES];
    rand::rng().fill_bytes(&mut bytes);
    let name = anclav_domain::hex_encode(&bytes);
    let path = Path::new(MOUNT_ROOT).join(name);
    fs::DirBuilder::new()
        .mode(PRIVATE_DIR)
        .create(&path)
        .map_err(|e| crypt_err(format!("cannot create mountpoint: {}", e.kind())))?;
    let Some(text) = path.to_str() else {
        let _ = fs::remove_dir(&path);
        return Err(crypt_err("mountpoint is not valid text"));
    };
    if let Err(e) = write_text(&record(layout, id), text) {
        let _ = fs::remove_dir(&path);
        return Err(crypt_err(format!("cannot record mountpoint: {}", e.kind())));
    }
    Ok(path)
}

/// The recorded mount point of profile `id`, when the record names one this
/// module makes (a folder of [`MOUNT_ROOT`] named by random hex) and it is a
/// mount the profile folder's owner holds.
pub(crate) fn recorded(layout: &Layout, id: &ProfileId) -> Option<PathBuf> {
    let path = PathBuf::from(fs::read_to_string(record(layout, id)).ok()?.trim());
    if !is_ours(&path) {
        return None;
    }
    let owner = fs::symlink_metadata(layout.profile(id)).ok()?.uid();
    let root = fs::symlink_metadata(MOUNT_ROOT).ok()?;
    let meta = fs::symlink_metadata(&path).ok()?;
    let mounted = meta.is_dir() && !meta.file_type().is_symlink() && meta.dev() != root.dev();
    (mounted && meta.uid() == owner).then_some(path)
}

/// Whether `path` is a name [`fresh`] gives.
pub(crate) fn is_ours(path: &Path) -> bool {
    path.parent() == Some(Path::new(MOUNT_ROOT))
        && path.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
            n.len() == NAME_BYTES * 2
                && n.bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        })
}

/// Removes the record of profile `id` and its mount point, when that is an empty folder.
pub(crate) fn forget(layout: &Layout, id: &ProfileId) -> io::Result<()> {
    let record = record(layout, id);
    if let Ok(text) = fs::read_to_string(&record) {
        let path = PathBuf::from(text.trim());
        if is_ours(&path) {
            let _ = fs::remove_dir(&path);
        }
    }
    match fs::remove_file(&record) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

#[cfg(test)]
#[path = "local_crypt_place_tests.rs"]
mod tests;
