//! Shared pure-Rust, zero-`unsafe` ZIP Central Directory and Local File Header
//! reader supporting both in-memory slices and streaming `Read + Seek` inputs.
//!
//! Callers keep their own path validation (`ZipSlip`), symlink policy, and
//! extraction logic; this module unifies the low-level EOCD/CD/LFH parsing,
//! path-collision tracking, bounded deflate, and CRC-32 verification.

#[path = "zip_read_stream.rs"]
mod stream;

use std::collections::HashSet;
use std::io::{self, Read};

use flate2::read::DeflateDecoder;
use thiserror::Error;

pub use stream::{read_cd_from_reader, read_entry_bytes_from_reader, seek_lfh_data, stream_entry_to_writer};

pub const ZIP_EOCD_SIG: u32 = 0x0605_4b50;
pub const ZIP_CD_SIG: u32 = 0x0201_4b50;
pub const ZIP_LFH_SIG: u32 = 0x0403_4b50;
pub const ZIP_EOCD_FIXED_BYTES: usize = 22;
pub const ZIP_CD_FIXED_BYTES: usize = 46;
pub const ZIP_LFH_FIXED_BYTES: usize = 30;
pub const ZIP_EOCD_COMMENT_MAX: usize = 65_535;
pub const ZIP_METHOD_STORED: u16 = 0;
pub const ZIP_METHOD_DEFLATE: u16 = 8;

/// Unix `S_IFMT` mask and standard file types in the upper 16 bits of external attributes.
pub const ZIP_UNIX_MODE_MASK: u32 = 0o170_000;
pub const ZIP_UNIX_IFREG: u32 = 0o100_000;
pub const ZIP_UNIX_IFDIR: u32 = 0o040_000;
pub const ZIP_UNIX_IFLNK: u32 = 0o120_000;

/// Failure while parsing or reading a ZIP archive.
#[derive(Debug, Error)]
pub enum ZipError {
    #[error("malformed ZIP archive")]
    Malformed,
    #[error("invalid ZIP entry count")]
    TooManyEntries,
    #[error("ZIP central directory exceeds size limit")]
    CentralDirTooLarge,
    #[error("unsupported ZIP compression method")]
    UnsupportedMethod,
    #[error("ZIP entry unpacked size mismatch")]
    SizeMismatch,
    #[error("ZIP entry CRC-32 mismatch")]
    CrcMismatch,
    #[error("duplicate or colliding archive entry path")]
    PathCollision,
    #[error("I/O error reading ZIP archive: {0}")]
    Io(#[from] io::Error),
}

/// Parsed End-of-Central-Directory record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZipEocd {
    pub disk_num: u16,
    pub cd_disk: u16,
    pub disk_entries: u16,
    pub total_entries: u16,
    pub cd_size: u32,
    pub cd_offset: u32,
    /// Offset of the EOCD signature within the scanned slice.
    pub eocd_offset: usize,
}

/// Zero-copy view of one Central Directory header record.
#[derive(Debug, Clone, Copy)]
pub struct ZipCdRecord<'a> {
    pub version_made_by: u16,
    pub version_needed: u16,
    pub flags: u16,
    pub method: u16,
    pub mod_time: u16,
    pub mod_date: u16,
    pub crc32: u32,
    pub comp_size: u32,
    pub uncomp_size: u32,
    pub disk_start: u16,
    pub int_attrs: u16,
    pub ext_attrs: u32,
    pub local_offset: u32,
    pub name: &'a [u8],
    pub extra: &'a [u8],
    pub comment: &'a [u8],
}

/// Locator and integrity metadata needed to read one ZIP entry's payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZipEntrySpec {
    pub local_offset: u64,
    pub method: u16,
    pub comp_size: u64,
    pub uncomp_size: u64,
    pub crc32: u32,
}

impl From<ZipCdRecord<'_>> for ZipEntrySpec {
    fn from(rec: ZipCdRecord<'_>) -> Self {
        Self {
            local_offset: u64::from(rec.local_offset),
            method: rec.method,
            comp_size: u64::from(rec.comp_size),
            uncomp_size: u64::from(rec.uncomp_size),
            crc32: rec.crc32,
        }
    }
}

/// Parsed Local File Header fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZipLfhHeader {
    pub version_needed: u16,
    pub flags: u16,
    pub name_len: usize,
    pub extra_len: usize,
    pub data_start: u64,
}

/// Tracks normalized archive paths to reject duplicate entries and
/// file/directory prefix collisions (e.g. file `a` alongside `a/b`).
#[derive(Debug, Default)]
pub struct ZipPathTracker {
    seen_files: HashSet<String>,
    seen_dirs: HashSet<String>,
    explicit_dirs: HashSet<String>,
}

impl ZipPathTracker {
    pub fn with_capacity(count: usize) -> Self {
        Self {
            seen_files: HashSet::with_capacity(count),
            seen_dirs: HashSet::new(),
            explicit_dirs: HashSet::new(),
        }
    }

    pub fn record(&mut self, path: &str, is_dir: bool) -> Result<(), ZipError> {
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
            if self.seen_files.contains(&prefix) {
                return Err(ZipError::PathCollision);
            }
            self.seen_dirs.insert(prefix.clone());
        }
        if is_dir {
            if self.seen_files.contains(path) || !self.explicit_dirs.insert(path.to_owned()) {
                return Err(ZipError::PathCollision);
            }
            self.seen_dirs.insert(path.to_owned());
        } else if self.seen_dirs.contains(path) || !self.seen_files.insert(path.to_owned()) {
            return Err(ZipError::PathCollision);
        }
        Ok(())
    }
}

/// Scans `tail` backwards (at most `ZIP_EOCD_FIXED_BYTES + ZIP_EOCD_COMMENT_MAX`
/// bytes from the end) for a valid End-of-Central-Directory record.
pub fn find_eocd(tail: &[u8]) -> Option<ZipEocd> {
    if tail.len() < ZIP_EOCD_FIXED_BYTES {
        return None;
    }
    let min = tail
        .len()
        .saturating_sub(ZIP_EOCD_FIXED_BYTES + ZIP_EOCD_COMMENT_MAX);
    let mut i = tail.len() - ZIP_EOCD_FIXED_BYTES;
    loop {
        if u32_le(tail, i) == Some(ZIP_EOCD_SIG) {
            let comment_len = usize::from(u16_le(tail, i + 20)?);
            if i + ZIP_EOCD_FIXED_BYTES + comment_len == tail.len() {
                return Some(ZipEocd {
                    disk_num: u16_le(tail, i + 4)?,
                    cd_disk: u16_le(tail, i + 6)?,
                    disk_entries: u16_le(tail, i + 8)?,
                    total_entries: u16_le(tail, i + 10)?,
                    cd_size: u32_le(tail, i + 12)?,
                    cd_offset: u32_le(tail, i + 16)?,
                    eocd_offset: i,
                });
            }
        }
        if i == min {
            return None;
        }
        i -= 1;
    }
}

/// Parses `expected_count` Central Directory entries from `cd`, returning the
/// parsed records and the byte offset immediately after the last record.
pub fn parse_cd_entries(cd: &[u8], expected_count: usize) -> Result<(Vec<ZipCdRecord<'_>>, usize), ZipError> {
    let mut at = 0usize;
    let mut entries = Vec::with_capacity(expected_count.min(cd.len() / ZIP_CD_FIXED_BYTES));
    for _ in 0..expected_count {
        let fixed_end = at.checked_add(ZIP_CD_FIXED_BYTES).ok_or(ZipError::Malformed)?;
        if fixed_end > cd.len() || u32_le(cd, at) != Some(ZIP_CD_SIG) {
            return Err(ZipError::Malformed);
        }
        let name_len = usize::from(u16_le(cd, at + 28).ok_or(ZipError::Malformed)?);
        let extra_len = usize::from(u16_le(cd, at + 30).ok_or(ZipError::Malformed)?);
        let comment_len = usize::from(u16_le(cd, at + 32).ok_or(ZipError::Malformed)?);
        let name_end = fixed_end.checked_add(name_len).ok_or(ZipError::Malformed)?;
        let extra_end = name_end.checked_add(extra_len).ok_or(ZipError::Malformed)?;
        let next = extra_end.checked_add(comment_len).ok_or(ZipError::Malformed)?;
        if next > cd.len() {
            return Err(ZipError::Malformed);
        }
        entries.push(ZipCdRecord {
            version_made_by: u16_le(cd, at + 4).ok_or(ZipError::Malformed)?,
            version_needed: u16_le(cd, at + 6).ok_or(ZipError::Malformed)?,
            flags: u16_le(cd, at + 8).ok_or(ZipError::Malformed)?,
            method: u16_le(cd, at + 10).ok_or(ZipError::Malformed)?,
            mod_time: u16_le(cd, at + 12).ok_or(ZipError::Malformed)?,
            mod_date: u16_le(cd, at + 14).ok_or(ZipError::Malformed)?,
            crc32: u32_le(cd, at + 16).ok_or(ZipError::Malformed)?,
            comp_size: u32_le(cd, at + 20).ok_or(ZipError::Malformed)?,
            uncomp_size: u32_le(cd, at + 24).ok_or(ZipError::Malformed)?,
            disk_start: u16_le(cd, at + 34).ok_or(ZipError::Malformed)?,
            int_attrs: u16_le(cd, at + 36).ok_or(ZipError::Malformed)?,
            ext_attrs: u32_le(cd, at + 38).ok_or(ZipError::Malformed)?,
            local_offset: u32_le(cd, at + 42).ok_or(ZipError::Malformed)?,
            name: &cd[fixed_end..name_end],
            extra: &cd[name_end..extra_end],
            comment: &cd[extra_end..next],
        });
        at = next;
    }
    Ok((entries, at))
}

/// Parsed Local File Header fields together with zero-copy slices into an
/// in-memory archive.
#[derive(Debug, Clone, Copy)]
pub struct ZipLfhSlice<'a> {
    pub header: ZipLfhHeader,
    pub name: &'a [u8],
    pub extra: &'a [u8],
    pub raw_data: &'a [u8],
}

/// Parses a Local File Header in `archive` at `local_offset`, returning the
/// header along with zero-copy name, extra, and compressed-data slices.
pub fn read_lfh_from_slice(
    archive: &[u8],
    local_offset: usize,
    comp_size: usize,
) -> Result<ZipLfhSlice<'_>, ZipError> {
    let fixed_end = local_offset
        .checked_add(ZIP_LFH_FIXED_BYTES)
        .ok_or(ZipError::Malformed)?;
    if fixed_end > archive.len() || u32_le(archive, local_offset) != Some(ZIP_LFH_SIG) {
        return Err(ZipError::Malformed);
    }
    let version_needed = u16_le(archive, local_offset + 4).ok_or(ZipError::Malformed)?;
    let flags = u16_le(archive, local_offset + 6).ok_or(ZipError::Malformed)?;
    let name_len = usize::from(u16_le(archive, local_offset + 26).ok_or(ZipError::Malformed)?);
    let extra_len = usize::from(u16_le(archive, local_offset + 28).ok_or(ZipError::Malformed)?);
    let extra_start = fixed_end.checked_add(name_len).ok_or(ZipError::Malformed)?;
    let data_start = extra_start.checked_add(extra_len).ok_or(ZipError::Malformed)?;
    let data_end = data_start.checked_add(comp_size).ok_or(ZipError::Malformed)?;
    if data_end > archive.len() {
        return Err(ZipError::Malformed);
    }
    let header = ZipLfhHeader {
        version_needed,
        flags,
        name_len,
        extra_len,
        data_start: u64::try_from(data_start).map_err(|_| ZipError::Malformed)?,
    };
    Ok(ZipLfhSlice {
        header,
        name: &archive[fixed_end..extra_start],
        extra: &archive[extra_start..data_start],
        raw_data: &archive[data_start..data_end],
    })
}

/// Reads, inflates (when deflated), bounds-checks, and CRC-32-verifies one
/// entry from an in-memory ZIP slice.
pub fn read_entry_bytes_from_slice(
    archive: &[u8],
    spec: ZipEntrySpec,
    max_uncomp: usize,
) -> Result<Vec<u8>, ZipError> {
    let local_offset = usize::try_from(spec.local_offset).map_err(|_| ZipError::Malformed)?;
    let comp_size = usize::try_from(spec.comp_size).map_err(|_| ZipError::Malformed)?;
    let uncomp_size = usize::try_from(spec.uncomp_size).map_err(|_| ZipError::SizeMismatch)?;
    if uncomp_size > max_uncomp {
        return Err(ZipError::SizeMismatch);
    }
    let raw = read_lfh_from_slice(archive, local_offset, comp_size)?.raw_data;
    let out = match spec.method {
        ZIP_METHOD_STORED => {
            if raw.len() != uncomp_size {
                return Err(ZipError::SizeMismatch);
            }
            raw.to_vec()
        }
        ZIP_METHOD_DEFLATE => {
            let cap = u64::try_from(uncomp_size).unwrap_or(u64::MAX);
            let mut dec = DeflateDecoder::new(raw).take(cap.saturating_add(1));
            let mut buf = Vec::with_capacity(uncomp_size.min(1024 * 1024));
            dec.read_to_end(&mut buf)?;
            if buf.len() != uncomp_size {
                return Err(ZipError::SizeMismatch);
            }
            buf
        }
        _ => return Err(ZipError::UnsupportedMethod),
    };
    if crc32fast::hash(&out) != spec.crc32 {
        return Err(ZipError::CrcMismatch);
    }
    Ok(out)
}

pub fn u16_le(buf: &[u8], at: usize) -> Option<u16> {
    let end = at.checked_add(2)?;
    let slice: [u8; 2] = buf.get(at..end)?.try_into().ok()?;
    Some(u16::from_le_bytes(slice))
}

pub fn u32_le(buf: &[u8], at: usize) -> Option<u32> {
    let end = at.checked_add(4)?;
    let slice: [u8; 4] = buf.get(at..end)?.try_into().ok()?;
    Some(u32::from_le_bytes(slice))
}

#[cfg(test)]
#[path = "zip_read_tests.rs"]
mod tests;
