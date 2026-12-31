//! Cross-OS portable user-data (`$HOME`) staging, commit, and first-boot restore
//! persistence (`profiles/<id>/pending-data.tar.gz`).

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use anclav_app::StagedUserData;
use anclav_domain::{BUNDLE_MAX_USER_DATA_BYTES, BundleError, ProfileId};

use super::disk::{available_bytes, boxed, import_error, open_no_follow_read, unique_temp_path};
use super::{FsBundles, PortResult};
use crate::bundle_stream::{
    EntryKind, StreamError, compressed_cap, read_entry_to_file, write_raw_file_entry,
};
use crate::disks::{FREE_SPACE_HEADROOM_BYTES, MIB};
use crate::json;

#[path = "bundle_userdata_ext4.rs"]
mod ext4;
#[path = "bundle_userdata_symlinks.rs"]
mod symlinks;
#[path = "bundle_userdata_tar.rs"]
mod tar_check;

#[cfg(test)]
pub(crate) use symlinks::is_safe_relative_symlink;
pub(crate) use tar_check::should_include_home_path;
pub(super) use tar_check::validate_tar_gz_file;

pub(super) const STAGED_DATA_PREFIX: &str = ".bundle-data";
pub(crate) const PENDING_USER_DATA_FILE: &str = "pending-data.tar.gz";

/// Maximum compressed `.tar.gz` bytes accepted for a portable user-data entry.
const MAX_COMPRESSED_USER_DATA_BYTES: u64 =
    BUNDLE_MAX_USER_DATA_BYTES + (BUNDLE_MAX_USER_DATA_BYTES / 4) + 16 * MIB;

/// Rollback-safe staged `.tar.gz` file; removes the temp file on drop unless committed.
pub(super) struct StagedUserDataFile {
    path: Option<PathBuf>,
    _held: File,
}

impl StagedUserDataFile {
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

impl Drop for StagedUserDataFile {
    fn drop(&mut self) {
        if let Some(path) = self.path.take() {
            let _ = fs::remove_file(path);
        }
    }
}

/// Write adapter enforcing [`FREE_SPACE_HEADROOM_BYTES`] on the destination volume.
pub(super) struct SpaceCheckedWriter<'a> {
    file: &'a mut File,
    budget: u64,
}

impl<'a> SpaceCheckedWriter<'a> {
    pub(super) fn new(file: &'a mut File) -> io::Result<Self> {
        let mut budget = 0u64;
        check_free_space(file, &mut budget, 0)?;
        Ok(Self { file, budget })
    }
}

impl Write for SpaceCheckedWriter<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        check_free_space(self.file, &mut self.budget, buf.len() as u64)?;
        self.file.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

fn create_staged_file(profiles_dir: &Path) -> PortResult<(PathBuf, File, StagedUserDataFile)> {
    json::private_dir(profiles_dir)?;
    let staging_path = unique_temp_path(&profiles_dir.join(STAGED_DATA_PREFIX), "tgz");
    let making = staging_path.with_extension("new");
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .mode(json::PRIVATE_FILE)
        .custom_flags(libc::O_NOFOLLOW)
        .open(&making)?;
    if let Err(e) = file
        .try_lock()
        .map_err(io::Error::from)
        .and_then(|()| fs::rename(&making, &staging_path))
    {
        let _ = fs::remove_file(&making);
        return Err(e.into());
    }
    let held = file.try_clone()?;
    Ok((staging_path.clone(), file, StagedUserDataFile::new(staging_path, held)))
}

fn check_free_space(file: &File, budget: &mut u64, bytes: u64) -> io::Result<()> {
    if bytes > *budget {
        let free = available_bytes(file)?;
        *budget = free
            .checked_sub(FREE_SPACE_HEADROOM_BYTES)
            .ok_or(io::ErrorKind::StorageFull)?
            .min(16 * MIB);
    }
    *budget = budget.checked_sub(bytes).ok_or(io::ErrorKind::StorageFull)?;
    Ok(())
}

impl FsBundles {
    pub(super) fn has_pending_home(&self, id: &ProfileId) -> bool {
        matches!(
            fs::symlink_metadata(self.layout.profile(id).join(PENDING_USER_DATA_FILE)),
            Ok(m) if m.file_type().is_file()
        )
    }

    pub(super) fn export_offline_home(&self, id: &ProfileId, guest_user: &str) -> PortResult<StagedUserData> {
        let pending_path = self.layout.profile(id).join(PENDING_USER_DATA_FILE);
        if fs::symlink_metadata(&pending_path).is_ok() {
            let mut src = open_no_follow_read(&pending_path)?;
            if !src.metadata()?.is_file() {
                return Err(boxed(BundleError::InvalidFormat));
            }
            let bytes = validate_tar_gz_file(&mut src)?;
            let (path, mut dst, staged) = create_staged_file(&self.layout.profiles())?;
            src.seek(SeekFrom::Start(0))?;
            let mut writer = SpaceCheckedWriter::new(&mut dst).map_err(|e| import_error(e.into()))?;
            io::copy(&mut src, &mut writer).map_err(|e| import_error(e.into()))?;
            dst.sync_all()?;
            return Ok(StagedUserData::new(staged, bytes, Some(path)));
        }
        let profile_dir = self.layout.profile(id);
        crate::snapshots::undo_interrupted_restore(&profile_dir)?;
        let disk_path = profile_dir.join(crate::disks::DISK_FILE);
        let (path, mut file, staged) = create_staged_file(&self.layout.profiles())?;
        let _bytes = ext4::export_offline_home_tar_gz(&disk_path, guest_user, &mut file)
            .map_err(import_error)?;
        let verified = validate_tar_gz_file(&mut file)?;
        Ok(StagedUserData::new(staged, verified, Some(path)))
    }

    pub(super) fn stage_live_home(&self, tar_stream: &mut dyn Read) -> PortResult<StagedUserData> {
        let (path, mut file, staged) = create_staged_file(&self.layout.profiles())?;
        let _bytes = tar_check::sanitize_live_tar_to_gzip(tar_stream, &mut file).map_err(import_error)?;
        let verified = validate_tar_gz_file(&mut file)?;
        Ok(StagedUserData::new(staged, verified, Some(path)))
    }

    pub(super) fn write_user_data_entry(writer: &mut impl Write, staged_path: &Path) -> PortResult<()> {
        let mut file = open_no_follow_read(staged_path)?;
        let len = file.metadata()?.len();
        if len > compressed_cap(BUNDLE_MAX_USER_DATA_BYTES) {
            return Err(boxed(BundleError::TooLarge));
        }
        write_raw_file_entry(writer, EntryKind::UserData, &mut file, len)?;
        Ok(())
    }

    pub(super) fn unpack_user_data_entry(
        &self,
        reader: &mut impl Read,
    ) -> PortResult<(StagedUserDataFile, u64)> {
        let (_, mut out_file, staged) = create_staged_file(&self.layout.profiles())?;
        let mut budget = 0u64;
        read_entry_to_file(reader, MAX_COMPRESSED_USER_DATA_BYTES, &mut out_file, |f, n| {
            check_free_space(f, &mut budget, n)
        })
        .map_err(|e| match e {
            StreamError::Bundle(b) => boxed(b),
            StreamError::Io(io_err) => import_error(io_err.into()),
        })?;
        out_file.sync_all()?;
        let uncompressed_bytes = validate_tar_gz_file(&mut out_file)?;
        Ok((staged, uncompressed_bytes))
    }

    pub(super) fn commit_staged_user_data(&self, id: &ProfileId, staged: StagedUserData) -> PortResult<()> {
        let mut file = staged
            .into_inner::<StagedUserDataFile>()
            .map_err(|_| "unexpected staged user data handle")?;
        let Some(src) = file.take_path() else {
            return Err("staged user data already consumed".into());
        };
        let dir = self.layout.profile(id);
        json::private_dir(&dir)?;
        let dest = dir.join(PENDING_USER_DATA_FILE);
        fs::set_permissions(&src, fs::Permissions::from_mode(json::PRIVATE_FILE))?;
        let _ = crate::backup::exclude(&src);
        if let Err(e) = fs::rename(&src, &dest) {
            let _ = fs::remove_file(&src);
            return Err(e.into());
        }
        let _ = File::open(&dir).and_then(|d| d.sync_all());
        Ok(())
    }

    pub(super) fn apply_pending_home(
        &self,
        id: &ProfileId,
        apply: &mut dyn FnMut(&mut dyn Read) -> PortResult<()>,
    ) -> PortResult<bool> {
        let path = self.layout.profile(id).join(PENDING_USER_DATA_FILE);
        let mut file = match OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(&path)
        {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
            Err(e) if e.raw_os_error() == Some(libc::ELOOP) => return Err(boxed(BundleError::SymlinkRefused)),
            Err(e) => return Err(e.into()),
        };
        if !file.metadata()?.is_file() {
            return Err(boxed(BundleError::InvalidFormat));
        }
        file.lock()?;
        if !path.exists() {
            return Ok(false);
        }
        validate_tar_gz_file(&mut file)?;
        apply(&mut file)?;
        fs::remove_file(&path)?;
        Ok(true)
    }
}

#[cfg(test)]
#[path = "bundle_userdata_tests.rs"]
mod tests;
