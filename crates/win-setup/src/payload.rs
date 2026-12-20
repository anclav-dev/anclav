//! Self-extracting zstd payload packer, Authenticode-safe footer locator,
//! SHA-256 verifier, and path-safe extractor for `anclav-win-setup`.

use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use anclav_win_host::{check_path_and_ancestors_safe, validate_win_path_lexical};
use sha2::{Digest, Sha256};

const STREAM_MAGIC: &[u8; 8] = b"ANCLAVPK";
const FOOTER_MAGIC: &[u8; 8] = b"ANCLAVSF";
const STREAM_VERSION: u32 = 1;
const FOOTER_LEN: u64 = 64;
const MIN_STREAM_LEN: u64 = 16;
const MAX_FILE_COUNT: u32 = 50_000;
const MAX_UNCOMPRESSED_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const ZSTD_LEVEL: i32 = 9;
static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// Metadata parsed from the 64-byte `ANCLAVSF` trailer of a packed installer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PayloadMeta {
    pub payload_offset: u64,
    pub payload_len: u64,
    pub uncompressed_len: u64,
    pub sha256: [u8; 32],
}

struct HashCountWriter<W> {
    inner: W,
    hasher: Option<Sha256>,
    written: u64,
}

impl<W: Write> Write for HashCountWriter<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.inner.write(buf)?;
        if let Some(h) = &mut self.hasher {
            h.update(&buf[..n]);
        }
        self.written = self.written.saturating_add(n as u64);
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

/// Packs `stub_exe` + zstd-compressed `staging_dir` + 64-byte `ANCLAVSF` footer into `out_exe`.
pub fn pack_installer(stub_exe: &Path, staging_dir: &Path, out_exe: &Path) -> Result<u64, String> {
    let mut entries = Vec::new();
    collect_staging_files(staging_dir, staging_dir, &mut entries)?;
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    if entries.is_empty() {
        return Err("staging directory contains no files to pack".into());
    }
    let file_count = u32::try_from(entries.len()).map_err(|_| "too many files".to_owned())?;
    if file_count > MAX_FILE_COUNT {
        return Err(format!("too many files to pack: {file_count} (max {MAX_FILE_COUNT})"));
    }
    if let Some(parent) = out_exe.parent() && !parent.as_os_str().is_empty() {
        fs::create_dir_all(parent).map_err(|e| format!("create output parent: {e}"))?;
    }
    let mut stub = File::open(stub_exe).map_err(|e| format!("open stub exe: {e}"))?;
    let mut out = File::create(out_exe).map_err(|e| format!("create output exe: {e}"))?;
    let payload_offset = io::copy(&mut stub, &mut out).map_err(|e| format!("copy stub: {e}"))?;

    let sink = HashCountWriter { inner: out, hasher: Some(Sha256::new()), written: 0 };
    let enc = zstd::stream::write::Encoder::new(sink, ZSTD_LEVEL).map_err(|e| format!("init zstd: {e}"))?;
    let mut stream = HashCountWriter { inner: enc, hasher: None, written: 0 };

    write_mapped(&mut stream, STREAM_MAGIC)?;
    write_mapped(&mut stream, &STREAM_VERSION.to_le_bytes())?;
    write_mapped(&mut stream, &file_count.to_le_bytes())?;
    for (rel_path, abs_path) in &entries {
        let path_bytes = rel_path.as_bytes();
        let path_len = u16::try_from(path_bytes.len()).map_err(|_| format!("path too long: {rel_path}"))?;
        let mut src = File::open(abs_path).map_err(|e| format!("open {rel_path}: {e}"))?;
        let size = src.metadata().map_err(|e| format!("stat {rel_path}: {e}"))?.len();
        let projected = stream
            .written
            .checked_add(10 + path_bytes.len() as u64)
            .and_then(|v| v.checked_add(size));
        if projected.is_none_or(|v| v > MAX_UNCOMPRESSED_BYTES) {
            drop(stream);
            let _ = fs::remove_file(out_exe);
            return Err(format!("uncompressed payload exceeds {MAX_UNCOMPRESSED_BYTES} byte limit"));
        }
        write_mapped(&mut stream, &path_len.to_le_bytes())?;
        write_mapped(&mut stream, path_bytes)?;
        write_mapped(&mut stream, &size.to_le_bytes())?;
        if io::copy(&mut src, &mut stream).map_err(|e| format!("pack {rel_path}: {e}"))? != size {
            return Err(format!("file size changed while packing: {rel_path}"));
        }
    }

    let uncompressed_len = stream.written;
    let hashed = stream.inner.finish().map_err(|e| format!("finish zstd: {e}"))?;
    if uncompressed_len > MAX_UNCOMPRESSED_BYTES {
        drop(hashed);
        let _ = fs::remove_file(out_exe);
        return Err(format!("uncompressed payload exceeds {MAX_UNCOMPRESSED_BYTES} byte limit"));
    }
    let payload_len = hashed.written;
    let sha256: [u8; 32] = hashed.hasher.map_or([0u8; 32], |h| h.finalize().into());
    let mut out = hashed.inner;
    let meta = PayloadMeta { payload_offset, payload_len, uncompressed_len, sha256 };
    out.write_all(&encode_footer(meta)).map_err(|e| format!("write footer: {e}"))?;
    out.sync_all().map_err(|e| format!("sync output exe: {e}"))?;
    Ok(payload_offset.saturating_add(payload_len).saturating_add(FOOTER_LEN))
}

/// Inspects the currently running executable for an embedded `ANCLAVSF` payload.
pub fn inspect_self_payload() -> Option<PayloadMeta> {
    let mut file = File::open(std::env::current_exe().ok()?).ok()?;
    let len = file.metadata().ok()?.len();
    find_payload_footer(&mut file, len)
}

/// Locates the `ANCLAVSF` footer in an unsigned or Authenticode-signed PE executable.
pub fn find_payload_footer<R: Read + Seek>(reader: &mut R, file_len: u64) -> Option<PayloadMeta> {
    if let Some(pos) = file_len.checked_sub(FOOTER_LEN) && let Some(meta) = read_footer_at(reader, pos) {
        return Some(meta);
    }
    let cert_offset = find_pe_security_offset(reader, file_len)?;
    (0..=8u64).find_map(|pad| read_footer_at(reader, cert_offset.checked_sub(FOOTER_LEN + pad)?))
}

/// Verifies SHA-256 and extracts the payload embedded in `current_exe()` into `target_dir`.
pub fn verify_and_extract_self(
    target_dir: &Path,
    on_progress: &mut dyn FnMut(&str, u8, &str),
) -> Result<Vec<String>, String> {
    let exe = std::env::current_exe().map_err(|e| format!("locate installer exe: {e}"))?;
    verify_and_extract_from(&exe, target_dir, on_progress)
}

pub(crate) fn verify_and_extract_from(
    archive_exe: &Path,
    target_dir: &Path,
    on_progress: &mut dyn FnMut(&str, u8, &str),
) -> Result<Vec<String>, String> {
    let mut file = File::open(archive_exe).map_err(|e| format!("open archive: {e}"))?;
    let file_len = file.metadata().map_err(|e| format!("stat archive: {e}"))?.len();
    let meta = find_payload_footer(&mut file, file_len)
        .ok_or_else(|| "installer payload not found in executable".to_owned())?;
    if meta.uncompressed_len > MAX_UNCOMPRESSED_BYTES {
        return Err("installer payload uncompressed size exceeds safety limit".into());
    }

    on_progress("verifying", 10, "");
    verify_payload_sha256(&mut file, meta)?;
    on_progress("verifying", 15, "");

    check_path_and_ancestors_safe(target_dir).map_err(|e| format!("blocked target dir: {e}"))?;
    fs::create_dir_all(target_dir).map_err(|e| format!("create target dir: {e}"))?;
    check_path_and_ancestors_safe(target_dir).map_err(|e| format!("blocked target dir: {e}"))?;

    file.seek(SeekFrom::Start(meta.payload_offset)).map_err(|e| format!("seek payload: {e}"))?;
    let dec = zstd::stream::read::Decoder::new(file.take(meta.payload_len)).map_err(|e| format!("init zstd: {e}"))?;
    let mut stream = dec.take(meta.uncompressed_len);
    if &read_bytes::<8>(&mut stream)? != STREAM_MAGIC { return Err("invalid payload stream magic".into()); }
    let version = u32::from_le_bytes(read_bytes::<4>(&mut stream)?);
    if version != STREAM_VERSION { return Err(format!("unsupported payload version {version}")); }
    let file_count = u32::from_le_bytes(read_bytes::<4>(&mut stream)?);
    if file_count == 0 || file_count > MAX_FILE_COUNT { return Err(format!("invalid payload file count: {file_count}")); }

    let cap = usize::try_from(file_count).unwrap_or(0);
    let mut extracted = Vec::with_capacity(cap);
    let mut seen = HashSet::with_capacity(cap);
    let (mut bytes_done, total) = (16u64, meta.uncompressed_len.max(1));

    for _ in 0..file_count {
        let rel_len = usize::from(u16::from_le_bytes(read_bytes::<2>(&mut stream)?));
        if rel_len == 0 || rel_len > 1024 {
            return Err("invalid entry path length in payload".into());
        }
        let mut path_buf = vec![0u8; rel_len];
        stream.read_exact(&mut path_buf).map_err(|e| format!("read entry path: {e}"))?;
        let rel_path = String::from_utf8(path_buf).map_err(|_| "non-UTF-8 entry path".to_owned())?;
        validate_rel_path(&rel_path)?;
        if !seen.insert(rel_path.to_ascii_lowercase()) {
            return Err(format!("duplicate entry path in payload: {rel_path}"));
        }
        let file_size = u64::from_le_bytes(read_bytes::<8>(&mut stream)?);
        let next_done = bytes_done
            .checked_add(10 + rel_len as u64)
            .and_then(|v| v.checked_add(file_size))
            .ok_or_else(|| "payload size overflow".to_owned())?;
        if next_done > meta.uncompressed_len {
            return Err("payload exceeds declared uncompressed size".into());
        }
        let dest = join_rel_path(target_dir, &rel_path);
        extract_single_file(&mut stream, target_dir, &dest, file_size)?;

        bytes_done = next_done;
        let scaled = u8::try_from(((bytes_done.saturating_mul(65)) / total).min(65)).unwrap_or(65);
        on_progress("extracting", 15 + scaled, &rel_path);
        extracted.push(rel_path);
    }
    let mut trailing = [0u8; 1];
    if stream.into_inner().read(&mut trailing).map_err(|e| format!("verify payload end: {e}"))? != 0 {
        return Err("payload decompressed stream exceeds declared uncompressed size".into());
    }
    Ok(extracted)
}

/// Strictly validates a payload/manifest relative path against traversal, absolute
/// paths, drive prefixes, ADS colons, control chars, and reserved DOS device names.
pub(crate) fn validate_rel_path(rel: &str) -> Result<(), String> {
    if rel.is_empty() || rel.starts_with('/') || rel.ends_with('/') || rel.contains(['\\', ':']) || rel.split('/').any(str::is_empty) {
        return Err(format!("invalid relative path: {rel:?}"));
    }
    validate_win_path_lexical(Path::new(&format!("C:\\{}", rel.replace('/', "\\"))))
        .map_err(|e| format!("blocked relative path {rel:?}: {e}"))
}

pub(crate) fn join_rel_path(base: &Path, rel: &str) -> PathBuf {
    rel.split('/').fold(base.to_path_buf(), |mut acc, seg| { acc.push(seg); acc })
}

fn extract_single_file<R: Read>(stream: &mut R, target_dir: &Path, dest: &Path, file_size: u64) -> Result<(), String> {
    if let Some(parent) = dest.parent() && parent != target_dir {
        check_path_and_ancestors_safe(parent).map_err(|e| format!("blocked parent dir: {e}"))?;
        fs::create_dir_all(parent).map_err(|e| format!("create dir {}: {e}", parent.display()))?;
    }
    check_path_and_ancestors_safe(dest).map_err(|e| format!("blocked dest path: {e}"))?;
    let (tmp, mut out) = create_unique_temp_beside(dest)?;
    let copied = io::copy(&mut stream.take(file_size), &mut out).and_then(|n| out.flush().map(|()| n))
        .map_err(|e| { let _ = fs::remove_file(&tmp); format!("extract {}: {e}", dest.display()) })?;
    drop(out);
    if copied != file_size {
        let _ = fs::remove_file(&tmp);
        return Err(format!("truncated payload entry: {}", dest.display()));
    }
    rename_with_retry(&tmp, dest)
}

/// Allocates a unique sibling temp file using `create_new(true)` after reparse-point checks.
pub(crate) fn create_unique_temp_beside(dest: &Path) -> Result<(PathBuf, File), String> {
    let name = dest.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let pid = std::process::id();
    for _ in 0..16 {
        let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let tmp = dest.with_file_name(format!("{name}.anclav-part-{pid}-{seq}"));
        check_path_and_ancestors_safe(&tmp).map_err(|e| format!("blocked temp path: {e}"))?;
        match OpenOptions::new().write(true).create_new(true).open(&tmp) {
            Ok(file) => return Ok((tmp, file)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(format!("create temp file: {e}")),
        }
    }
    Err("create temp file: failed to allocate unique temp path".into())
}

pub(crate) fn rename_with_retry(src: &Path, dst: &Path) -> Result<(), String> {
    let mut last = None;
    for attempt in 0..6 {
        match fs::rename(src, dst) {
            Ok(()) => return Ok(()),
            Err(e) if attempt < 5 && (e.kind() == io::ErrorKind::PermissionDenied || matches!(e.raw_os_error(), Some(5 | 32))) => {
                last = Some(e);
                std::thread::sleep(Duration::from_millis(80));
            }
            Err(e) => { let _ = fs::remove_file(src); return Err(format!("replace {}: {e}", dst.display())); }
        }
    }
    let _ = fs::remove_file(src);
    Err(format!("replace {}: {}", dst.display(), last.map_or_else(|| "file locked".to_owned(), |e| e.to_string())))
}

fn verify_payload_sha256(file: &mut File, meta: PayloadMeta) -> Result<(), String> {
    file.seek(SeekFrom::Start(meta.payload_offset)).map_err(|e| format!("seek payload: {e}"))?;
    let mut sink = HashCountWriter { inner: io::sink(), hasher: Some(Sha256::new()), written: 0 };
    let read = io::copy(&mut Read::by_ref(file).take(meta.payload_len), &mut sink)
        .map_err(|e| format!("verify payload: {e}"))?;
    if read != meta.payload_len {
        return Err("unexpected EOF while verifying payload".into());
    }
    let digest: [u8; 32] = sink.hasher.map_or([0u8; 32], |h| h.finalize().into());
    if digest != meta.sha256 {
        return Err("installer payload integrity check failed (SHA-256 mismatch)".into());
    }
    Ok(())
}

fn collect_staging_files(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) -> Result<(), String> {
    for entry in fs::read_dir(dir).map_err(|e| format!("read dir {}: {e}", dir.display()))? {
        let path = entry.map_err(|e| format!("read dir entry: {e}"))?.path();
        let meta = fs::symlink_metadata(&path).map_err(|e| format!("stat {}: {e}", path.display()))?;
        if meta.file_type().is_symlink() {
            return Err(format!("refusing to pack symlink: {}", path.display()));
        }
        if meta.is_dir() {
            collect_staging_files(root, &path, out)?;
        } else if meta.is_file() {
            let rel = path.strip_prefix(root).map_err(|e| format!("strip root: {e}"))?;
            let rel_str = rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/");
            validate_rel_path(&rel_str)?;
            out.push((rel_str, path));
        }
    }
    Ok(())
}

fn encode_footer(meta: PayloadMeta) -> [u8; 64] {
    let mut buf = [0u8; 64];
    buf[0..8].copy_from_slice(FOOTER_MAGIC);
    buf[8..16].copy_from_slice(&meta.payload_offset.to_le_bytes());
    buf[16..24].copy_from_slice(&meta.payload_len.to_le_bytes());
    buf[24..32].copy_from_slice(&meta.uncompressed_len.to_le_bytes());
    buf[32..64].copy_from_slice(&meta.sha256);
    buf
}

fn read_footer_at<R: Read + Seek>(reader: &mut R, pos: u64) -> Option<PayloadMeta> {
    reader.seek(SeekFrom::Start(pos)).ok()?;
    let buf = read_bytes::<64>(reader).ok()?;
    if &buf[0..8] != FOOTER_MAGIC {
        return None;
    }
    let payload_offset = u64::from_le_bytes(buf[8..16].try_into().ok()?);
    let payload_len = u64::from_le_bytes(buf[16..24].try_into().ok()?);
    let uncompressed_len = u64::from_le_bytes(buf[24..32].try_into().ok()?);
    let sha256: [u8; 32] = buf[32..64].try_into().ok()?;
    (payload_len > 0
        && (MIN_STREAM_LEN..=MAX_UNCOMPRESSED_BYTES).contains(&uncompressed_len)
        && payload_offset.checked_add(payload_len) == Some(pos))
        .then_some(PayloadMeta { payload_offset, payload_len, uncompressed_len, sha256 })
}

fn le32(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?))
}

fn find_pe_security_offset<R: Read + Seek>(reader: &mut R, file_len: u64) -> Option<u64> {
    reader.seek(SeekFrom::Start(0)).ok()?;
    let dos = read_bytes::<64>(reader).ok()?;
    if &dos[0..2] != b"MZ" { return None; }
    reader.seek(SeekFrom::Start(u64::from(le32(&dos, 0x3C)?))).ok()?;
    let pe = read_bytes::<24>(reader).ok()?;
    if &pe[0..4] != b"PE\0\0" { return None; }
    let opt_size = usize::from(u16::from_le_bytes(pe[20..22].try_into().ok()?));
    if !(136..=4096).contains(&opt_size) { return None; }
    let mut opt = vec![0u8; opt_size];
    reader.read_exact(&mut opt).ok()?;
    let (rva_off, sec_off) = match u16::from_le_bytes(opt[0..2].try_into().ok()?) {
        0x010B => (92usize, 128usize),
        0x020B => (108usize, 144usize),
        _ => return None,
    };
    if le32(&opt, rva_off)? <= 4 { return None; }
    let (cert_off, cert_len) = (u64::from(le32(&opt, sec_off)?), u64::from(le32(&opt, sec_off + 4)?));
    (cert_len > 0 && cert_off >= FOOTER_LEN && cert_off.checked_add(cert_len)? <= file_len).then_some(cert_off)
}

fn write_mapped<W: Write>(w: &mut W, bytes: &[u8]) -> Result<(), String> {
    w.write_all(bytes).map_err(|e| format!("write payload stream: {e}"))
}

fn read_bytes<const N: usize>(r: &mut impl Read) -> Result<[u8; N], String> {
    let mut b = [0u8; N];
    r.read_exact(&mut b).map_err(|e| format!("read payload bytes: {e}"))?;
    Ok(b)
}

#[cfg(test)]
#[allow(clippy::expect_used)]
#[path = "payload_tests.rs"]
mod tests;
