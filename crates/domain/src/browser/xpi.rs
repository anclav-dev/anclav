//! Pure-Rust, zero-`unsafe` `.xpi` (ZIP) inspector and extractor shared by the
//! host (previewing `manifest.json`) and the guest agent (unpacking into the
//! profile user's addons folder). Enforces anti-ZipSlip, no-symlink, CRC-32,
//! entry count, and unpacked size limits.

use std::collections::HashSet;
use std::io::Read;

use flate2::read::DeflateDecoder;

use super::addons::{
    ADDON_BYTES_MAX, ADDON_FILES_MAX, ADDON_UNPACKED_MAX, AddonError, AddonManifest, parse_manifest,
    sha256_hex, validate_archive_entry_path,
};

/// Maximum uncompressed size of `manifest.json` or `_locales/*/messages.json` (2 MiB).
pub const MANIFEST_BYTES_MAX: usize = 2 * 1024 * 1024;

const EOCD_SIG: u32 = 0x0605_4b50;
const CD_SIG: u32 = 0x0201_4b50;
const LFH_SIG: u32 = 0x0403_4b50;
const METHOD_STORED: u16 = 0;
const METHOD_DEFLATE: u16 = 8;
/// Unix `S_IFMT` mask and allowed file types in the upper 16 bits of external attributes.
const UNIX_MODE_MASK: u32 = 0o170_000;
const UNIX_IFREG: u32 = 0o100_000;
const UNIX_IFDIR: u32 = 0o040_000;
const MADE_BY_UNIX: u8 = 3;

/// One validated entry from the ZIP central directory.
struct Entry {
    path: String,
    is_dir: bool,
    method: u16,
    crc32: u32,
    comp_size: usize,
    uncomp_size: usize,
    local_offset: usize,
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
    let count = usize::from(u16_le(archive, eocd + 10)?);
    if count == 0 || count > ADDON_FILES_MAX {
        return Err(AddonError::UnsafeArchive);
    }
    let cd_size = u32_le(archive, eocd + 12)? as usize;
    let cd_offset = u32_le(archive, eocd + 16)? as usize;
    let cd_end = cd_offset
        .checked_add(cd_size)
        .filter(|end| *end <= archive.len())
        .ok_or(AddonError::BadManifest)?;
    let mut at = cd_offset;
    let mut entries = Vec::with_capacity(count);
    let mut seen_files: HashSet<String> = HashSet::with_capacity(count);
    let mut seen_dirs: HashSet<String> = HashSet::new();
    let mut explicit_dirs: HashSet<String> = HashSet::new();
    let mut total_declared: usize = 0;
    for _ in 0..count {
        if at + 46 > cd_end || u32_le(archive, at)? != CD_SIG {
            return Err(AddonError::BadManifest);
        }
        let made_by = archive[at + 5];
        let method = u16_le(archive, at + 10)?;
        let crc32 = u32_le(archive, at + 16)?;
        let comp_size = u32_le(archive, at + 20)? as usize;
        let uncomp_size = u32_le(archive, at + 24)? as usize;
        let name_len = usize::from(u16_le(archive, at + 28)?);
        let extra_len = usize::from(u16_le(archive, at + 30)?);
        let comment_len = usize::from(u16_le(archive, at + 32)?);
        let ext_attrs = u32_le(archive, at + 38)?;
        let local_offset = u32_le(archive, at + 42)? as usize;
        let name_end = at + 46 + name_len;
        let next = name_end + extra_len + comment_len;
        if next > cd_end {
            return Err(AddonError::BadManifest);
        }
        let raw_name =
            std::str::from_utf8(&archive[at + 46..name_end]).map_err(|_| AddonError::UnsafeArchive)?;
        check_unix_mode(made_by, ext_attrs)?;
        let is_dir = raw_name.ends_with('/');
        let path = if is_dir && raw_name == "/" {
            return Err(AddonError::UnsafeArchive);
        } else {
            validate_archive_entry_path(raw_name)?
        };
        record_unique_path(&path, is_dir, &mut seen_files, &mut seen_dirs, &mut explicit_dirs)?;
        if !is_dir {
            total_declared = total_declared
                .checked_add(uncomp_size)
                .filter(|n| *n <= ADDON_UNPACKED_MAX)
                .ok_or(AddonError::TooLarge)?;
        }
        entries.push(Entry {
            path,
            is_dir,
            method,
            crc32,
            comp_size,
            uncomp_size,
            local_offset,
        });
        at = next;
    }
    Ok(entries)
}

/// Rejects duplicate entries and file/directory prefix collisions inside an archive.
fn record_unique_path(
    path: &str,
    is_dir: bool,
    seen_files: &mut HashSet<String>,
    seen_dirs: &mut HashSet<String>,
    explicit_dirs: &mut HashSet<String>,
) -> Result<(), AddonError> {
    let mut prefix = String::new();
    let mut parts = path.split('/').peekable();
    while let Some(part) = parts.next() {
        if parts.peek().is_none() {
            break;
        }
        if !prefix.is_empty() {
            prefix.push('/');
        }
        prefix.push_str(part);
        if seen_files.contains(&prefix) {
            return Err(AddonError::UnsafeArchive);
        }
        seen_dirs.insert(prefix.clone());
    }
    if is_dir {
        if seen_files.contains(path) || !explicit_dirs.insert(path.to_owned()) {
            return Err(AddonError::UnsafeArchive);
        }
        seen_dirs.insert(path.to_owned());
    } else if seen_dirs.contains(path) || !seen_files.insert(path.to_owned()) {
        return Err(AddonError::UnsafeArchive);
    }
    Ok(())
}

/// Rejects Unix symlinks and special device/FIFO/socket entries in ZIP headers.
fn check_unix_mode(made_by: u8, ext_attrs: u32) -> Result<(), AddonError> {
    let mode = (ext_attrs >> 16) & UNIX_MODE_MASK;
    if mode != 0 && mode != UNIX_IFREG && mode != UNIX_IFDIR {
        return Err(AddonError::UnsafeArchive);
    }
    // Even if `made_by` claims Unix with explicit non-regular/non-dir mode, already caught above.
    let _ = made_by == MADE_BY_UNIX;
    Ok(())
}

fn read_entry(archive: &[u8], e: &Entry) -> Result<Vec<u8>, AddonError> {
    let off = e.local_offset;
    if off + 30 > archive.len() || u32_le(archive, off)? != LFH_SIG {
        return Err(AddonError::BadManifest);
    }
    let name_len = usize::from(u16_le(archive, off + 26)?);
    let extra_len = usize::from(u16_le(archive, off + 28)?);
    let data_start = off + 30 + name_len + extra_len;
    let data_end = data_start
        .checked_add(e.comp_size)
        .filter(|end| *end <= archive.len())
        .ok_or(AddonError::BadManifest)?;
    let raw = &archive[data_start..data_end];
    let out = match e.method {
        METHOD_STORED => {
            if raw.len() != e.uncomp_size {
                return Err(AddonError::BadManifest);
            }
            raw.to_vec()
        }
        METHOD_DEFLATE => {
            let cap = (e.uncomp_size as u64).min(ADDON_UNPACKED_MAX as u64);
            let mut dec = DeflateDecoder::new(raw).take(cap + 1);
            let mut buf = Vec::with_capacity(e.uncomp_size.min(1024 * 1024));
            dec.read_to_end(&mut buf).map_err(|_| AddonError::BadManifest)?;
            if buf.len() != e.uncomp_size {
                return Err(AddonError::UnsafeArchive);
            }
            buf
        }
        _ => return Err(AddonError::BadManifest),
    };
    if crc32fast::hash(&out) != e.crc32 {
        return Err(AddonError::BadManifest);
    }
    Ok(out)
}

fn find_eocd(archive: &[u8]) -> Option<usize> {
    if archive.len() < 22 {
        return None;
    }
    let min = archive.len().saturating_sub(22 + 65_535);
    let mut i = archive.len() - 22;
    loop {
        if u32_le(archive, i).ok() == Some(EOCD_SIG) {
            let comment_len = usize::from(u16_le(archive, i + 20).ok()?);
            if i + 22 + comment_len == archive.len() {
                return Some(i);
            }
        }
        if i == min {
            return None;
        }
        i -= 1;
    }
}

fn u16_le(buf: &[u8], at: usize) -> Result<u16, AddonError> {
    let slice: [u8; 2] = buf
        .get(at..at + 2)
        .ok_or(AddonError::BadManifest)?
        .try_into()
        .map_err(|_| AddonError::BadManifest)?;
    Ok(u16::from_le_bytes(slice))
}

fn u32_le(buf: &[u8], at: usize) -> Result<u32, AddonError> {
    let slice: [u8; 4] = buf
        .get(at..at + 4)
        .ok_or(AddonError::BadManifest)?
        .try_into()
        .map_err(|_| AddonError::BadManifest)?;
    Ok(u32::from_le_bytes(slice))
}

#[cfg(test)]
#[path = "xpi_tests.rs"]
mod tests;
