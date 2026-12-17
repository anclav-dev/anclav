//! Streaming (`Read + Seek`) ZIP Central Directory and entry readers.

use std::io::{Read, Seek, SeekFrom, Write};

use flate2::read::DeflateDecoder;

use super::{
    ZIP_EOCD_COMMENT_MAX, ZIP_EOCD_FIXED_BYTES, ZIP_LFH_FIXED_BYTES, ZIP_LFH_SIG, ZIP_METHOD_DEFLATE,
    ZIP_METHOD_STORED, ZipEntrySpec, ZipEocd, ZipError, ZipLfhHeader, find_eocd, u16_le, u32_le,
};

/// Reads the EOCD and raw Central Directory bytes from a seekable stream
/// without buffering the entire archive in memory.
pub fn read_cd_from_reader<R: Read + Seek>(
    reader: &mut R,
    total_len: u64,
    max_entries: usize,
    max_cd_bytes: u64,
) -> Result<(ZipEocd, Vec<u8>), ZipError> {
    let fixed_u64 = ZIP_EOCD_FIXED_BYTES as u64;
    if total_len < fixed_u64 {
        return Err(ZipError::Malformed);
    }
    let tail_len = total_len.min(fixed_u64 + ZIP_EOCD_COMMENT_MAX as u64);
    reader.seek(SeekFrom::Start(total_len - tail_len))?;
    let mut tail = vec![0u8; usize::try_from(tail_len).map_err(|_| ZipError::Malformed)?];
    reader.read_exact(&mut tail)?;
    let eocd = find_eocd(&tail).ok_or(ZipError::Malformed)?;
    let count = usize::from(eocd.total_entries);
    if count == 0 || count > max_entries {
        return Err(ZipError::TooManyEntries);
    }
    let cd_size = u64::from(eocd.cd_size);
    if cd_size > max_cd_bytes {
        return Err(ZipError::CentralDirTooLarge);
    }
    let cd_offset = u64::from(eocd.cd_offset);
    if cd_offset.checked_add(cd_size).is_none_or(|end| end > total_len) {
        return Err(ZipError::Malformed);
    }
    reader.seek(SeekFrom::Start(cd_offset))?;
    let mut cd = vec![0u8; usize::try_from(cd_size).map_err(|_| ZipError::CentralDirTooLarge)?];
    reader.read_exact(&mut cd)?;
    Ok((eocd, cd))
}

/// Validates a Local File Header in a seekable stream and seeks `reader` to
/// the start of the entry's compressed data.
pub fn seek_lfh_data<R: Read + Seek>(
    reader: &mut R,
    total_len: u64,
    local_offset: u64,
    comp_size: u64,
) -> Result<ZipLfhHeader, ZipError> {
    let fixed_u64 = ZIP_LFH_FIXED_BYTES as u64;
    if local_offset
        .checked_add(fixed_u64)
        .is_none_or(|end| end > total_len)
    {
        return Err(ZipError::Malformed);
    }
    reader.seek(SeekFrom::Start(local_offset))?;
    let mut hdr = [0u8; ZIP_LFH_FIXED_BYTES];
    reader.read_exact(&mut hdr)?;
    if u32_le(&hdr, 0) != Some(ZIP_LFH_SIG) {
        return Err(ZipError::Malformed);
    }
    let version_needed = u16_le(&hdr, 4).ok_or(ZipError::Malformed)?;
    let flags = u16_le(&hdr, 6).ok_or(ZipError::Malformed)?;
    let name_len = usize::from(u16_le(&hdr, 26).ok_or(ZipError::Malformed)?);
    let extra_len = usize::from(u16_le(&hdr, 28).ok_or(ZipError::Malformed)?);
    let data_start = local_offset
        .checked_add(fixed_u64)
        .and_then(|v| v.checked_add(name_len as u64))
        .and_then(|v| v.checked_add(extra_len as u64))
        .ok_or(ZipError::Malformed)?;
    if data_start
        .checked_add(comp_size)
        .is_none_or(|end| end > total_len)
    {
        return Err(ZipError::Malformed);
    }
    reader.seek(SeekFrom::Start(data_start))?;
    Ok(ZipLfhHeader {
        version_needed,
        flags,
        name_len,
        extra_len,
        data_start,
    })
}

/// Streams a compressed entry (`raw` already limited to `spec.comp_size` bytes)
/// to `out`, enforcing exact `spec.uncomp_size` bytes and `spec.crc32`.
pub fn stream_entry_to_writer<R: Read, W: Write>(
    raw: R,
    spec: ZipEntrySpec,
    out: &mut W,
    buf: &mut [u8],
) -> Result<u64, ZipError> {
    let mut hasher = crc32fast::Hasher::new();
    let written = match spec.method {
        ZIP_METHOD_STORED => copy_and_hash(raw, out, &mut hasher, spec.uncomp_size, buf)?,
        ZIP_METHOD_DEFLATE => {
            copy_and_hash(DeflateDecoder::new(raw), out, &mut hasher, spec.uncomp_size, buf)?
        }
        _ => return Err(ZipError::UnsupportedMethod),
    };
    if written != spec.uncomp_size {
        return Err(ZipError::SizeMismatch);
    }
    if hasher.finalize() != spec.crc32 {
        return Err(ZipError::CrcMismatch);
    }
    Ok(written)
}

/// Reads a bounded small entry (e.g. a symlink target) from a seekable stream
/// into memory with exact size and CRC-32 verification.
pub fn read_entry_bytes_from_reader<R: Read + Seek>(
    reader: &mut R,
    total_len: u64,
    spec: ZipEntrySpec,
    max_uncomp: usize,
) -> Result<Vec<u8>, ZipError> {
    let expected = usize::try_from(spec.uncomp_size).map_err(|_| ZipError::SizeMismatch)?;
    if expected > max_uncomp {
        return Err(ZipError::SizeMismatch);
    }
    seek_lfh_data(reader, total_len, spec.local_offset, spec.comp_size)?;
    let raw = reader.by_ref().take(spec.comp_size);
    let mut out = Vec::with_capacity(expected.min(64 * 1024));
    let mut buf = [0u8; 4096];
    stream_entry_to_writer(raw, spec, &mut out, &mut buf)?;
    Ok(out)
}

fn copy_and_hash<R: Read, W: Write>(
    mut reader: R,
    out: &mut W,
    hasher: &mut crc32fast::Hasher,
    expected: u64,
    buf: &mut [u8],
) -> Result<u64, ZipError> {
    let mut limited = reader.by_ref().take(expected.saturating_add(1));
    let mut total = 0u64;
    loop {
        let n = limited.read(buf)?;
        if n == 0 {
            break;
        }
        total = total.saturating_add(n as u64);
        if total > expected {
            return Err(ZipError::SizeMismatch);
        }
        let chunk = &buf[..n];
        hasher.update(chunk);
        out.write_all(chunk)?;
    }
    Ok(total)
}
