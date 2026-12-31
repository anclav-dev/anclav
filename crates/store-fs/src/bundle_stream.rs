//! Framed, streaming, gzip-compressed entry container carried inside the AEAD stream.
//! Fixed typed entry kinds (`Manifest`, `Profile`, `Secrets`, `Disk`) eliminate path traversal;
//! bounded 64 KiB sub-frames cap compressed and uncompressed bytes with a trailing SHA-256.

use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom, Write};

use anclav_domain::{BUNDLE_MAX_DISK_BYTES, BundleError};
use flate2::Compression;
use flate2::bufread::GzDecoder;
use flate2::write::GzEncoder;
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use crate::bundle_crypto::io_to_bundle_err;
#[path = "bundle_frames.rs"]
mod frames;
use frames::{FrameReader, FrameWriter};

pub(crate) const MAX_MANIFEST_BYTES: u64 = 1024 * 1024;
pub(crate) const MAX_PROFILE_BYTES: u64 = 1024 * 1024;
pub(crate) const MAX_SECRETS_BYTES: u64 = 2 * 1024 * 1024;
pub(crate) const MAX_DISK_BYTES: u64 = BUNDLE_MAX_DISK_BYTES;

const STREAM_BUF_BYTES: usize = 64 * 1024;
const SHA256_LEN: usize = 32;
const COMPRESSED_OVERHEAD_BYTES: u64 = 256 * 1024;

/// Separates bundle format/auth errors from host filesystem I/O errors (e.g. `ENOSPC`).
#[derive(Debug)]
pub(crate) enum StreamError {
    Bundle(BundleError),
    Io(io::Error),
}

impl From<BundleError> for StreamError {
    fn from(err: BundleError) -> Self {
        Self::Bundle(err)
    }
}

/// Fixed entry kinds inside a `.anclav` bundle stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum EntryKind {
    End = 0,
    Manifest = 1,
    Profile = 2,
    Secrets = 3,
    Disk = 4,
    UserData = 5,
}

impl EntryKind {
    pub(crate) fn from_byte(b: u8) -> Result<Self, BundleError> {
        match b {
            0 => Ok(Self::End),
            1 => Ok(Self::Manifest),
            2 => Ok(Self::Profile),
            3 => Ok(Self::Secrets),
            4 => Ok(Self::Disk),
            5 => Ok(Self::UserData),
            _ => Err(BundleError::InvalidPassphraseOrCorrupt),
        }
    }
}

/// Per-entry payload compression mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum EntryCompression {
    None = 0,
    Gzip = 1,
}

impl EntryCompression {
    fn from_byte(b: u8) -> Result<Self, BundleError> {
        match b {
            0 => Ok(Self::None),
            1 => Ok(Self::Gzip),
            _ => Err(BundleError::InvalidPassphraseOrCorrupt),
        }
    }
}

/// Writes the end-of-container marker (`EntryKind::End`).
pub(crate) fn write_end_marker(w: &mut impl Write) -> io::Result<()> {
    w.write_all(&[EntryKind::End as u8])
}

/// Reads the next entry kind byte from the stream.
pub(crate) fn read_entry_kind(r: &mut impl Read) -> Result<EntryKind, BundleError> {
    let mut b = [0u8; 1];
    r.read_exact(&mut b).map_err(io_to_bundle_err)?;
    EntryKind::from_byte(b[0])
}

/// Writes an in-memory byte slice as a framed entry with SHA-256 footer.
pub(crate) fn write_bytes_entry(
    w: &mut impl Write,
    kind: EntryKind,
    compression: EntryCompression,
    bytes: &[u8],
) -> io::Result<()> {
    let declared = u64::try_from(bytes.len()).map_err(|_| io::Error::other("entry size overflow"))?;
    write_entry_header(w, kind, compression, declared)?;
    let digest: [u8; SHA256_LEN] = Sha256::digest(bytes).into();
    match compression {
        EntryCompression::None => {
            let mut fw = FrameWriter(w);
            fw.write_all(bytes)?;
            fw.finish()?;
        }
        EntryCompression::Gzip => {
            let mut gz = GzEncoder::new(FrameWriter(w), Compression::fast());
            gz.write_all(bytes)?;
            gz.finish()?.finish()?;
        }
    }
    w.write_all(&digest)
}

/// Streams `file` (exactly `expected_len` bytes) into a framed gzip entry without buffering in RAM.
pub(crate) fn write_file_entry(
    w: &mut impl Write,
    kind: EntryKind,
    file: &mut File,
    expected_len: u64,
) -> io::Result<()> {
    write_entry_header(w, kind, EntryCompression::Gzip, expected_len)?;
    let mut hasher = Sha256::new();
    let mut gz = GzEncoder::new(FrameWriter(w), Compression::fast());
    let mut buf = vec![0u8; STREAM_BUF_BYTES];
    let mut remaining = expected_len;
    while remaining > 0 {
        let want = usize::try_from(remaining.min(buf.len() as u64)).unwrap_or(buf.len());
        let n = file.read(&mut buf[..want])?;
        if n == 0 {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "disk file shrank during bundle export",
            ));
        }
        hasher.update(&buf[..n]);
        gz.write_all(&buf[..n])?;
        remaining -= n as u64;
    }
    let fw = gz.finish()?;
    fw.finish()?;
    let digest: [u8; SHA256_LEN] = hasher.finalize().into();
    w.write_all(&digest)
}

/// Streams `file` (exactly `expected_len` bytes) into a framed uncompressed entry with SHA-256 footer.
/// Used for already-compressed streams such as gzipped portable user-data archives.
pub(crate) fn write_raw_file_entry(
    w: &mut impl Write,
    kind: EntryKind,
    file: &mut File,
    expected_len: u64,
) -> io::Result<()> {
    write_entry_header(w, kind, EntryCompression::None, expected_len)?;
    let mut hasher = Sha256::new();
    let mut fw = FrameWriter(w);
    let mut buf = vec![0u8; STREAM_BUF_BYTES];
    let mut remaining = expected_len;
    while remaining > 0 {
        let want = usize::try_from(remaining.min(buf.len() as u64)).unwrap_or(buf.len());
        let n = file.read(&mut buf[..want])?;
        if n == 0 {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "staged file shrank during bundle export",
            ));
        }
        hasher.update(&buf[..n]);
        fw.write_all(&buf[..n])?;
        remaining -= n as u64;
    }
    fw.finish()?;
    let digest: [u8; SHA256_LEN] = hasher.finalize().into();
    w.write_all(&digest)
}

/// Streams a framed entry directly into `out_file`, verifying its declared length and SHA-256.
pub(crate) fn read_entry_to_file(
    r: &mut impl Read,
    max_bytes: u64,
    out_file: &mut File,
    mut before_write: impl FnMut(&File, u64) -> io::Result<()>,
) -> Result<u64, StreamError> {
    let (compression, declared) = read_entry_meta(r, max_bytes)?;
    stream_decode_entry(r, compression, declared, compressed_cap(max_bytes), |chunk| {
        before_write(out_file, chunk.len() as u64)?;
        out_file.write_all(chunk)
    })
}

/// Reads an entry (after its `EntryKind` byte was read) into a zeroizing buffer with strict caps.
pub(crate) fn read_entry_to_vec(
    r: &mut impl Read,
    max_bytes: u64,
) -> Result<Zeroizing<Vec<u8>>, BundleError> {
    let (compression, declared) = read_entry_meta(r, max_bytes)?;
    let cap = usize::try_from(declared).map_err(|_| BundleError::TooLarge)?;
    let mut out = Zeroizing::new(Vec::with_capacity(cap.min(STREAM_BUF_BYTES)));
    stream_decode_entry(r, compression, declared, compressed_cap(max_bytes), |chunk| {
        out.extend_from_slice(chunk);
        Ok(())
    })
    .map_err(|e| match e {
        StreamError::Bundle(b) => b,
        StreamError::Io(_) => BundleError::InvalidPassphraseOrCorrupt,
    })?;
    Ok(out)
}

/// Streams a `Disk` entry into `out_file`, skipping all-zero chunks to keep the disk sparse.
/// Preserves real host filesystem I/O errors (such as `ENOSPC`) separately from bundle corruption.
pub(crate) fn read_entry_to_sparse_file(
    r: &mut impl Read,
    max_bytes: u64,
    out_file: &mut File,
    mut before_write: impl FnMut(&File, u64, bool) -> io::Result<()>,
) -> Result<u64, StreamError> {
    let (compression, declared) = read_entry_meta(r, max_bytes)?;
    let mut pending_zeros: u64 = 0;
    let total = stream_decode_entry(r, compression, declared, compressed_cap(max_bytes), |chunk| {
        if chunk.iter().all(|&b| b == 0) {
            pending_zeros = pending_zeros
                .checked_add(chunk.len() as u64)
                .ok_or_else(|| io::Error::other("sparse offset overflow"))?;
        } else {
            before_write(out_file, chunk.len() as u64, pending_zeros > 0)?;
            if pending_zeros > 0 {
                let skip =
                    i64::try_from(pending_zeros).map_err(|_| io::Error::other("sparse seek overflow"))?;
                out_file.seek(SeekFrom::Current(skip))?;
                pending_zeros = 0;
            }
            out_file.write_all(chunk)?;
        }
        Ok(())
    })?;
    out_file.set_len(total).map_err(StreamError::Io)?;
    Ok(total)
}

pub(crate) fn compressed_cap(max_uncompressed: u64) -> u64 {
    max_uncompressed
        .saturating_add(max_uncompressed / 4)
        .saturating_add(COMPRESSED_OVERHEAD_BYTES)
}

fn write_entry_header(
    w: &mut impl Write,
    kind: EntryKind,
    compression: EntryCompression,
    declared_len: u64,
) -> io::Result<()> {
    w.write_all(&[kind as u8, compression as u8])?;
    w.write_all(&declared_len.to_le_bytes())
}

fn read_entry_meta(r: &mut impl Read, max_bytes: u64) -> Result<(EntryCompression, u64), BundleError> {
    let mut meta = [0u8; 9];
    r.read_exact(&mut meta).map_err(io_to_bundle_err)?;
    let compression = EntryCompression::from_byte(meta[0])?;
    let declared = u64::from_le_bytes([
        meta[1], meta[2], meta[3], meta[4], meta[5], meta[6], meta[7], meta[8],
    ]);
    if declared > max_bytes {
        return Err(BundleError::TooLarge);
    }
    Ok((compression, declared))
}

pub(crate) fn stream_decode_entry(
    r: &mut impl Read,
    compression: EntryCompression,
    declared: u64,
    max_compressed: u64,
    mut sink: impl FnMut(&[u8]) -> io::Result<()>,
) -> Result<u64, StreamError> {
    let mut hasher = Sha256::new();
    let mut total: u64 = 0;
    let mut buf = Zeroizing::new(vec![0u8; STREAM_BUF_BYTES]);
    match compression {
        EntryCompression::None => {
            let mut fr = FrameReader::new(r, max_compressed);
            let res = decode_loop(&mut fr, declared, &mut buf, &mut hasher, &mut total, &mut sink);
            fr.finish(res)?;
        }
        EntryCompression::Gzip => {
            let mut gz = GzDecoder::new(BufReader::new(FrameReader::new(r, max_compressed)));
            let res = decode_loop(&mut gz, declared, &mut buf, &mut hasher, &mut total, &mut sink);
            let br = gz.into_inner();
            let trailing_in_buf = !br.buffer().is_empty();
            br.into_inner().finish(res)?;
            if trailing_in_buf {
                return Err(BundleError::InvalidPassphraseOrCorrupt.into());
            }
        }
    }
    if total != declared {
        return Err(BundleError::InvalidPassphraseOrCorrupt.into());
    }
    let mut expected_sha = [0u8; SHA256_LEN];
    r.read_exact(&mut expected_sha)
        .map_err(|e| StreamError::Bundle(io_to_bundle_err(e)))?;
    if <[u8; SHA256_LEN]>::from(hasher.finalize()) != expected_sha {
        return Err(BundleError::InvalidPassphraseOrCorrupt.into());
    }
    Ok(total)
}

fn decode_loop(
    reader: &mut impl Read,
    declared: u64,
    buf: &mut [u8],
    hasher: &mut Sha256,
    total: &mut u64,
    sink: &mut impl FnMut(&[u8]) -> io::Result<()>,
) -> Result<(), StreamError> {
    loop {
        let n = reader
            .read(buf)
            .map_err(|e| StreamError::Bundle(io_to_bundle_err(e)))?;
        if n == 0 {
            return Ok(());
        }
        *total = total.checked_add(n as u64).ok_or(BundleError::TooLarge)?;
        if *total > declared {
            return Err(BundleError::TooLarge.into());
        }
        hasher.update(&buf[..n]);
        sink(&buf[..n]).map_err(StreamError::Io)?;
    }
}
