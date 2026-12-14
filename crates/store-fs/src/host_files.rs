//! Files of this computer that transfers of a machine's files read and write
//! (ADR 0017). A download is plain bytes: written to a new private file beside
//! the place the person chose, without attributes of its own but the system's
//! quarantine, and renamed there only when complete. Nothing here opens or runs
//! what arrives.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use anclav_app::{AdapterError, HostFile, HostFiles};
use rand::Rng;

/// Only the person may read a download.
const DOWNLOAD_MODE: u32 = 0o600;
/// What marks a file as downloaded from the internet: the system then checks it
/// before it is opened or run.
#[cfg(target_os = "macos")]
const QUARANTINE: &str = "com.apple.quarantine";
/// Which app put a file on this computer: the system's own, kept.
#[cfg(target_os = "macos")]
const PROVENANCE: &str = "com.apple.provenance";
/// The quarantine's flags as a browser sets them for a download.
#[cfg(target_os = "macos")]
const QUARANTINE_FLAGS: &str = "0081";
/// The quarantine's value names the app that downloaded the file.
#[cfg(target_os = "macos")]
const AGENT: &str = "Anclav";

type PortResult<T> = Result<T, AdapterError>;

#[derive(Debug, Default, Clone, Copy)]
pub struct FsHostFiles;

impl HostFiles for FsHostFiles {
    fn create(&self, at: &Path) -> PortResult<Box<dyn HostFile>> {
        let folder = at.parent().ok_or("not a place for a file")?;
        let temp = folder.join(format!(".download-{:016x}", rand::rng().random::<u64>()));
        // `create_new` is `O_EXCL`: a link of that name is never followed.
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(DOWNLOAD_MODE)
            .open(&temp)?;
        Ok(Box::new(Download {
            file,
            temp,
            at: at.to_owned(),
            kept: false,
        }))
    }

    fn open(&self, at: &Path) -> PortResult<(u64, Box<dyn Read + Send>)> {
        let file = File::open(at)?;
        let meta = file.metadata()?;
        if !meta.is_file() {
            return Err(format!("{} is not a regular file", at.display()).into());
        }
        Ok((meta.len(), Box::new(file)))
    }
}

struct Download {
    file: File,
    temp: PathBuf,
    at: PathBuf,
    kept: bool,
}

impl HostFile for Download {
    fn write(&mut self, bytes: &[u8]) -> PortResult<()> {
        Ok(self.file.write_all(bytes)?)
    }

    fn keep(mut self: Box<Self>) -> PortResult<()> {
        self.file.sync_all()?;
        // The mode again: whatever the umask made of it.
        self.file
            .set_permissions(fs::Permissions::from_mode(DOWNLOAD_MODE))?;
        mark_downloaded(&self.file)?;
        // A link at the chosen place is replaced, never followed.
        fs::rename(&self.temp, &self.at)?;
        self.kept = true;
        Ok(())
    }
}

impl Drop for Download {
    fn drop(&mut self) {
        if !self.kept {
            let _ = fs::remove_file(&self.temp);
        }
    }
}

/// Removes the file's extended attributes but the system's provenance, then sets
/// the quarantine.
#[cfg(target_os = "macos")]
fn mark_downloaded(file: &File) -> std::io::Result<()> {
    use std::time::{SystemTime, UNIX_EPOCH};

    use rustix::fs::{XattrFlags, flistxattr, fremovexattr, fsetxattr};
    let mut names = vec![0u8; flistxattr(file, &mut [0u8; 0][..])?];
    let n = flistxattr(file, &mut names)?;
    for name in names[..n].split(|b| *b == 0).filter(|n| !n.is_empty()) {
        if name != PROVENANCE.as_bytes() {
            fremovexattr(file, name)?;
        }
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let value = format!("{QUARANTINE_FLAGS};{now:08x};{AGENT};");
    fsetxattr(file, QUARANTINE, value.as_bytes(), XattrFlags::empty())?;
    Ok(())
}

#[cfg(not(target_os = "macos"))]
#[allow(clippy::unnecessary_wraps, reason = "matches macOS signature")]
fn mark_downloaded(_: &File) -> std::io::Result<()> {
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests")]
mod tests {
    use super::*;

    #[test]
    fn a_download_arrives_private_and_quarantined_or_not_at_all() {
        let dir = tempfile::tempdir().unwrap();
        let at = dir.path().join("got.bin");
        let mut f = FsHostFiles.create(&at).unwrap();
        f.write(b"bytes").unwrap();
        assert!(!at.exists(), "not there before it is complete");
        f.keep().unwrap();
        assert_eq!(fs::read(&at).unwrap(), b"bytes");
        assert_eq!(fs::metadata(&at).unwrap().permissions().mode() & 0o777, 0o600);
        #[cfg(target_os = "macos")]
        {
            let mut value = [0u8; 128];
            let n = rustix::fs::getxattr(&at, QUARANTINE, &mut value[..]).unwrap();
            assert!(value[..n].starts_with(b"0081;"));
        }
        let mut dropped = FsHostFiles.create(&dir.path().join("half")).unwrap();
        dropped.write(b"half").unwrap();
        drop(dropped);
        let left: Vec<_> = fs::read_dir(dir.path()).unwrap().collect();
        assert_eq!(left.len(), 1, "only the kept one");
    }

    #[test]
    fn a_link_at_the_chosen_place_is_replaced_not_followed() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("target");
        fs::write(&target, b"keep me").unwrap();
        let at = dir.path().join("link");
        std::os::unix::fs::symlink(&target, &at).unwrap();
        let mut f = FsHostFiles.create(&at).unwrap();
        f.write(b"new").unwrap();
        f.keep().unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"keep me");
        assert!(!fs::symlink_metadata(&at).unwrap().is_symlink());
    }

    #[test]
    fn only_regular_files_are_uploaded() {
        let dir = tempfile::tempdir().unwrap();
        assert!(FsHostFiles.open(dir.path()).is_err());
        let file = dir.path().join("f");
        fs::write(&file, b"abc").unwrap();
        let (size, mut r) = FsHostFiles.open(&file).unwrap();
        let mut got = Vec::new();
        r.read_to_end(&mut got).unwrap();
        assert_eq!((size, got.as_slice()), (3, &b"abc"[..]));
    }
}
