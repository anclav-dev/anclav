//! Export and staging of profile bundle disks.
use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use anclav_domain::{BUNDLE_SPARSE_VERSION, BundleError, BundleManifest, ProfileId};
use rand::RngCore;

use super::{FsBundles, PortResult, STAGED_DISK_PREFIX, sparse};
use crate::bundle_stream::{
    EntryKind, MAX_DISK_BYTES, StreamError, read_entry_to_sparse_file, write_file_entry,
};
use crate::disks::{DISK_FILE, FREE_SPACE_HEADROOM_BYTES, MIB};
use crate::json;

const TEMP_NONCE_LEN: usize = 8;

/// Staged disk unpacked during import; removes the temp file on drop unless committed.
pub(super) struct StagedDiskFile {
    pub(super) path: Option<PathBuf>,
    _held: File,
}

impl StagedDiskFile {
    pub(super) fn new(path: PathBuf, held: File) -> Self {
        Self {
            path: Some(path),
            _held: held,
        }
    }

    pub(super) fn take_path(&mut self) -> Option<PathBuf> {
        self.path.take()
    }
}

impl Drop for StagedDiskFile {
    fn drop(&mut self) {
        if let Some(path) = self.path.take() {
            let _ = fs::remove_file(path);
        }
    }
}

pub(super) fn boxed(err: BundleError) -> anclav_app::AdapterError {
    Box::new(err)
}

pub(super) fn open_no_follow_read(path: &Path) -> PortResult<File> {
    match OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
    {
        Ok(f) => Ok(f),
        Err(e) if e.raw_os_error() == Some(libc::ELOOP) => Err(boxed(BundleError::SymlinkRefused)),
        Err(e) => Err(e.into()),
    }
}

pub(super) fn refuse_dest_symlink_or_dir(path: &Path) -> PortResult<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => Err(boxed(BundleError::SymlinkRefused)),
        Ok(meta) if meta.is_dir() => Err(boxed(BundleError::InvalidFormat)),
        Ok(_) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}

pub(super) fn unique_temp_path(target: &Path, ext: &str) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let mut suffix = [0u8; TEMP_NONCE_LEN];
    rand::rng().fill_bytes(&mut suffix);
    let hex = u64::from_ne_bytes(suffix);
    target.with_extension(format!("{ext}.{}.{n}.{hex:016x}.tmp", std::process::id()))
}

pub(super) fn available_bytes(file: &File) -> io::Result<u64> {
    let stats = rustix::fs::fstatvfs(file)?;
    Ok(stats.f_frsize.saturating_mul(stats.f_bavail))
}

// Recheck the destination volume at least every 16 MiB of writes.
fn write_budget(free: u64) -> io::Result<u64> {
    Ok(free
        .checked_sub(FREE_SPACE_HEADROOM_BYTES)
        .ok_or(io::ErrorKind::StorageFull)?
        .min(16 * MIB))
}

impl FsBundles {
    pub(super) fn write_disk_entry(
        &self,
        writer: &mut impl io::Write,
        id: &ProfileId,
        manifest: &BundleManifest,
    ) -> PortResult<()> {
        let disk_path = self.layout.profile(id).join(DISK_FILE);
        let mut disk_file = open_no_follow_read(&disk_path)?;
        let meta = disk_file.metadata()?;
        if !meta.is_file() {
            return Err(boxed(BundleError::InvalidFormat));
        }
        let expected_len = manifest.disk_logical_bytes;
        if expected_len > MAX_DISK_BYTES || meta.len() > MAX_DISK_BYTES {
            return Err(boxed(BundleError::TooLarge));
        }
        let check_size = |len| {
            if len != expected_len {
                return Err(io::Error::other("disk size changed during export"));
            }
            Ok(())
        };
        check_size(meta.len())?;
        if manifest.format_version == BUNDLE_SPARSE_VERSION {
            sparse::write_disk(writer, &disk_file, expected_len)?;
        } else {
            write_file_entry(writer, EntryKind::Disk, &mut disk_file, expected_len)?;
        }
        // A bounded read misses growth. SEEK_DATA can mistake truncation for a trailing hole.
        check_size(disk_file.metadata()?.len())?;
        Ok(())
    }

    pub(super) fn unpack_disk_entry(
        &self,
        reader: &mut impl io::Read,
        max_bytes: u64,
        version: u16,
        mut available: impl FnMut(&File) -> io::Result<u64>,
    ) -> PortResult<(StagedDiskFile, u64)> {
        let profiles_dir = self.layout.profiles();
        json::private_dir(&profiles_dir)?;
        let staging_path = unique_temp_path(&profiles_dir.join(STAGED_DISK_PREFIX), "raw");
        // Made under a name the sweep of abandoned imports passes over, and
        // given the staged name only once locked: a sweep in between would
        // take an unlocked staged file for a dead import's.
        let making = staging_path.with_extension("new");
        let mut out_file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(json::PRIVATE_FILE)
            .custom_flags(libc::O_NOFOLLOW)
            .open(&making)?;
        if let Err(e) = out_file
            .try_lock()
            .map_err(io::Error::from)
            .and_then(|()| fs::rename(&making, &staging_path))
        {
            let _ = fs::remove_file(&making);
            return Err(e.into());
        }
        let staged = StagedDiskFile::new(staging_path, out_file.try_clone()?);
        // The manifest describes another filesystem and may be untrusted.
        // Charge only the chunks we write, never the holes we seek past.
        let mut budget = write_budget(available(&out_file)?)?;
        let before_write = |file: &File, bytes: u64, after_hole: bool| -> io::Result<()> {
            if after_hole || bytes > budget {
                budget = write_budget(available(file)?)?;
            }
            budget = budget.checked_sub(bytes).ok_or(io::ErrorKind::StorageFull)?;
            Ok(())
        };
        let logical_bytes = if version == BUNDLE_SPARSE_VERSION {
            sparse::read_disk(reader, max_bytes, &mut out_file, before_write)
        } else {
            read_entry_to_sparse_file(reader, max_bytes, &mut out_file, before_write)
        }
        .map_err(|error| match error {
            StreamError::Bundle(err) => boxed(err),
            StreamError::Io(err) => err.into(),
        })?;
        out_file.sync_all()?;
        Ok((staged, logical_bytes))
    }
}

pub(super) fn import_error(err: anclav_app::AdapterError) -> anclav_app::AdapterError {
    if err
        .downcast_ref::<io::Error>()
        .is_some_and(|e| e.kind() == io::ErrorKind::StorageFull)
    {
        boxed(BundleError::InsufficientDiskSpace)
    } else {
        err
    }
}
