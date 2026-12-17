//! Local filesystem adapter for encrypted `.anclav` profile bundles (`ProfileBundlePort`).

use std::fs::{self, File, OpenOptions};
use std::io::{self, BufReader, BufWriter, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use anclav_app::{DiskFileInfo, ProfileBundlePort, StagedDisk, UnpackedBundle, WriteBundleRequest};
use anclav_domain::{BundleError, BundleManifest, PortableProfile, ProfileId, ProfileSecrets};
use rand::RngCore;
use zeroize::Zeroizing;

use crate::bundle_crypto::{AeadChunkReader, AeadChunkWriter, BundleHeader, KdfParams, derive_key};
use crate::bundle_stream::{
    EntryCompression, EntryKind, MAX_DISK_BYTES, MAX_MANIFEST_BYTES, MAX_PROFILE_BYTES, MAX_SECRETS_BYTES,
    StreamError, read_entry_kind, read_entry_to_sparse_file, read_entry_to_vec, write_bytes_entry,
    write_end_marker, write_file_entry,
};
use crate::disks::{DISK_FILE, allocated_bytes};
use crate::json;
use crate::layout::Layout;

const TEMP_NONCE_LEN: usize = 8;
/// The name an import's staged disk starts with, in `profiles/`.
const STAGED_DISK_PREFIX: &str = ".bundle-disk";
const IO_BUF_BYTES: usize = 64 * 1024;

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

/// Staged disk unpacked during import; removes the temp file on drop unless
/// committed. It holds a lock on the file (`flock`) while the import runs: one
/// the kernel let go of is an import that died midway (see
/// [`FsBundles::remove_abandoned_staging`]).
struct StagedDiskFile {
    path: Option<PathBuf>,
    _held: File,
}

impl StagedDiskFile {
    fn new(path: PathBuf, held: File) -> Self {
        Self {
            path: Some(path),
            _held: held,
        }
    }

    fn take_path(&mut self) -> Option<PathBuf> {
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
            if !(name.starts_with(STAGED_DISK_PREFIX)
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
        let path = self.layout.profile(id).join(DISK_FILE);
        match fs::metadata(&path) {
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
        let mut reader = open_bundle_reader(in_path, passphrase)?;
        let kind = read_entry_kind(&mut reader).map_err(boxed)?;
        if kind != EntryKind::Manifest {
            return Err(boxed(BundleError::InvalidPassphraseOrCorrupt));
        }
        let manifest_bytes = read_entry_to_vec(&mut reader, MAX_MANIFEST_BYTES).map_err(boxed)?;
        let manifest: BundleManifest = serde_json::from_slice(&manifest_bytes)
            .map_err(|_| boxed(BundleError::InvalidPassphraseOrCorrupt))?;
        Ok(manifest)
    }

    fn unpack_bundle(&self, in_path: &Path, passphrase: &str) -> PortResult<UnpackedBundle> {
        let mut reader = open_bundle_reader(in_path, passphrase)?;

        let k0 = read_entry_kind(&mut reader).map_err(boxed)?;
        if k0 != EntryKind::Manifest {
            return Err(boxed(BundleError::InvalidPassphraseOrCorrupt));
        }
        let manifest_bytes = read_entry_to_vec(&mut reader, MAX_MANIFEST_BYTES).map_err(boxed)?;
        let manifest: BundleManifest = serde_json::from_slice(&manifest_bytes)
            .map_err(|_| boxed(BundleError::InvalidPassphraseOrCorrupt))?;

        let k1 = read_entry_kind(&mut reader).map_err(boxed)?;
        if k1 != EntryKind::Profile {
            return Err(boxed(BundleError::InvalidPassphraseOrCorrupt));
        }
        let profile_bytes = read_entry_to_vec(&mut reader, MAX_PROFILE_BYTES).map_err(boxed)?;
        let profile: PortableProfile = serde_json::from_slice(&profile_bytes)
            .map_err(|_| boxed(BundleError::InvalidPassphraseOrCorrupt))?;

        let mut secrets: Option<ProfileSecrets> = None;
        let mut disk: Option<(StagedDiskFile, u64)> = None;

        loop {
            match read_entry_kind(&mut reader).map_err(boxed)? {
                EntryKind::End => break,
                EntryKind::Secrets => {
                    if secrets.is_some() || disk.is_some() {
                        return Err(boxed(BundleError::InvalidPassphraseOrCorrupt));
                    }
                    let secret_bytes = read_entry_to_vec(&mut reader, MAX_SECRETS_BYTES).map_err(boxed)?;
                    let parsed: ProfileSecrets = serde_json::from_slice(&secret_bytes)
                        .map_err(|_| boxed(BundleError::InvalidPassphraseOrCorrupt))?;
                    secrets = Some(parsed);
                }
                EntryKind::Disk => {
                    if disk.is_some() {
                        return Err(boxed(BundleError::InvalidPassphraseOrCorrupt));
                    }
                    let staged = self.unpack_disk_entry(&mut reader)?;
                    disk = Some(staged);
                }
                EntryKind::Manifest | EntryKind::Profile => {
                    return Err(boxed(BundleError::InvalidPassphraseOrCorrupt));
                }
            }
        }

        reader.verify_eof().map_err(boxed)?;

        Ok(UnpackedBundle {
            manifest,
            profile,
            secrets,
            disk: disk.map(|(file, logical_bytes)| StagedDisk::new(file, logical_bytes)),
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
}

impl FsBundles {
    fn stream_bundle_to_temp(&self, tmp_path: &Path, req: &WriteBundleRequest<'_>) -> PortResult<u64> {
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(json::PRIVATE_FILE)
            .custom_flags(libc::O_NOFOLLOW)
            .open(tmp_path)?;
        let header = BundleHeader::generate(self.kdf);
        let key = derive_key(req.passphrase, &header).map_err(boxed)?;
        let mut aead = AeadChunkWriter::new(BufWriter::with_capacity(IO_BUF_BYTES, file), &header, &key)?;

        // Entry 0: manifest.json (uncompressed for fast preview on inspect).
        let manifest_bytes = serde_json::to_vec(req.manifest)?;
        write_bytes_entry(
            &mut aead,
            EntryKind::Manifest,
            EntryCompression::None,
            &manifest_bytes,
        )?;

        // Entry 1: profile.json (gzip-compressed).
        let profile_bytes = serde_json::to_vec(req.profile)?;
        write_bytes_entry(
            &mut aead,
            EntryKind::Profile,
            EntryCompression::Gzip,
            &profile_bytes,
        )?;

        // Optional Entry 2: secrets.json (zeroized immediately after write).
        if let Some(secrets) = req.secrets {
            let secret_bytes = Zeroizing::new(serde_json::to_vec(secrets)?);
            write_bytes_entry(
                &mut aead,
                EntryKind::Secrets,
                EntryCompression::Gzip,
                &secret_bytes,
            )?;
        }

        // Optional Entry 3: disk.raw (streamed directly from disk without buffering in RAM).
        if req.include_disk {
            let disk_path = self.layout.profile(req.profile_id).join(DISK_FILE);
            let mut disk_file = open_no_follow_read(&disk_path)?;
            let meta = disk_file.metadata()?;
            if !meta.is_file() {
                return Err(boxed(BundleError::InvalidFormat));
            }
            let expected_len = meta.len();
            if expected_len > MAX_DISK_BYTES {
                return Err(boxed(BundleError::TooLarge));
            }
            write_file_entry(&mut aead, EntryKind::Disk, &mut disk_file, expected_len)?;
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

    fn unpack_disk_entry(&self, reader: &mut impl io::Read) -> PortResult<(StagedDiskFile, u64)> {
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
        let logical_bytes = read_entry_to_sparse_file(reader, MAX_DISK_BYTES, &mut out_file)
            .map_err(StreamError::into_adapter_error)?;
        out_file.sync_all()?;
        Ok((staged, logical_bytes))
    }
}

fn open_bundle_reader(in_path: &Path, passphrase: &str) -> PortResult<AeadChunkReader<BufReader<File>>> {
    let file = open_no_follow_read(in_path)?;
    if !file.metadata()?.is_file() {
        return Err(boxed(BundleError::InvalidFormat));
    }
    let mut buffered = BufReader::with_capacity(IO_BUF_BYTES, file);
    let (header, header_raw) = BundleHeader::read_from(&mut buffered).map_err(boxed)?;
    let key = derive_key(passphrase, &header).map_err(boxed)?;
    Ok(AeadChunkReader::new(buffered, &header, header_raw, &key))
}

fn open_no_follow_read(path: &Path) -> PortResult<File> {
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

fn refuse_dest_symlink_or_dir(path: &Path) -> PortResult<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => Err(boxed(BundleError::SymlinkRefused)),
        Ok(meta) if meta.is_dir() => Err(boxed(BundleError::InvalidFormat)),
        Ok(_) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}

fn unique_temp_path(target: &Path, ext: &str) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let mut suffix = [0u8; TEMP_NONCE_LEN];
    rand::rng().fill_bytes(&mut suffix);
    let hex = u64::from_ne_bytes(suffix);
    target.with_extension(format!("{ext}.{}.{n}.{hex:016x}.tmp", std::process::id()))
}

fn boxed(err: BundleError) -> anclav_app::AdapterError {
    Box::new(err)
}

#[cfg(test)]
#[path = "bundle_tests.rs"]
mod tests;
