//! Pure-Rust offline reader of `/home/<user>` from a stopped profile's GPT+ext4 `disk.raw`
//! using `ext4-view` (zero `unsafe`, zero root, works identically on macOS, Linux, and Windows/WSL2).

use std::collections::BTreeSet;
use std::fs::File;
use std::io::{self, BufWriter, Read, Write};
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};

use anclav_domain::{BUNDLE_MAX_USER_DATA_BYTES, BUNDLE_MAX_USER_DATA_ENTRIES, BundleError};
use ext4_view::{Ext4, Ext4Error, Ext4Read, PathBuf as Ext4PathBuf};
use flate2::Compression;
use flate2::write::GzEncoder;
use tar::{Builder, EntryType, Header};

use super::super::disk::{boxed, open_no_follow_read};
use super::super::{IO_BUF_BYTES, PortResult};
use super::symlinks::{
    PendingSymlink, emit_filtered_symlinks, record_strict_ancestors, resolve_safe_symlink,
};
use super::{SpaceCheckedWriter, should_include_home_path};
use crate::rootfs::first_gpt_partition_bounds;

const MAX_DIR_DEPTH: usize = 64;

/// Bounded read-only view over a GPT partition slice inside `disk.raw`.
struct PartitionReader {
    file: File,
    offset: u64,
    len: u64,
}

impl Ext4Read for PartitionReader {
    fn read(
        &mut self,
        start_byte: u64,
        dst: &mut [u8],
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync + 'static>> {
        let end = start_byte
            .checked_add(dst.len() as u64)
            .ok_or_else(|| io::Error::other("ext4 read overflow"))?;
        if end > self.len {
            return Err(Box::new(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "ext4 read past partition end",
            )));
        }
        let abs = self
            .offset
            .checked_add(start_byte)
            .ok_or_else(|| io::Error::other("ext4 absolute offset overflow"))?;
        let mut done = 0usize;
        while done < dst.len() {
            let n = self.file.read_at(&mut dst[done..], abs + done as u64)?;
            if n == 0 {
                return Err(Box::new(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "short read from disk image",
                )));
            }
            done += n;
        }
        Ok(())
    }
}

/// Streams `/home/<guest_user>` from a stopped `disk.raw` into `out_file` as a sanitized `.tar.gz`.
/// Returns total uncompressed payload bytes across regular files.
pub(super) fn export_offline_home_tar_gz(
    disk_path: &Path,
    guest_user: &str,
    out_file: &mut File,
) -> PortResult<u64> {
    let mut disk = open_no_follow_read(disk_path)?;
    let disk_len = disk.metadata()?.len();
    let Some((part_offset, part_len)) = first_gpt_partition_bounds(&mut disk)? else {
        return Err(boxed(BundleError::NoUserData));
    };
    let clamped_len = part_len.min(disk_len.saturating_sub(part_offset));
    // EXT4_FEATURE_INCOMPAT_RECOVER (0x4) at superblock + 0x60 indicates an unplayed dirty journal.
    let mut incompat = [0u8; 4];
    if clamped_len >= 1024 + 0x64
        && disk.read_exact_at(&mut incompat, part_offset + 1024 + 0x60).is_ok()
        && (u32::from_le_bytes(incompat) & 0x4) != 0
    {
        return Err(boxed(BundleError::DiskNeedsRecovery));
    }
    let reader = PartitionReader {
        file: disk,
        offset: part_offset,
        len: clamped_len,
    };
    let fs = Ext4::load(Box::new(reader)).map_err(map_ext4_load_err)?;

    let home_str = format!("/home/{guest_user}");
    let home = Ext4PathBuf::try_from(home_str.as_str()).map_err(|_| boxed(BundleError::InvalidFormat))?;
    match fs.symlink_metadata(&home) {
        Ok(meta) if meta.is_dir() => {}
        Ok(_) | Err(Ext4Error::NotFound) => return Err(boxed(BundleError::NoUserData)),
        Err(e) => return Err(Box::new(e)),
    }

    let space_writer = SpaceCheckedWriter::new(out_file)?;
    let gz = GzEncoder::new(BufWriter::with_capacity(IO_BUF_BYTES, space_writer), Compression::fast());
    let mut builder = Builder::new(gz);
    let mut state = WalkState {
        entries: 0,
        bytes: 0,
        ancestors: BTreeSet::new(),
        pending_symlinks: Vec::new(),
    };
    walk_dir(&fs, &home, Path::new(""), 0, &mut builder, &mut state)?;
    emit_filtered_symlinks(
        &mut builder,
        state.pending_symlinks,
        &state.ancestors,
        &mut state.entries,
    )?;
    let gz = builder.into_inner()?;
    let mut buffered = gz.finish()?;
    buffered.flush()?;
    drop(buffered);
    out_file.sync_all()?;
    Ok(state.bytes)
}

fn map_ext4_load_err(err: Ext4Error) -> anclav_app::AdapterError {
    if matches!(&err, Ext4Error::Incompatible(inc) if format!("{inc:?}").contains("RECOVERY")) {
        return boxed(BundleError::DiskNeedsRecovery);
    }
    Box::new(err)
}

struct WalkState {
    entries: usize,
    bytes: u64,
    ancestors: BTreeSet<PathBuf>,
    pending_symlinks: Vec<PendingSymlink>,
}

fn walk_dir<W: Write>(
    fs: &Ext4,
    ext4_dir: &Ext4PathBuf,
    rel_dir: &Path,
    depth: usize,
    builder: &mut Builder<W>,
    state: &mut WalkState,
) -> PortResult<()> {
    if depth > MAX_DIR_DEPTH {
        return Ok(());
    }
    let dir_iter = fs.read_dir(ext4_dir).map_err(Box::new)?;
    for item in dir_iter {
        let entry = item.map_err(Box::new)?;
        let name = entry.file_name();
        let Ok(name_str) = name.as_str() else { continue };
        if name_str == "." || name_str == ".." || name_str.contains('\0') || name_str.contains('/') {
            continue;
        }
        let rel = if rel_dir.as_os_str().is_empty() {
            PathBuf::from(name_str)
        } else {
            rel_dir.join(name_str)
        };
        let Some(rel_str) = rel.to_str() else { continue };
        if !should_include_home_path(rel_str) {
            continue;
        }
        let child_ext4 = entry.path();
        let Ok(meta) = fs.symlink_metadata(&child_ext4) else { continue };
        if rel_str == ".ssh" && !meta.is_dir() {
            continue;
        }
        let mut mode = u32::from(meta.mode()) & 0o0777;
        if rel_str == ".ssh" && meta.is_dir() {
            mode = (mode | 0o700) & !0o022;
        }
        let mtime = u64::try_from(meta.modified().seconds()).unwrap_or(0);
        if meta.is_dir() {
            state.entries += 1;
            if state.entries > BUNDLE_MAX_USER_DATA_ENTRIES {
                return Err(boxed(BundleError::TooLarge));
            }
            record_strict_ancestors(&rel, &mut state.ancestors);
            let mut hdr = make_header(EntryType::Directory, mode, 0, mtime);
            builder.append_data(&mut hdr, &rel, io::empty())?;
            walk_dir(fs, &child_ext4, &rel, depth + 1, builder, state)?;
        } else if meta.is_symlink() {
            let Ok(target_ext4) = fs.read_link(&child_ext4) else { continue };
            let Ok(target_str) = target_ext4.to_str() else { continue };
            let target = Path::new(target_str);
            let Some(resolved) = resolve_safe_symlink(&rel, target) else {
                continue;
            };
            if state.pending_symlinks.len() >= BUNDLE_MAX_USER_DATA_ENTRIES {
                return Err(boxed(BundleError::TooLarge));
            }
            state.pending_symlinks.push(PendingSymlink {
                rel,
                target: target.to_path_buf(),
                resolved,
                mode: 0o777,
                mtime,
            });
        } else if meta.file_type().is_regular_file() {
            let size = meta.len();
            state.entries += 1;
            if state.entries > BUNDLE_MAX_USER_DATA_ENTRIES {
                return Err(boxed(BundleError::TooLarge));
            }
            state.bytes = state
                .bytes
                .checked_add(size)
                .ok_or_else(|| boxed(BundleError::TooLarge))?;
            if state.bytes > BUNDLE_MAX_USER_DATA_BYTES {
                return Err(boxed(BundleError::TooLarge));
            }
            record_strict_ancestors(&rel, &mut state.ancestors);
            let mut reader = Ext4FileReader {
                file: fs.open(&child_ext4).map_err(Box::new)?,
            };
            let mut hdr = make_header(EntryType::Regular, mode, size, mtime);
            builder.append_data(&mut hdr, &rel, &mut reader)?;
        }
    }
    Ok(())
}

fn make_header(kind: EntryType, mode: u32, size: u64, mtime: u64) -> Header {
    let mut hdr = Header::new_gnu();
    hdr.set_entry_type(kind);
    hdr.set_mode(mode);
    hdr.set_uid(0);
    hdr.set_gid(0);
    hdr.set_mtime(mtime);
    hdr.set_size(size);
    hdr
}

struct Ext4FileReader {
    file: ext4_view::File,
}

impl Read for Ext4FileReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.file
            .read_bytes(buf)
            .map_err(|e| io::Error::other(e.to_string()))
    }
}
