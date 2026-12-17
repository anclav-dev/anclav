//! Pure-Rust streaming ZIP extractor for Camoufox browser override archives:
//! reads the Central Directory and streams stored/deflated entries directly to
//! disk without buffering the whole archive in RAM, enforcing anti-zip-slip,
//! escaping-symlink rejection, CRC-32 verification, size caps, and removal of
//! other-OS font groups.

use std::fs::{self, File, OpenOptions};
use std::io::Read;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt, symlink};
use std::path::Path;

#[cfg(test)]
pub(crate) use anclav_domain::zip_read::{
    ZIP_CD_SIG as CD_SIG, ZIP_EOCD_SIG as EOCD_SIG, ZIP_LFH_SIG as LFH_SIG,
    ZIP_METHOD_DEFLATE as METHOD_DEFLATE, ZIP_METHOD_STORED as METHOD_STORED,
};
use anclav_domain::zip_read::{
    ZIP_UNIX_IFDIR, ZIP_UNIX_IFLNK, ZIP_UNIX_IFREG, ZIP_UNIX_MODE_MASK, ZipEntrySpec, ZipPathTracker,
    parse_cd_entries, read_cd_from_reader, read_entry_bytes_from_reader, seek_lfh_data,
    stream_entry_to_writer,
};
use anyhow::{Context, Result, bail};

use super::{
    ensure_parent_dirs, ensure_real_dir, is_ready_override_dir, remove_if_exists, validate_rel_path,
    validate_symlink_target, verify_symlink_stays_inside,
};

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
    spec: ZipEntrySpec,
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
                    .checked_add(entry.spec.uncomp_size)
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
    let (eocd, cd) = read_cd_from_reader(file, file_len, MAX_ENTRIES, MAX_CD_BYTES)?;
    let count = usize::from(eocd.total_entries);
    let (records, _) = parse_cd_entries(&cd, count)?;

    let mut entries = Vec::with_capacity(count);
    let mut paths = ZipPathTracker::with_capacity(count);
    for rec in records {
        let raw_name = std::str::from_utf8(rec.name).context("non-UTF-8 ZIP path")?;
        let is_dir_name = raw_name.ends_with('/');
        let path = validate_rel_path(raw_name)?;
        let kind = classify_entry(rec.ext_attrs, is_dir_name)?;
        paths.record(&path, matches!(kind, EntryKind::Dir))?;
        entries.push(ZipEntry {
            path,
            kind,
            spec: ZipEntrySpec::from(rec),
        });
    }
    Ok(entries)
}

fn classify_entry(ext_attrs: u32, is_dir_name: bool) -> Result<EntryKind> {
    let unix_mode = ext_attrs >> 16;
    let ftype = unix_mode & ZIP_UNIX_MODE_MASK;
    match ftype {
        ZIP_UNIX_IFLNK => Ok(EntryKind::Symlink),
        ZIP_UNIX_IFDIR => Ok(EntryKind::Dir),
        ZIP_UNIX_IFREG | 0 => {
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

fn is_other_os_font_path(rel: &str) -> bool {
    OTHER_OS_FONT_DIRS
        .iter()
        .any(|dir| rel == *dir || rel.starts_with(&format!("{dir}/")))
}

fn extract_regular_file(
    archive: &mut File,
    file_len: u64,
    dest_dir: &Path,
    entry: &ZipEntry,
    executable: bool,
    buf: &mut [u8],
) -> Result<()> {
    seek_lfh_data(archive, file_len, entry.spec.local_offset, entry.spec.comp_size)?;
    let out_path = ensure_parent_dirs(dest_dir, &entry.path)?;
    let mode = if executable { 0o755 } else { 0o644 };
    let mut out = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .open(&out_path)?;
    let raw = Read::by_ref(archive).take(entry.spec.comp_size);
    stream_entry_to_writer(raw, entry.spec, &mut out, buf)?;
    Ok(())
}

fn extract_safe_symlink(archive: &mut File, file_len: u64, dest_dir: &Path, entry: &ZipEntry) -> Result<()> {
    if entry.spec.uncomp_size == 0 || entry.spec.uncomp_size > MAX_SYMLINK_TARGET_BYTES as u64 {
        bail!("invalid symlink target size in archive");
    }
    let bytes = read_entry_bytes_from_reader(archive, file_len, entry.spec, MAX_SYMLINK_TARGET_BYTES)?;
    let target = std::str::from_utf8(&bytes).context("non-UTF-8 symlink target")?;
    validate_symlink_target(&entry.path, target)?;
    let link_path = ensure_parent_dirs(dest_dir, &entry.path)?;
    symlink(target, &link_path)?;
    Ok(())
}
