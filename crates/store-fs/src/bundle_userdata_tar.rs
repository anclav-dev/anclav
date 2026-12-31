//! Path filtering, symlink safety checks, live tar sanitization, and strict `.tar.gz`
//! validation for cross-OS portable user-data (`$HOME`) bundles.

use std::collections::BTreeSet;
use std::fs::File;
use std::io::{self, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Component, Path, PathBuf};

use anclav_domain::{
    BROWSER_DATA_DIR, BUNDLE_MAX_USER_DATA_BYTES, BUNDLE_MAX_USER_DATA_ENTRIES, BundleError,
};
use flate2::Compression;
use flate2::bufread::GzDecoder;
use flate2::write::GzEncoder;
use tar::{Archive, Builder, EntryType, Header};

use super::SpaceCheckedWriter;
use super::super::disk::boxed;
use super::super::{IO_BUF_BYTES, PortResult};
use super::symlinks::{
    PendingSymlink, emit_filtered_symlinks, has_strict_ancestor_in, record_strict_ancestors,
    resolve_safe_symlink, symlink_hits_any,
};
use crate::disks::MIB;

/// Maximum raw uncompressed tar stream bytes (file payloads + tar headers) decoded.
const MAX_DECODED_TAR_STREAM_BYTES: u64 = BUNDLE_MAX_USER_DATA_BYTES + 128 * MIB;
/// Upper bound on total tar entries seen (including skipped caches) from a live guest.
const MAX_LIVE_SEEN_ENTRIES: usize = BUNDLE_MAX_USER_DATA_ENTRIES * 4;

const EXCLUDED_HOME_PREFIXES: &[&str] = &[".ssh/authorized_keys", ".cache", ".local/share/Trash"];
const EXCLUDED_BROWSER_SUBPATHS: &[&str] = &[
    "cache2",
    "startupCache",
    "shader-cache",
    "thumbnails",
    "safebrowsing",
    "storage/temporary",
    "minidumps",
    "crashes",
    "datareporting",
    "lock",
    ".parentlock",
    "parent.lock",
];

/// Returns `true` when `rel` (relative to `$HOME`) should be included in a portable user-data bundle.
pub(crate) fn should_include_home_path(rel: &str) -> bool {
    let clean = rel.trim_start_matches("./").trim_end_matches('/');
    if clean.is_empty() || clean == "." {
        return false;
    }
    if EXCLUDED_HOME_PREFIXES
        .iter()
        .any(|p| clean == *p || clean.starts_with(&format!("{p}/")))
    {
        return false;
    }
    if let Some(sub) = clean.strip_prefix(&format!("{BROWSER_DATA_DIR}/"))
        && EXCLUDED_BROWSER_SUBPATHS
            .iter()
            .any(|p| sub == *p || sub.starts_with(&format!("{p}/")))
    {
        return false;
    }
    true
}

/// Normalizes a relative tar entry path and rejects absolute, `..`, prefix, NUL, or `authorized_keys`.
pub(crate) fn normalize_rel_path(raw: &Path) -> Option<PathBuf> {
    let text = raw.to_str()?;
    if text.contains('\0') {
        return None;
    }
    let mut out = PathBuf::new();
    for comp in raw.components() {
        match comp {
            Component::CurDir => {}
            Component::Normal(seg) => out.push(seg),
            Component::RootDir | Component::ParentDir | Component::Prefix(_) => return None,
        }
    }
    let norm = out.to_str()?;
    if norm.is_empty() || norm == ".ssh/authorized_keys" {
        return None;
    }
    Some(out)
}

/// Strictly validates a staged single-member `.tar.gz` archive (paths, symlink chains, modes,
/// entry count, uncompressed cap, gzip CRC32/ISIZE, and zero trailing bytes).
pub(crate) fn validate_tar_gz_file(file: &mut File) -> PortResult<u64> {
    file.seek(SeekFrom::Start(0))?;
    let gz = GzDecoder::new(BufReader::with_capacity(IO_BUF_BYTES, &*file));
    let mut archive = Archive::new(BoundedRead::new(gz, MAX_DECODED_TAR_STREAM_BYTES));
    let mut entry_count = 0usize;
    let mut total_bytes = 0u64;
    let mut symlinks = BTreeSet::new();
    let mut ancestors = BTreeSet::new();
    let mut symlink_resolved = Vec::new();
    {
        let entries = archive
            .entries()
            .map_err(|_| boxed(BundleError::InvalidFormat))?;
        for raw in entries {
            let entry = raw.map_err(|e| map_tar_err(&e))?;
            entry_count += 1;
            if entry_count > BUNDLE_MAX_USER_DATA_ENTRIES {
                return Err(boxed(BundleError::TooLarge));
            }
            let kind = entry.header().entry_type();
            if !matches!(kind, EntryType::Regular | EntryType::Directory | EntryType::Symlink) {
                return Err(boxed(BundleError::InvalidFormat));
            }
            let mode = entry
                .header()
                .mode()
                .map_err(|_| boxed(BundleError::InvalidFormat))?;
            if (mode & 0o7000) != 0 {
                return Err(boxed(BundleError::InvalidFormat));
            }
            let path = entry.path().map_err(|_| boxed(BundleError::InvalidFormat))?;
            let Some(rel) = normalize_rel_path(&path) else {
                return Err(boxed(BundleError::InvalidFormat));
            };
            if rel.to_str() == Some(".ssh")
                && (kind != EntryType::Directory || (mode & 0o700) != 0o700 || (mode & 0o022) != 0)
            {
                return Err(boxed(BundleError::InvalidFormat));
            }
            if has_strict_ancestor_in(&rel, &symlinks) {
                return Err(boxed(BundleError::InvalidFormat));
            }
            record_strict_ancestors(&rel, &mut ancestors);
            match kind {
                EntryType::Directory => {
                    if entry.size() != 0 {
                        return Err(boxed(BundleError::InvalidFormat));
                    }
                }
                EntryType::Symlink => {
                    if entry.size() != 0 || ancestors.contains(&rel) {
                        return Err(boxed(BundleError::InvalidFormat));
                    }
                    let target = entry
                        .link_name()
                        .map_err(|_| boxed(BundleError::InvalidFormat))?
                        .ok_or_else(|| boxed(BundleError::InvalidFormat))?;
                    let Some(resolved) = resolve_safe_symlink(&rel, &target) else {
                        return Err(boxed(BundleError::InvalidFormat));
                    };
                    symlinks.insert(rel);
                    symlink_resolved.push(resolved);
                }
                EntryType::Regular => {
                    total_bytes = total_bytes
                        .checked_add(entry.size())
                        .ok_or_else(|| boxed(BundleError::TooLarge))?;
                    if total_bytes > BUNDLE_MAX_USER_DATA_BYTES {
                        return Err(boxed(BundleError::TooLarge));
                    }
                }
                _ => return Err(boxed(BundleError::InvalidFormat)),
            }
        }
    }
    // Reject any symlink whose resolved target or `..`-popped prefix traverses or lands on another symlink.
    for resolved in &symlink_resolved {
        if symlink_hits_any(resolved, &symlinks) {
            return Err(boxed(BundleError::InvalidFormat));
        }
    }
    // Drain the gzip stream to verify CRC32/ISIZE, reject non-zero trailing tar bytes,
    // and reject concatenated multi-member gzip streams.
    let mut bounded = archive.into_inner();
    let mut drain = [0u8; 8192];
    loop {
        let n = bounded.read(&mut drain).map_err(|e| map_tar_err(&e))?;
        if n == 0 {
            break;
        }
        if !drain[..n].iter().all(|&b| b == 0) {
            return Err(boxed(BundleError::InvalidFormat));
        }
    }
    let mut buf_reader = bounded.into_inner().into_inner();
    let mut trailing = [0u8; 1];
    if buf_reader.read(&mut trailing)? != 0 {
        return Err(boxed(BundleError::InvalidFormat));
    }
    file.seek(SeekFrom::Start(0))?;
    Ok(total_bytes)
}

/// Sanitizes an uncompressed tar stream from a live guest into a bounded, space-checked `.tar.gz`.
/// Symlinks are buffered during pass 1 and filtered in pass 2 so symlink chains are rejected
/// regardless of tar entry order.
pub(super) fn sanitize_live_tar_to_gzip(tar_stream: &mut dyn Read, out_file: &mut File) -> PortResult<u64> {
    let space_writer = SpaceCheckedWriter::new(out_file)?;
    let gz = GzEncoder::new(BufWriter::with_capacity(IO_BUF_BYTES, space_writer), Compression::fast());
    let mut builder = Builder::new(gz);
    let mut archive = Archive::new(BoundedRead::new(tar_stream, MAX_DECODED_TAR_STREAM_BYTES));
    let mut seen_entries = 0usize;
    let mut kept_entries = 0usize;
    let mut total_bytes = 0u64;
    let mut ancestors = BTreeSet::new();
    let mut pending_symlinks = Vec::new();
    for raw in archive.entries()? {
        seen_entries += 1;
        if seen_entries > MAX_LIVE_SEEN_ENTRIES {
            return Err(boxed(BundleError::TooLarge));
        }
        let mut entry = raw.map_err(|e| map_tar_err(&e))?;
        let kind = entry.header().entry_type();
        if !matches!(kind, EntryType::Regular | EntryType::Directory | EntryType::Symlink) {
            continue;
        }
        let Ok(path) = entry.path() else { continue };
        let Some(rel) = normalize_rel_path(&path) else { continue };
        let Some(rel_str) = rel.to_str() else { continue };
        if !should_include_home_path(rel_str) || (rel_str == ".ssh" && kind != EntryType::Directory) {
            continue;
        }
        let mut mode = entry
            .header()
            .mode()
            .unwrap_or(if kind == EntryType::Directory { 0o755 } else { 0o644 })
            & 0o0777;
        if rel_str == ".ssh" && kind == EntryType::Directory {
            mode = (mode | 0o700) & !0o022;
        }
        let mtime = entry.header().mtime().unwrap_or(0);
        if kind == EntryType::Symlink {
            let Ok(Some(target)) = entry.link_name() else { continue };
            let Some(resolved) = resolve_safe_symlink(&rel, &target) else {
                continue;
            };
            if pending_symlinks.len() >= BUNDLE_MAX_USER_DATA_ENTRIES {
                return Err(boxed(BundleError::TooLarge));
            }
            pending_symlinks.push(PendingSymlink {
                rel,
                target: target.into_owned(),
                resolved,
                mode,
                mtime,
            });
            continue;
        }
        kept_entries += 1;
        if kept_entries > BUNDLE_MAX_USER_DATA_ENTRIES {
            return Err(boxed(BundleError::TooLarge));
        }
        record_strict_ancestors(&rel, &mut ancestors);
        let mut hdr = Header::new_gnu();
        hdr.set_entry_type(kind);
        hdr.set_mode(mode);
        hdr.set_uid(0);
        hdr.set_gid(0);
        hdr.set_mtime(mtime);
        if kind == EntryType::Directory {
            hdr.set_size(0);
            builder.append_data(&mut hdr, &rel, io::empty())?;
        } else {
            let size = entry.size();
            total_bytes = total_bytes
                .checked_add(size)
                .ok_or_else(|| boxed(BundleError::TooLarge))?;
            if total_bytes > BUNDLE_MAX_USER_DATA_BYTES {
                return Err(boxed(BundleError::TooLarge));
            }
            hdr.set_size(size);
            builder.append_data(&mut hdr, &rel, &mut entry)?;
        }
    }
    emit_filtered_symlinks(&mut builder, pending_symlinks, &ancestors, &mut kept_entries)?;
    let gz = builder.into_inner()?;
    let mut buffered = gz.finish()?;
    buffered.flush()?;
    drop(buffered);
    out_file.sync_all()?;
    Ok(total_bytes)
}

fn map_tar_err(e: &io::Error) -> anclav_app::AdapterError {
    if e.kind() == io::ErrorKind::FileTooLarge {
        boxed(BundleError::TooLarge)
    } else {
        boxed(BundleError::InvalidFormat)
    }
}

struct BoundedRead<R> {
    inner: R,
    remaining: u64,
}

impl<R> BoundedRead<R> {
    const fn new(inner: R, limit: u64) -> Self {
        Self { inner, remaining: limit }
    }

    fn into_inner(self) -> R {
        self.inner
    }
}

impl<R: Read> Read for BoundedRead<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let want = usize::try_from(self.remaining.min(buf.len() as u64)).unwrap_or(buf.len());
        if want == 0 {
            let mut probe = [0u8; 1];
            return match self.inner.read(&mut probe)? {
                0 => Ok(0),
                _ => Err(io::Error::new(io::ErrorKind::FileTooLarge, "tar stream too large")),
            };
        }
        let n = self.inner.read(&mut buf[..want])?;
        self.remaining = self.remaining.saturating_sub(n as u64);
        Ok(n)
    }
}
