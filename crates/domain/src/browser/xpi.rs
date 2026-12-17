//! Pure-Rust, zero-`unsafe` `.xpi` (ZIP) inspector and extractor shared by the
//! host (previewing `manifest.json`) and the guest agent (unpacking into the
//! profile user's addons folder). Enforces anti-ZipSlip, no-symlink, CRC-32,
//! entry count, and unpacked size limits.

use super::addons::{
    ADDON_BYTES_MAX, ADDON_FILES_MAX, ADDON_UNPACKED_MAX, AddonError, AddonManifest, parse_manifest,
    sha256_hex, validate_archive_entry_path,
};
#[cfg(test)]
use crate::zip_read::{
    ZIP_CD_SIG as CD_SIG, ZIP_EOCD_SIG as EOCD_SIG, ZIP_LFH_SIG as LFH_SIG,
    ZIP_METHOD_DEFLATE as METHOD_DEFLATE, ZIP_METHOD_STORED as METHOD_STORED,
};
use crate::zip_read::{
    ZIP_UNIX_IFDIR, ZIP_UNIX_IFREG, ZIP_UNIX_MODE_MASK, ZipEntrySpec, ZipError, ZipPathTracker, find_eocd,
    parse_cd_entries, read_entry_bytes_from_slice,
};

/// Maximum uncompressed size of `manifest.json` or `_locales/*/messages.json` (2 MiB).
pub const MANIFEST_BYTES_MAX: usize = 2 * 1024 * 1024;
const MADE_BY_UNIX: u8 = 3;

/// One validated entry from the ZIP central directory.
struct Entry {
    path: String,
    is_dir: bool,
    spec: ZipEntrySpec,
    uncomp_size: usize,
}

/// Inspects an `.xpi` archive in memory: validates every entry (anti-ZipSlip,
/// no symlinks, zip-bomb caps) and parses `manifest.json` (plus optional
/// English `_locales` messages).
pub fn inspect_xpi(archive: &[u8]) -> Result<(AddonManifest, String), AddonError> {
    if archive.len() > ADDON_BYTES_MAX {
        return Err(AddonError::TooLarge);
    }
    let entries = parse_entries(archive)?;
    let mut manifest_bytes = None;
    let mut messages_bytes = None;
    for entry in &entries {
        if entry.is_dir {
            continue;
        }
        if entry.path == "manifest.json" {
            if entry.uncomp_size > MANIFEST_BYTES_MAX {
                return Err(AddonError::TooLarge);
            }
            manifest_bytes = Some(read_entry(archive, entry)?);
        } else if matches!(
            entry.path.as_str(),
            "_locales/en/messages.json" | "_locales/en_US/messages.json" | "_locales/en_GB/messages.json"
        ) && messages_bytes.is_none()
        {
            if entry.uncomp_size > MANIFEST_BYTES_MAX {
                return Err(AddonError::TooLarge);
            }
            messages_bytes = Some(read_entry(archive, entry)?);
        }
    }
    let manifest_raw = manifest_bytes.ok_or(AddonError::BadManifest)?;
    let digest = sha256_hex(archive);
    let manifest = parse_manifest(&manifest_raw, messages_bytes.as_deref(), &digest)?;
    Ok((manifest, digest))
}

/// Validates and unpacks every file of `archive`, invoking `on_file(rel_path, bytes)`
/// for each regular file. Rejects symlinks, traversal, bad CRCs, zip bombs, and
/// archives lacking `manifest.json`.
pub fn extract_xpi<E>(
    archive: &[u8],
    mut on_file: impl FnMut(&str, &[u8]) -> Result<(), E>,
) -> Result<Result<(), E>, AddonError> {
    if archive.len() > ADDON_BYTES_MAX {
        return Err(AddonError::TooLarge);
    }
    let entries = parse_entries(archive)?;
    if !entries.iter().any(|e| !e.is_dir && e.path == "manifest.json") {
        return Err(AddonError::BadManifest);
    }
    let mut total_unpacked: usize = 0;
    for entry in &entries {
        if entry.is_dir {
            continue;
        }
        let data = read_entry(archive, entry)?;
        total_unpacked = total_unpacked
            .checked_add(data.len())
            .filter(|n| *n <= ADDON_UNPACKED_MAX)
            .ok_or(AddonError::TooLarge)?;
        if let Err(e) = on_file(&entry.path, &data) {
            return Ok(Err(e));
        }
    }
    Ok(Ok(()))
}

fn parse_entries(archive: &[u8]) -> Result<Vec<Entry>, AddonError> {
    let eocd = find_eocd(archive).ok_or(AddonError::BadManifest)?;
    let count = usize::from(eocd.total_entries);
    if count == 0 || count > ADDON_FILES_MAX {
        return Err(AddonError::UnsafeArchive);
    }
    let cd_size = eocd.cd_size as usize;
    let cd_offset = eocd.cd_offset as usize;
    let cd_end = cd_offset
        .checked_add(cd_size)
        .filter(|end| *end <= archive.len())
        .ok_or(AddonError::BadManifest)?;
    let (records, _) =
        parse_cd_entries(&archive[cd_offset..cd_end], count).map_err(|_| AddonError::BadManifest)?;

    let mut entries = Vec::with_capacity(count);
    let mut paths = ZipPathTracker::with_capacity(count);
    let mut total_declared: usize = 0;
    for rec in records {
        let raw_name = std::str::from_utf8(rec.name).map_err(|_| AddonError::UnsafeArchive)?;
        let made_by = (rec.version_made_by >> 8) as u8;
        check_unix_mode(made_by, rec.ext_attrs)?;
        let is_dir = raw_name.ends_with('/');
        let path = if is_dir && raw_name == "/" {
            return Err(AddonError::UnsafeArchive);
        } else {
            validate_archive_entry_path(raw_name)?
        };
        paths
            .record(&path, is_dir)
            .map_err(|_| AddonError::UnsafeArchive)?;
        let uncomp_size = rec.uncomp_size as usize;
        if !is_dir {
            total_declared = total_declared
                .checked_add(uncomp_size)
                .filter(|n| *n <= ADDON_UNPACKED_MAX)
                .ok_or(AddonError::TooLarge)?;
        }
        entries.push(Entry {
            path,
            is_dir,
            spec: ZipEntrySpec::from(rec),
            uncomp_size,
        });
    }
    Ok(entries)
}

/// Rejects Unix symlinks and special device/FIFO/socket entries in ZIP headers.
fn check_unix_mode(made_by: u8, ext_attrs: u32) -> Result<(), AddonError> {
    let mode = (ext_attrs >> 16) & ZIP_UNIX_MODE_MASK;
    if mode != 0 && mode != ZIP_UNIX_IFREG && mode != ZIP_UNIX_IFDIR {
        return Err(AddonError::UnsafeArchive);
    }
    let _ = made_by == MADE_BY_UNIX;
    Ok(())
}

fn read_entry(archive: &[u8], e: &Entry) -> Result<Vec<u8>, AddonError> {
    read_entry_bytes_from_slice(archive, e.spec, ADDON_UNPACKED_MAX).map_err(|err| match err {
        ZipError::SizeMismatch => AddonError::UnsafeArchive,
        _ => AddonError::BadManifest,
    })
}

#[cfg(test)]
#[path = "xpi_tests.rs"]
mod tests;
