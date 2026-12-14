//! Pure-Rust streaming ZIP extractor for Camoufox browser override archives:
//! reads the Central Directory and streams stored/deflated entries directly to
//! disk without buffering the whole archive in RAM, enforcing anti-zip-slip,
//! escaping-symlink rejection, CRC-32 verification, size caps, and removal of
//! other-OS font groups.

use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt, symlink};
use std::path::Path;

use anyhow::{Context, Result, bail};
use flate2::read::DeflateDecoder;

use super::{
    ensure_parent_dirs, ensure_real_dir, is_ready_override_dir, remove_if_exists, validate_rel_path,
    validate_symlink_target, verify_symlink_stays_inside,
};

pub(crate) const EOCD_SIG: u32 = 0x0605_4b50;
pub(crate) const CD_SIG: u32 = 0x0201_4b50;
pub(crate) const LFH_SIG: u32 = 0x0403_4b50;
pub(crate) const METHOD_STORED: u16 = 0;
pub(crate) const METHOD_DEFLATE: u16 = 8;
const UNIX_MODE_MASK: u32 = 0o170_000;
const UNIX_IFREG: u32 = 0o100_000;
const UNIX_IFDIR: u32 = 0o040_000;
const UNIX_IFLNK: u32 = 0o120_000;
const MAX_ENTRIES: usize = 20_000;
/// Cap on ZIP central directory size before allocating memory (16 MiB).
pub(crate) const MAX_CD_BYTES: u64 = 16 * 1024 * 1024;
const MAX_UNPACKED_BYTES: u64 = 3 * 1024 * 1024 * 1024;
const MAX_SYMLINK_TARGET_BYTES: usize = 4096;
const COPY_BUF_BYTES: usize = 64 * 1024;
const OTHER_OS_FONT_DIRS: [&str; 3] = ["fonts/M", "fonts/MW", "fonts/W"];
const EXECUTABLE_FILES: [&str; 2] = ["camoufox", "camoufox-bin"];

enum EntryKind {
    Dir,
    File { executable: bool },
    Symlink,
}

struct ZipEntry {
    path: String,
    kind: EntryKind,
    method: u16,
    crc32: u32,
    comp_size: u64,
    uncomp_size: u64,
    local_offset: u64,
}

/// Streams a Camoufox `.zip` archive from `zip_path` into `dest_dir`, enforcing
/// strict anti-zip-slip, no escaping symlinks, CRC-32 verification, size caps,
/// removal of other-OS font groups, and executable permissions.
pub fn extract_override_zip(zip_path: &Path, dest_dir: &Path) -> Result<()> {
    let mut file = File::open(zip_path).context("open override archive")?;
    let file_len = file.metadata()?.len();
    let entries = parse_central_directory(&mut file, file_len)?;
    let mut total_unpacked = 0u64;
    let mut buf = vec![0u8; COPY_BUF_BYTES];
    let mut extracted_symlinks = Vec::new();

    for entry in &entries {
        if is_other_os_font_path(&entry.path) {
            continue;
        }
        match entry.kind {
            EntryKind::Dir => ensure_real_dir(dest_dir, &entry.path)?,
            EntryKind::File { executable } => {
                total_unpacked = total_unpacked
                    .checked_add(entry.uncomp_size)
                    .filter(|&n| n <= MAX_UNPACKED_BYTES)
                    .context("archive exceeds unpacked size limit")?;
                extract_regular_file(&mut file, file_len, dest_dir, entry, executable, &mut buf)?;
            }
            EntryKind::Symlink => {
                extract_safe_symlink(&mut file, file_len, dest_dir, entry)?;
                extracted_symlinks.push(entry.path.clone());
            }
        }
    }
    for link_rel in &extracted_symlinks {
        verify_symlink_stays_inside(dest_dir, link_rel)?;
    }
    for dir in OTHER_OS_FONT_DIRS {
        let _ = remove_if_exists(&dest_dir.join(dir));
    }
    for bin in EXECUTABLE_FILES {
        let p = dest_dir.join(bin);
        if fs::symlink_metadata(&p).is_ok_and(|m| !m.file_type().is_symlink() && m.is_file()) {
            fs::set_permissions(&p, fs::Permissions::from_mode(0o755))?;
        }
    }
    if !is_ready_override_dir(dest_dir) {
        bail!("extracted archive does not contain camoufox binary");
    }
    Ok(())
}

fn parse_central_directory(file: &mut File, file_len: u64) -> Result<Vec<ZipEntry>> {
    if file_len < 22 {
        bail!("archive truncated");
    }
    let tail_len = file_len.min(22 + 65_535);
    file.seek(SeekFrom::Start(file_len - tail_len))?;
    let mut tail = vec![0u8; usize::try_from(tail_len).context("tail size")?];
    file.read_exact(&mut tail)?;
    let eocd = find_eocd(&tail).context("ZIP end-of-central-directory missing")?;
    let count = usize::from(u16_le(&tail, eocd + 10)?);
    if count == 0 || count > MAX_ENTRIES {
        bail!("invalid ZIP entry count");
    }
    let cd_size = u64::from(u32_le(&tail, eocd + 12)?);
    if cd_size > MAX_CD_BYTES {
        bail!("ZIP central directory exceeds size limit");
    }
    let cd_offset = u64::from(u32_le(&tail, eocd + 16)?);
    if cd_offset.checked_add(cd_size).is_none_or(|end| end > file_len) {
        bail!("ZIP central directory out of bounds");
    }
    file.seek(SeekFrom::Start(cd_offset))?;
    let mut cd = vec![0u8; usize::try_from(cd_size).context("central directory size")?];
    file.read_exact(&mut cd)?;

    let mut entries = Vec::with_capacity(count);
    let mut seen_files = HashSet::with_capacity(count);
    let mut seen_dirs = HashSet::new();
    let mut explicit_dirs = HashSet::new();
    let mut at = 0usize;
    for _ in 0..count {
        if at + 46 > cd.len() || u32_le(&cd, at)? != CD_SIG {
            bail!("malformed ZIP central directory entry");
        }
        let method = u16_le(&cd, at + 10)?;
        let crc32 = u32_le(&cd, at + 16)?;
        let comp_size = u64::from(u32_le(&cd, at + 20)?);
        let uncomp_size = u64::from(u32_le(&cd, at + 24)?);
        let name_len = usize::from(u16_le(&cd, at + 28)?);
        let extra_len = usize::from(u16_le(&cd, at + 30)?);
        let comment_len = usize::from(u16_le(&cd, at + 32)?);
        let ext_attrs = u32_le(&cd, at + 38)?;
        let local_offset = u64::from(u32_le(&cd, at + 42)?);
        let name_end = at + 46 + name_len;
        let next = name_end + extra_len + comment_len;
        if next > cd.len() {
            bail!("ZIP entry overflows central directory");
        }
        let raw_name = std::str::from_utf8(&cd[at + 46..name_end]).context("non-UTF-8 ZIP path")?;
        let is_dir_name = raw_name.ends_with('/');
        let path = validate_rel_path(raw_name)?;
        let kind = classify_entry(ext_attrs, is_dir_name)?;
        record_unique_path(
            &path,
            matches!(kind, EntryKind::Dir),
            &mut seen_files,
            &mut seen_dirs,
            &mut explicit_dirs,
        )?;
        entries.push(ZipEntry {
            path,
            kind,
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

fn classify_entry(ext_attrs: u32, is_dir_name: bool) -> Result<EntryKind> {
    let unix_mode = ext_attrs >> 16;
    let ftype = unix_mode & UNIX_MODE_MASK;
    match ftype {
        UNIX_IFLNK => Ok(EntryKind::Symlink),
        UNIX_IFDIR => Ok(EntryKind::Dir),
        UNIX_IFREG | 0 => {
            if is_dir_name {
                Ok(EntryKind::Dir)
            } else {
                Ok(EntryKind::File {
                    executable: (unix_mode & 0o111) != 0,
                })
            }
        }
        _ => bail!("unsupported special file in archive"),
    }
}

fn record_unique_path(
    path: &str,
    is_dir: bool,
    seen_files: &mut HashSet<String>,
    seen_dirs: &mut HashSet<String>,
    explicit_dirs: &mut HashSet<String>,
) -> Result<()> {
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
            bail!("archive path collides with file");
        }
        seen_dirs.insert(prefix.clone());
    }
    if is_dir {
        if seen_files.contains(path) || !explicit_dirs.insert(path.to_owned()) {
            bail!("duplicate or colliding directory entry");
        }
        seen_dirs.insert(path.to_owned());
    } else if seen_dirs.contains(path) || !seen_files.insert(path.to_owned()) {
        bail!("duplicate or colliding file entry");
    }
    Ok(())
}

fn is_other_os_font_path(rel: &str) -> bool {
    OTHER_OS_FONT_DIRS
        .iter()
        .any(|dir| rel == *dir || rel.starts_with(&format!("{dir}/")))
}

fn seek_entry_data(file: &mut File, file_len: u64, e: &ZipEntry) -> Result<u64> {
    if e.local_offset.checked_add(30).is_none_or(|end| end > file_len) {
        bail!("local ZIP header out of bounds");
    }
    file.seek(SeekFrom::Start(e.local_offset))?;
    let mut hdr = [0u8; 30];
    file.read_exact(&mut hdr)?;
    if u32_le(&hdr, 0)? != LFH_SIG {
        bail!("invalid local ZIP header signature");
    }
    let name_len = u64::from(u16_le(&hdr, 26)?);
    let extra_len = u64::from(u16_le(&hdr, 28)?);
    let start = e.local_offset + 30 + name_len + extra_len;
    if start.checked_add(e.comp_size).is_none_or(|end| end > file_len) {
        bail!("ZIP entry data out of bounds");
    }
    file.seek(SeekFrom::Start(start))?;
    Ok(e.comp_size)
}

fn extract_regular_file(
    archive: &mut File,
    file_len: u64,
    dest_dir: &Path,
    entry: &ZipEntry,
    executable: bool,
    buf: &mut [u8],
) -> Result<()> {
    let comp_len = seek_entry_data(archive, file_len, entry)?;
    let out_path = ensure_parent_dirs(dest_dir, &entry.path)?;
    let mode = if executable { 0o755 } else { 0o644 };
    let mut out = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .open(&out_path)?;
    let raw = Read::by_ref(archive).take(comp_len);
    let mut hasher = crc32fast::Hasher::new();
    let written = match entry.method {
        METHOD_STORED => copy_and_hash(raw, &mut out, &mut hasher, entry.uncomp_size, buf)?,
        METHOD_DEFLATE => copy_and_hash(
            DeflateDecoder::new(raw),
            &mut out,
            &mut hasher,
            entry.uncomp_size,
            buf,
        )?,
        _ => bail!("unsupported ZIP compression method"),
    };
    if written != entry.uncomp_size || hasher.finalize() != entry.crc32 {
        bail!("ZIP entry size or CRC mismatch");
    }
    Ok(())
}

fn copy_and_hash(
    mut reader: impl Read,
    out: &mut File,
    hasher: &mut crc32fast::Hasher,
    expected: u64,
    buf: &mut [u8],
) -> Result<u64> {
    let mut limited = reader.by_ref().take(expected.saturating_add(1));
    let mut total = 0u64;
    loop {
        let n = limited.read(buf)?;
        if n == 0 {
            break;
        }
        total = total.saturating_add(n as u64);
        if total > expected {
            bail!("ZIP entry unpacked larger than declared");
        }
        let chunk = &buf[..n];
        hasher.update(chunk);
        out.write_all(chunk)?;
    }
    Ok(total)
}

fn extract_safe_symlink(archive: &mut File, file_len: u64, dest_dir: &Path, entry: &ZipEntry) -> Result<()> {
    if entry.uncomp_size == 0 || entry.uncomp_size > MAX_SYMLINK_TARGET_BYTES as u64 {
        bail!("invalid symlink target size in archive");
    }
    let comp_len = seek_entry_data(archive, file_len, entry)?;
    let raw = Read::by_ref(archive).take(comp_len);
    let mut bytes = Vec::new();
    match entry.method {
        METHOD_STORED => raw.take(entry.uncomp_size + 1).read_to_end(&mut bytes)?,
        METHOD_DEFLATE => DeflateDecoder::new(raw)
            .take(entry.uncomp_size + 1)
            .read_to_end(&mut bytes)?,
        _ => bail!("unsupported ZIP compression method"),
    };
    if bytes.len() as u64 != entry.uncomp_size || crc32fast::hash(&bytes) != entry.crc32 {
        bail!("symlink entry CRC mismatch");
    }
    let target = std::str::from_utf8(&bytes).context("non-UTF-8 symlink target")?;
    validate_symlink_target(&entry.path, target)?;
    let link_path = ensure_parent_dirs(dest_dir, &entry.path)?;
    symlink(target, &link_path)?;
    Ok(())
}

fn find_eocd(tail: &[u8]) -> Option<usize> {
    if tail.len() < 22 {
        return None;
    }
    let mut i = tail.len() - 22;
    loop {
        if u32_le(tail, i).ok() == Some(EOCD_SIG) {
            let comment_len = usize::from(u16_le(tail, i + 20).ok()?);
            if i + 22 + comment_len == tail.len() {
                return Some(i);
            }
        }
        if i == 0 {
            return None;
        }
        i -= 1;
    }
}

fn u16_le(buf: &[u8], at: usize) -> Result<u16> {
    let s: [u8; 2] = buf.get(at..at + 2).context("short read")?.try_into()?;
    Ok(u16::from_le_bytes(s))
}

fn u32_le(buf: &[u8], at: usize) -> Result<u32> {
    let s: [u8; 4] = buf.get(at..at + 4).context("short read")?.try_into()?;
    Ok(u32::from_le_bytes(s))
}
