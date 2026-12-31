//! Local Camoufox browser override store under `<ANCLAV_HOME>/browser-override/`:
//! packs a verified upstream `camoufox-<tag>-lin.arm64.zip` together with
//! `VERSION.TXT` (`<tag>\n<sha256>\n`) into a read-only ISO 9660 disk
//! (`camoufox-override-<sha>.iso`, Volume ID `"MEDIA1"`) and records
//! `state.json`, which names that ISO. The ISO is in place (synced) before
//! `state.json` names it, and an old one is removed only after: a crash at any
//! point leaves `state.json` naming an ISO that is there and is what it says.
//! All directories are `0o700`, all files `0o600`, and symlinks are never followed.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use anclav_app::{AdapterError, is_valid_camoufox_tag};
use anclav_domain::is_sha256_hex;
use serde::{Deserialize, Serialize};

use crate::iso::{self, IsoDate, IsoFile};
use crate::json::{self, PRIVATE_DIR, PRIVATE_FILE};
use crate::layout::Layout;

type Result<T> = std::result::Result<T, AdapterError>;

/// ISO 9660 Primary Volume Descriptor Volume ID identifying the browser override disk.
pub const OVERRIDE_VOLUME_ID: &str = "MEDIA1";
/// The override ISO's name before each install had its own (a `state.json`
/// written then names no ISO).
pub const OVERRIDE_ISO_FILE: &str = "camoufox-override.iso";
/// Each install's ISO: `camoufox-override-<first 16 hex of its zip's SHA-256>.iso`.
const ISO_PREFIX: &str = "camoufox-override-";
const ISO_HASH_LEN: usize = 16;
/// Atomic JSON state describing the currently installed browser override.
pub const OVERRIDE_STATE_FILE: &str = "state.json";

/// Sorted 8.3 names packed into the ISO root directory (`CAMOUFOX.ZIP` < `VERSION.TXT`).
const ISO_ZIP_NAME: &str = "CAMOUFOX.ZIP";
const ISO_VERSION_NAME: &str = "VERSION.TXT";

/// Metadata of the currently installed local Camoufox override.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrowserOverrideState {
    pub tag: String,
    pub sha256: String,
    pub bytes: u64,
    pub installed_at: u64,
    /// The ISO this install is in, under `browser-override/`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub iso: Option<String>,
}

impl BrowserOverrideState {
    /// The file name of this install's ISO.
    #[must_use]
    pub fn iso_name(&self) -> &str {
        self.iso.as_deref().unwrap_or(OVERRIDE_ISO_FILE)
    }
}

/// A name `state.json` may give its ISO: never a path, only one of ours.
fn valid_iso_name(name: &str) -> bool {
    name == OVERRIDE_ISO_FILE
        || name
            .strip_prefix(ISO_PREFIX)
            .and_then(|rest| rest.strip_suffix(".iso"))
            .is_some_and(|hash| hash.len() == ISO_HASH_LEN && hash.bytes().all(|b| b.is_ascii_hexdigit()))
}

fn ensure_override_dir(layout: &Layout) -> io::Result<PathBuf> {
    let dir = layout.browser_override();
    match fs::symlink_metadata(&dir) {
        Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "browser-override path is not a regular directory",
            ));
        }
        Ok(_) => {
            fs::set_permissions(&dir, fs::Permissions::from_mode(PRIVATE_DIR))?;
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            json::private_dir(&dir)?;
        }
        Err(e) => return Err(e),
    }
    Ok(dir)
}

fn ensure_regular_file(path: &Path) -> io::Result<u64> {
    let meta = fs::symlink_metadata(path)?;
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected a regular file, refusing symlink",
        ));
    }
    Ok(meta.len())
}

fn unique_tmp(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    dir.join(format!("{stem}.{}.{n}.{ext}", std::process::id()))
}

/// Prepares `browser-override/` (`0o700`, symlink-safe) and returns a unique
/// `.part` path for streaming a verified Camoufox zip archive into.
pub fn staging_zip_path(layout: &Layout) -> io::Result<PathBuf> {
    let dir = ensure_override_dir(layout)?;
    Ok(unique_tmp(&dir, "camoufox-zip", "part"))
}

/// Packs a verified Camoufox zip file at `zip_path` into `camoufox-override.iso`
/// (`VOLUME_ID = "MEDIA1"`, files `CAMOUFOX.ZIP` and `VERSION.TXT`), writes
/// `state.json` atomically, and removes intermediate staging files.
pub fn install_from_zip(
    layout: &Layout,
    zip_path: &Path,
    tag: &str,
    sha256: &str,
    bytes: u64,
) -> Result<BrowserOverrideState> {
    if !is_valid_camoufox_tag(tag) {
        return Err("invalid Camoufox release tag".into());
    }
    let sha = sha256.trim().to_ascii_lowercase();
    if !is_sha256_hex(&sha) {
        return Err("invalid Camoufox archive SHA-256".into());
    }
    let dir = ensure_override_dir(layout)?;
    let actual_zip_len = ensure_regular_file(zip_path)?;
    if actual_zip_len == 0 || (bytes > 0 && actual_zip_len != bytes) {
        return Err("downloaded Camoufox archive size mismatch".into());
    }

    let version_tmp = unique_tmp(&dir, "version", "tmp");
    let version_text = format!("{tag}\n{sha}\n");
    let mut vf = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(PRIVATE_FILE)
        .open(&version_tmp)?;
    vf.write_all(version_text.as_bytes())?;
    vf.sync_all()?;
    drop(vf);

    let iso_making = unique_tmp(&dir, "camoufox-override", "making");
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let files = [
        IsoFile {
            name: ISO_ZIP_NAME.to_owned(),
            from: zip_path.to_owned(),
            len: actual_zip_len,
        },
        IsoFile {
            name: ISO_VERSION_NAME.to_owned(),
            from: version_tmp.clone(),
            len: version_text.len() as u64,
        },
    ];
    let write_res = iso::write_with_volume_id(&iso_making, &files, IsoDate::at(now), OVERRIDE_VOLUME_ID);
    let _ = fs::remove_file(&version_tmp);
    if let Err(err) = write_res {
        let _ = fs::remove_file(&iso_making);
        return Err(err.into());
    }
    let iso_name = format!("{ISO_PREFIX}{}.iso", &sha[..ISO_HASH_LEN]);
    let placed = fs::set_permissions(&iso_making, fs::Permissions::from_mode(PRIVATE_FILE))
        .and_then(|()| fs::File::open(&iso_making)?.sync_all())
        .and_then(|()| fs::rename(&iso_making, dir.join(&iso_name)))
        .and_then(|()| json::sync_dir(&dir));
    if let Err(err) = placed {
        let _ = fs::remove_file(&iso_making);
        return Err(err.into());
    }
    let _ = crate::backup::exclude(&dir.join(&iso_name));

    let state = BrowserOverrideState {
        tag: tag.to_owned(),
        sha256: sha,
        bytes: actual_zip_len,
        installed_at: now,
        iso: Some(iso_name),
    };
    // The switch: from here on `state.json` names the new ISO.
    json::write(&dir.join(OVERRIDE_STATE_FILE), &state)?;
    remove_isos_but(&dir, state.iso_name());
    let _ = fs::remove_file(zip_path);
    Ok(state)
}

/// Removes every ISO in `dir` but `keep` (those of earlier installs, or of one
/// that stopped before `state.json` named it).
fn remove_isos_but(dir: &Path, keep: &str) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name != keep && valid_iso_name(&name) && entry.file_type().is_ok_and(|t| t.is_file()) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// Returns the currently installed Camoufox override state, if both `state.json`
/// and `camoufox-override.iso` exist and pass validation.
pub fn installed(layout: &Layout) -> Result<Option<BrowserOverrideState>> {
    let dir = layout.browser_override();
    match fs::symlink_metadata(&dir) {
        Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => return Ok(None),
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    }
    let state_path = dir.join(OVERRIDE_STATE_FILE);
    if fs::symlink_metadata(&state_path).is_ok_and(|m| m.file_type().is_symlink()) {
        return Ok(None);
    }
    let Some(state) = json::read::<BrowserOverrideState>(&state_path)? else {
        return Ok(None);
    };
    if !is_valid_camoufox_tag(&state.tag)
        || !is_sha256_hex(&state.sha256)
        || !valid_iso_name(state.iso_name())
    {
        return Ok(None);
    }
    if ensure_regular_file(&dir.join(state.iso_name())).is_err() {
        return Ok(None);
    }
    Ok(Some(state))
}

/// Returns the path to the installed override's ISO when a valid override is installed.
pub fn disk_path(layout: &Layout) -> Result<Option<PathBuf>> {
    Ok(installed(layout)?.map(|s| layout.browser_override().join(s.iso_name())))
}

/// Removes any installed Camoufox override and staging files (reverts to the
/// guest image's built-in Camoufox version). Never follows symlinks.
pub fn remove(layout: &Layout) -> Result<()> {
    let dir = layout.browser_override();
    match fs::symlink_metadata(&dir) {
        Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => return Ok(()),
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.into()),
    }
    for entry in fs::read_dir(&dir)? {
        let entry = entry?;
        let path = entry.path();
        if fs::symlink_metadata(&path).is_ok_and(|m| m.is_file() || m.file_type().is_symlink()) {
            let _ = fs::remove_file(&path);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::iso::{FONTS_VOLUME_ID, read_back, read_volume_id};

    #[test]
    fn packs_override_iso_with_neutral_volume_id_distinct_from_fonts_and_roundtrips() {
        let home = tempfile::tempdir().unwrap();
        let layout = Layout::new(home.path());
        assert_eq!(installed(&layout).unwrap(), None);
        assert_eq!(disk_path(&layout).unwrap(), None);

        let zip_bytes = b"PK\x03\x04sample-camoufox-payload-bytes".to_vec();
        let sha = "a".repeat(64);
        let staged = staging_zip_path(&layout).unwrap();
        fs::write(&staged, &zip_bytes).unwrap();

        let state =
            install_from_zip(&layout, &staged, "v159.0-beta.44", &sha, zip_bytes.len() as u64).unwrap();
        assert_eq!(state.tag, "v159.0-beta.44");
        assert_eq!(state.sha256, sha);
        assert_eq!(state.bytes, zip_bytes.len() as u64);
        assert!(
            !staged.exists(),
            "intermediate staged zip is removed after install"
        );

        assert_eq!(installed(&layout).unwrap(), Some(state));
        let iso = disk_path(&layout).unwrap().unwrap();
        assert!(iso.ends_with(format!("browser-override/camoufox-override-{}.iso", &sha[..16])));

        // Verify ISO 9660 volume id is strictly "MEDIA1" and distinct from "MEDIA0".
        let vol_id = read_volume_id(&iso).unwrap();
        assert_eq!(vol_id, "MEDIA1");
        assert_eq!(vol_id, OVERRIDE_VOLUME_ID);
        assert_eq!(FONTS_VOLUME_ID, "MEDIA0");
        assert_ne!(vol_id, FONTS_VOLUME_ID);

        // Verify exact files inside ISO round-trip cleanly.
        let back = read_back(&iso).unwrap();
        assert_eq!(back.len(), 2);
        assert_eq!(back[0].0, "CAMOUFOX.ZIP;1");
        assert_eq!(back[0].1, zip_bytes);
        assert_eq!(back[1].0, "VERSION.TXT;1");
        assert_eq!(
            String::from_utf8(back[1].1.clone()).unwrap(),
            format!("v159.0-beta.44\n{sha}\n")
        );

        // Verify permissions: 0o700 dir, 0o600 files.
        let dir_mode = fs::metadata(layout.browser_override())
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        let iso_mode = fs::metadata(&iso).unwrap().permissions().mode() & 0o777;
        let state_mode = fs::metadata(layout.browser_override().join(OVERRIDE_STATE_FILE))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(dir_mode, 0o700);
        assert_eq!(iso_mode, 0o600);
        assert_eq!(state_mode, 0o600);

        // Verify remove() clears state and ISO cleanly.
        remove(&layout).unwrap();
        assert_eq!(installed(&layout).unwrap(), None);
        assert_eq!(disk_path(&layout).unwrap(), None);
    }

    #[test]
    fn an_install_that_stops_before_its_state_leaves_the_previous_one_whole() {
        let home = tempfile::tempdir().unwrap();
        let layout = Layout::new(home.path());
        let dir = layout.browser_override();
        let zip = |body: &[u8]| {
            let staged = staging_zip_path(&layout).unwrap();
            fs::write(&staged, body).unwrap();
            staged
        };
        // An install from before each one had its own ISO.
        let (old_sha, new_sha) = ("b".repeat(64), "c".repeat(64));
        let old = install_from_zip(&layout, &zip(b"PK\x03\x04old"), "v159.0-beta.43", &old_sha, 7).unwrap();
        fs::rename(dir.join(old.iso_name()), dir.join(OVERRIDE_ISO_FILE)).unwrap();
        let legacy = BrowserOverrideState { iso: None, ..old };
        json::write(&dir.join(OVERRIDE_STATE_FILE), &legacy).unwrap();
        assert_eq!(installed(&layout).unwrap(), Some(legacy.clone()));

        // A newer one whose ISO got in place, then the process died.
        let stray = dir.join(format!("{ISO_PREFIX}{}.iso", &new_sha[..ISO_HASH_LEN]));
        fs::write(&stray, b"half of an install").unwrap();
        assert_eq!(installed(&layout).unwrap(), Some(legacy));
        assert_eq!(disk_path(&layout).unwrap(), Some(dir.join(OVERRIDE_ISO_FILE)));

        // Installed again: `state.json` names the new ISO, the others are gone.
        let new = install_from_zip(&layout, &zip(b"PK\x03\x04new"), "v159.0-beta.44", &new_sha, 7).unwrap();
        assert_eq!(disk_path(&layout).unwrap(), Some(stray.clone()));
        assert_eq!(read_back(&stray).unwrap()[0].1, b"PK\x03\x04new");
        assert!(!dir.join(OVERRIDE_ISO_FILE).exists());
        assert_eq!(installed(&layout).unwrap(), Some(new));
    }

    #[test]
    fn rejects_invalid_tag_and_invalid_sha256() {
        let home = tempfile::tempdir().unwrap();
        let layout = Layout::new(home.path());
        let staged = staging_zip_path(&layout).unwrap();
        fs::write(&staged, b"PK\x03\x04x").unwrap();

        assert!(install_from_zip(&layout, &staged, "../evil", &"a".repeat(64), 5).is_err());
        assert!(install_from_zip(&layout, &staged, "v159.0-beta.44", "not-sha", 5).is_err());
        assert_eq!(installed(&layout).unwrap(), None);
    }
}
