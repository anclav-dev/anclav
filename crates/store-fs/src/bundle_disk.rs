//! Staging a sparse disk from an untrusted profile bundle.
use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::unix::fs::OpenOptionsExt;

use anclav_domain::BundleError;

use super::{FsBundles, PortResult, STAGED_DISK_PREFIX, StagedDiskFile, boxed, unique_temp_path};
use crate::bundle_stream::{StreamError, read_entry_to_sparse_file};
use crate::disks::{FREE_SPACE_HEADROOM_BYTES, MIB};
use crate::json;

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
    pub(super) fn unpack_disk_entry(
        &self,
        reader: &mut impl io::Read,
        max_bytes: u64,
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
        let logical_bytes =
            read_entry_to_sparse_file(reader, max_bytes, &mut out_file, |file, bytes, after_hole| {
                if after_hole || bytes > budget {
                    budget = write_budget(available(file)?)?;
                }
                budget = budget.checked_sub(bytes).ok_or(io::ErrorKind::StorageFull)?;
                Ok(())
            })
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
