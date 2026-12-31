//! Local filesystem adapter for encrypted `.anclav` profile bundles (`ProfileBundlePort`).

use std::fs::{self, File, OpenOptions};
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use anclav_app::{
    DiskFileInfo, ProfileBundlePort, StagedDisk, StagedUserData, UnpackedBundle, WriteBundleRequest,
};
use anclav_domain::{
    BUNDLE_FORMAT_VERSION, BUNDLE_MAX_USER_DATA_BYTES, BUNDLE_SPARSE_VERSION, BUNDLE_USER_DATA_VERSION,
    BundleError, BundleManifest, PortableProfile, ProfileId, ProfileSecrets,
};
use zeroize::Zeroizing;

use crate::bundle_crypto::{AeadChunkReader, AeadChunkWriter, BundleHeader, KdfParams, derive_key};
use crate::bundle_stream::{
    EntryCompression, EntryKind, MAX_DISK_BYTES, MAX_MANIFEST_BYTES, MAX_PROFILE_BYTES, MAX_SECRETS_BYTES,
    read_entry_kind, read_entry_to_vec, write_bytes_entry, write_end_marker,
};
use crate::disks::{DISK_FILE, allocated_bytes};
use crate::json;
use crate::layout::Layout;

#[path = "bundle_disk.rs"]
mod disk;
#[path = "bundle_sparse.rs"]
mod sparse;
#[path = "bundle_userdata.rs"]
mod userdata;

pub(crate) use userdata::PENDING_USER_DATA_FILE;
use disk::{StagedDiskFile, boxed, open_no_follow_read, refuse_dest_symlink_or_dir, unique_temp_path};

/// The name an import's staged disk starts with, in `profiles/`.
const STAGED_DISK_PREFIX: &str = ".bundle-disk";
const MIN_DISK_BYTES: u64 = 512;
pub(super) const IO_BUF_BYTES: usize = 64 * 1024;

type PortResult<T> = Result<T, anclav_app::AdapterError>;

/// Filesystem implementation of [`ProfileBundlePort`].
#[derive(Debug, Clone)]
pub struct FsBundles {
    layout: Layout,
    kdf: KdfParams,
}

impl FsBundles {
    pub fn new(layout: Layout) -> Self {
        Self {
            layout,
            kdf: KdfParams::default(),
        }
    }

    #[cfg(test)]
    pub(crate) fn with_kdf(layout: Layout, kdf: KdfParams) -> Self {
        Self { layout, kdf }
    }
}

impl FsBundles {
    /// Removes the disks imports staged and never finished (a kill, a crash or
    /// a power loss midway): a whole decrypted disk each, in the data
    /// directory. One a running import holds stays. How many went.
    pub fn remove_abandoned_staging(&self) -> io::Result<usize> {
        let entries = match fs::read_dir(self.layout.profiles()) {
            Ok(e) => e,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(0),
            Err(e) => return Err(e),
        };
        let mut removed = 0;
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            if !((name.starts_with(STAGED_DISK_PREFIX) || name.starts_with(userdata::STAGED_DATA_PREFIX))
                && Path::new(name).extension().is_some_and(|e| e == "tmp"))
            {
                continue;
            }
            let Ok(file) = open_no_follow_read(&entry.path()) else {
                continue;
            };
            if file.try_lock().is_ok() {
                fs::remove_file(entry.path())?;
                removed += 1;
            }
        }
        Ok(removed)
    }
}

impl ProfileBundlePort for FsBundles {
    fn now_unix(&self) -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs())
    }

    fn disk_info(&self, id: &ProfileId) -> PortResult<Option<DiskFileInfo>> {
        let dir = self.layout.profile(id);
        crate::snapshots::undo_interrupted_restore(&dir)?;
        match fs::metadata(dir.join(DISK_FILE)) {
            Ok(m) => Ok(Some(DiskFileInfo {
                logical_bytes: m.len(),
                allocated_bytes: allocated_bytes(&m),
            })),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    fn write_bundle(&self, req: WriteBundleRequest<'_>) -> PortResult<u64> {
        refuse_dest_symlink_or_dir(req.out_path)?;
        let parent = req
            .out_path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        if !parent.exists() {
            fs::create_dir_all(parent)?;
        }
        let tmp_path = unique_temp_path(req.out_path, "anclav");
        let write_result = self.stream_bundle_to_temp(&tmp_path, &req);
        let output_bytes = match write_result {
            Ok(bytes) => bytes,
            Err(e) => {
                let _ = fs::remove_file(&tmp_path);
                return Err(e);
            }
        };
        if let Err(e) = refuse_dest_symlink_or_dir(req.out_path) {
            let _ = fs::remove_file(&tmp_path);
            return Err(e);
        }
        if let Err(e) = fs::rename(&tmp_path, req.out_path) {
            let _ = fs::remove_file(&tmp_path);
            return Err(e.into());
        }
        let _ = File::open(parent).and_then(|d| d.sync_all());
        Ok(output_bytes)
    }

    fn inspect_bundle(&self, in_path: &Path, passphrase: &str) -> PortResult<BundleManifest> {
        let (_, manifest) = open_bundle_reader(in_path, passphrase)?;
        Ok(manifest)
    }

    fn unpack_bundle(
        &self,
        in_path: &Path,
        passphrase: &str,
        max_disk_bytes: u64,
    ) -> PortResult<UnpackedBundle> {
        let (mut reader, manifest) = open_bundle_reader(in_path, passphrase)?;
        let k1 = read_entry_kind(&mut reader).map_err(boxed)?;
        if k1 != EntryKind::Profile {
            return Err(boxed(BundleError::InvalidPassphraseOrCorrupt));
        }
        let profile_bytes = read_entry_to_vec(&mut reader, MAX_PROFILE_BYTES).map_err(boxed)?;
        let profile: PortableProfile = serde_json::from_slice(&profile_bytes)
            .map_err(|_| boxed(BundleError::InvalidPassphraseOrCorrupt))?;

        let mut secrets: Option<ProfileSecrets> = None;
        let mut disk: Option<(StagedDiskFile, u64)> = None;
        let mut user_data: Option<(userdata::StagedUserDataFile, u64)> = None;

        loop {
            match read_entry_kind(&mut reader).map_err(boxed)? {
                EntryKind::End => break,
                EntryKind::Secrets => {
                    if secrets.is_some() || disk.is_some() || user_data.is_some() {
                        return Err(boxed(BundleError::InvalidPassphraseOrCorrupt));
                    }
                    let secret_bytes = read_entry_to_vec(&mut reader, MAX_SECRETS_BYTES).map_err(boxed)?;
                    let parsed: ProfileSecrets = serde_json::from_slice(&secret_bytes)
                        .map_err(|_| boxed(BundleError::InvalidPassphraseOrCorrupt))?;
                    secrets = Some(parsed);
                }
                EntryKind::Disk => {
                    if disk.is_some() || user_data.is_some() || !manifest.includes_disk {
                        return Err(boxed(BundleError::InvalidPassphraseOrCorrupt));
                    }
                    if let Some(source) = manifest.disk_arch.as_deref()
                        && source != std::env::consts::ARCH
                    {
                        return Err(boxed(BundleError::DiskArchMismatch {
                            source_arch: source.to_owned(),
                            target_arch: std::env::consts::ARCH.to_owned(),
                        }));
                    }
                    let size = manifest.disk_logical_bytes;
                    if size < MIN_DISK_BYTES {
                        return Err(boxed(BundleError::InvalidFormat));
                    }
                    if size > MAX_DISK_BYTES {
                        return Err(boxed(BundleError::TooLarge));
                    }
                    if size > max_disk_bytes {
                        return Err(boxed(BundleError::LargeDiskConfirmationRequired));
                    }
                    let staged = self
                        .unpack_disk_entry(&mut reader, size, manifest.format_version, disk::available_bytes)
                        .map_err(disk::import_error)?;
                    if staged.1 != size {
                        return Err(boxed(BundleError::InvalidFormat));
                    }
                    disk = Some(staged);
                }
                EntryKind::UserData => {
                    if user_data.is_some() || disk.is_some() || !manifest.includes_user_data {
                        return Err(boxed(BundleError::InvalidPassphraseOrCorrupt));
                    }
                    let staged = self.unpack_user_data_entry(&mut reader)?;
                    if staged.1 != manifest.user_data_bytes {
                        return Err(boxed(BundleError::InvalidFormat));
                    }
                    user_data = Some(staged);
                }
                EntryKind::Manifest | EntryKind::Profile => {
                    return Err(boxed(BundleError::InvalidPassphraseOrCorrupt));
                }
            }
        }

        if manifest.includes_disk != disk.is_some() || manifest.includes_user_data != user_data.is_some() {
            return Err(boxed(BundleError::InvalidFormat));
        }
        reader.verify_eof().map_err(boxed)?;

        Ok(UnpackedBundle {
            manifest,
            profile,
            secrets,
            disk: disk.map(|(file, logical_bytes)| StagedDisk::new(file, logical_bytes)),
            user_data: user_data.map(|(file, bytes)| StagedUserData::new(file, bytes, None)),
        })
    }

    fn commit_disk(&self, id: &ProfileId, staged: StagedDisk) -> PortResult<()> {
        let mut file = staged
            .into_inner::<StagedDiskFile>()
            .map_err(|_| "unexpected staged disk handle")?;
        let Some(src) = file.take_path() else {
            return Err("staged disk already consumed".into());
        };
        let dir = self.layout.profile(id);
        json::private_dir(&dir)?;
        let dest = dir.join(DISK_FILE);
        fs::set_permissions(&src, fs::Permissions::from_mode(json::PRIVATE_FILE))?;
        let _ = crate::backup::exclude(&src);
        if let Err(e) = fs::rename(&src, &dest) {
            let _ = fs::remove_file(&src);
            return Err(e.into());
        }
        let _ = File::open(&dir).and_then(|d| d.sync_all());
        Ok(())
    }

    fn has_pending_user_data(&self, id: &ProfileId) -> bool {
        self.has_pending_home(id)
    }

    fn export_offline_user_data(&self, id: &ProfileId, guest_user: &str) -> PortResult<StagedUserData> {
        self.export_offline_home(id, guest_user)
    }

    fn stage_live_user_data(&self, tar_stream: &mut dyn Read) -> PortResult<StagedUserData> {
        self.stage_live_home(tar_stream)
    }

    fn commit_user_data(&self, id: &ProfileId, staged: StagedUserData) -> PortResult<()> {
        self.commit_staged_user_data(id, staged)
    }

    fn apply_pending_user_data(
        &self,
        id: &ProfileId,
        apply: &mut dyn FnMut(&mut dyn Read) -> PortResult<()>,
    ) -> PortResult<bool> {
        self.apply_pending_home(id, apply)
    }
}

impl FsBundles {
    fn stream_bundle_to_temp(&self, tmp_path: &Path, req: &WriteBundleRequest<'_>) -> PortResult<u64> {
        let version = req.manifest.format_version;
        if !matches!(
            version,
            BUNDLE_FORMAT_VERSION | BUNDLE_SPARSE_VERSION | BUNDLE_USER_DATA_VERSION
        ) {
            return Err(boxed(BundleError::UnsupportedVersion(version)));
        }
        if (version == BUNDLE_SPARSE_VERSION && !req.include_disk)
            || (version == BUNDLE_USER_DATA_VERSION && (req.include_disk || req.user_data_path.is_none()))
            || (version != BUNDLE_USER_DATA_VERSION && req.user_data_path.is_some())
        {
            return Err(boxed(BundleError::InvalidFormat));
        }
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(json::PRIVATE_FILE)
            .custom_flags(libc::O_NOFOLLOW)
            .open(tmp_path)?;
        let mut header = BundleHeader::generate(self.kdf);
        header.version = version;
        let key = derive_key(req.passphrase, &header).map_err(boxed)?;
        let mut aead = AeadChunkWriter::new(BufWriter::with_capacity(IO_BUF_BYTES, file), &header, &key)?;

        // Entry 0: manifest.json (uncompressed for fast preview on inspect).
        let manifest_bytes = serde_json::to_vec(req.manifest)?;
        write_bytes_entry(&mut aead, EntryKind::Manifest, EntryCompression::None, &manifest_bytes)?;
        // Entry 1: profile.json (gzip-compressed).
        let profile_bytes = serde_json::to_vec(req.profile)?;
        write_bytes_entry(&mut aead, EntryKind::Profile, EntryCompression::Gzip, &profile_bytes)?;
        // Optional Entry 2: secrets.json (zeroized immediately after write).
        if let Some(secrets) = req.secrets {
            let secret_bytes = Zeroizing::new(serde_json::to_vec(secrets)?);
            write_bytes_entry(&mut aead, EntryKind::Secrets, EntryCompression::Gzip, &secret_bytes)?;
        }

        // Optional Entry 3: disk.raw or portable cross-OS user data (streamed without RAM buffering).
        if req.include_disk {
            self.write_disk_entry(&mut aead, req.profile_id, req.manifest)?;
        } else if let Some(data_path) = req.user_data_path {
            Self::write_user_data_entry(&mut aead, data_path)?;
        }

        write_end_marker(&mut aead)?;
        let mut buffered = aead.finish()?;
        buffered.flush()?;
        let inner = buffered.into_inner().map_err(io::IntoInnerError::into_error)?;
        inner.sync_all()?;
        let len = inner.metadata()?.len();
        drop(inner);
        fs::set_permissions(tmp_path, fs::Permissions::from_mode(json::PRIVATE_FILE))?;
        Ok(len)
    }
}

fn open_bundle_reader(
    in_path: &Path,
    passphrase: &str,
) -> PortResult<(AeadChunkReader<BufReader<File>>, BundleManifest)> {
    let file = open_no_follow_read(in_path)?;
    if !file.metadata()?.is_file() {
        return Err(boxed(BundleError::InvalidFormat));
    }
    let mut buffered = BufReader::with_capacity(IO_BUF_BYTES, file);
    let (header, header_raw) = BundleHeader::read_from(&mut buffered).map_err(boxed)?;
    let key = derive_key(passphrase, &header).map_err(boxed)?;
    let mut reader = AeadChunkReader::new(buffered, &header, header_raw, &key);
    let kind = read_entry_kind(&mut reader).map_err(boxed)?;
    if kind != EntryKind::Manifest {
        return Err(boxed(BundleError::InvalidPassphraseOrCorrupt));
    }
    let manifest_bytes = read_entry_to_vec(&mut reader, MAX_MANIFEST_BYTES).map_err(boxed)?;
    let manifest: BundleManifest = serde_json::from_slice(&manifest_bytes)
        .map_err(|_| boxed(BundleError::InvalidPassphraseOrCorrupt))?;
    if (manifest.includes_disk && manifest.disk_logical_bytes > MAX_DISK_BYTES)
        || (manifest.includes_user_data && manifest.user_data_bytes > BUNDLE_MAX_USER_DATA_BYTES)
    {
        return Err(boxed(BundleError::TooLarge));
    }
    if manifest.format_version != header.version
        || (manifest.includes_disk && manifest.disk_logical_bytes < MIN_DISK_BYTES)
        || (header.version == BUNDLE_SPARSE_VERSION && !manifest.includes_disk)
        || (header.version == BUNDLE_USER_DATA_VERSION
            && (manifest.includes_disk || !manifest.includes_user_data))
        || (header.version != BUNDLE_USER_DATA_VERSION && manifest.includes_user_data)
    {
        return Err(boxed(BundleError::InvalidFormat));
    }
    Ok((reader, manifest))
}

#[cfg(test)]
#[path = "bundle_tests.rs"]
mod tests;
