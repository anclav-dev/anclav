//! macOS-native AES-256 APFS sparsebundle containers via `/usr/bin/hdiutil`.

use std::ffi::OsStr;
use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::Duration;

use anclav_app::AppError;
use anclav_domain::{DiskKey, EncryptionError, ProfileId};

use crate::json::{PRIVATE_DIR, PRIVATE_FILE, private_dir};
use crate::layout::Layout;
use crate::local_crypt::{crypt_err, reject_symlink, safe_volname};
use crate::local_crypt_place as place;

/// Absolute path to macOS `hdiutil` (never resolved via `PATH`).
const HDIUTIL_BIN: &str = "/usr/bin/hdiutil";
/// Normal detach retry attempts before failing closed if the volume remains busy.
const DETACH_RETRY_ATTEMPTS: usize = 10;
/// Pause between detach retries when the volume is briefly busy after VMM exit.
const DETACH_RETRY_DELAY: Duration = Duration::from_millis(400);

pub(crate) fn available() -> Result<(), AppError> {
    if Path::new(HDIUTIL_BIN).is_file() {
        Ok(())
    } else {
        Err(AppError::Encryption(EncryptionError::LocalUnsupported))
    }
}

/// Runs `/usr/bin/hdiutil` with a cleared environment, discarding stdout/stderr so
/// passphrase or diagnostic output can never leak into logs or errors.
fn run_hdiutil<S: AsRef<OsStr>>(
    args: &[S],
    stdin_key: Option<&DiskKey>,
    action: &str,
) -> Result<(), AppError> {
    let mut cmd = Command::new(HDIUTIL_BIN);
    cmd.env_clear()
        .args(args)
        .stdin(if stdin_key.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut child = cmd
        .spawn()
        .map_err(|e| crypt_err(format!("could not run hdiutil {action}: {}", e.kind())))?;
    if let Some(key) = stdin_key
        && let Some(mut stdin) = child.stdin.take()
    {
        let write_res = stdin
            .write_all(key.as_bytes())
            .and_then(|()| stdin.write_all(b"\0"))
            .and_then(|()| stdin.flush());
        drop(stdin);
        if let Err(e) = write_res {
            let _ = child.wait();
            return Err(crypt_err(format!(
                "could not pass key to hdiutil {action}: {}",
                e.kind()
            )));
        }
    }
    let status = child
        .wait()
        .map_err(|e| crypt_err(format!("waiting for hdiutil {action} failed: {}", e.kind())))?;
    if !status.success() {
        let code = status
            .code()
            .map_or_else(|| "signal".to_owned(), |c| c.to_string());
        return Err(crypt_err(format!("hdiutil {action} failed (exit {code})")));
    }
    Ok(())
}

/// Applies private owner-only permissions (`0o700` dirs, `0o600` files) on a sparsebundle.
fn tighten_bundle_permissions(bundle: &Path) -> Result<(), AppError> {
    fs::set_permissions(bundle, fs::Permissions::from_mode(PRIVATE_DIR))
        .map_err(|e| crypt_err(format!("cannot set container permissions: {}", e.kind())))?;
    let Ok(entries) = fs::read_dir(bundle) else {
        return Ok(());
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        let mode = if meta.is_dir() { PRIVATE_DIR } else { PRIVATE_FILE };
        let _ = fs::set_permissions(&path, fs::Permissions::from_mode(mode));
    }
    Ok(())
}

pub(crate) fn create(
    layout: &Layout,
    id: &ProfileId,
    key: &DiskKey,
    max_size_gib: u32,
) -> Result<(), AppError> {
    available()?;
    let profile_dir = layout.profile(id);
    reject_symlink(&profile_dir)?;
    private_dir(&profile_dir).map_err(|e| crypt_err(format!("cannot prepare profile dir: {}", e.kind())))?;
    let bundle = layout.vault_bundle(id);
    reject_symlink(&bundle)?;
    if bundle.exists() {
        return Err(crypt_err("encrypted container already exists"));
    }
    let size_arg = format!("{}g", max_size_gib.max(1));
    let volname = safe_volname(id);
    let args: Vec<&OsStr> = [
        "create",
        "-type",
        "SPARSEBUNDLE",
        "-fs",
        "APFS",
        "-encryption",
        "AES-256",
        "-nospotlight",
        "-size",
        &size_arg,
        "-volname",
        &volname,
        "-stdinpass",
    ]
    .into_iter()
    .map(OsStr::new)
    .chain(std::iter::once(bundle.as_os_str()))
    .collect();
    if let Err(err) =
        run_hdiutil(&args, Some(key), "create").and_then(|()| tighten_bundle_permissions(&bundle))
    {
        if let Ok(meta) = fs::symlink_metadata(&bundle)
            && !meta.file_type().is_symlink()
        {
            let _ = fs::remove_dir_all(&bundle);
        }
        return Err(err);
    }
    let _ = crate::backup::exclude(&bundle);
    Ok(())
}

/// Verifies that the freshly attached container is a real mount at `mnt`.
/// If `mnt` is a symlink, forgets the recorded place without invoking `detach`
/// (which would follow the symlink); if `mnt` is not a symlink but is not
/// reported mounted, performs best-effort detach and forgets the recorded place
/// so no decrypted volume is left mounted.
fn verify_attached(
    layout: &Layout,
    id: &ProfileId,
    mnt: &Path,
    mounted_at: impl FnOnce() -> Option<PathBuf>,
    detach_path: impl FnOnce(&Path),
) -> Result<(), AppError> {
    if let Err(err) = reject_symlink(mnt) {
        let _ = place::forget(layout, id);
        return Err(err);
    }
    if mounted_at().as_deref() != Some(mnt) {
        detach_path(mnt);
        let _ = place::forget(layout, id);
        return Err(crypt_err("encrypted container did not mount at mountpoint"));
    }
    Ok(())
}

/// Mounts profile `id`'s container at a fresh place ([`place`]), or says where it
/// is mounted already (`mounted_at`).
pub(crate) fn mount(
    layout: &Layout,
    id: &ProfileId,
    key: &DiskKey,
    mounted_at: impl Fn() -> Option<PathBuf>,
) -> Result<PathBuf, AppError> {
    available()?;
    let profile_dir = layout.profile(id);
    let bundle = layout.vault_bundle(id);
    reject_symlink(&profile_dir)?;
    reject_symlink(&bundle)?;
    reject_symlink(&layout.vault_mount(id))?;
    let bundle_meta =
        fs::symlink_metadata(&bundle).map_err(|_| crypt_err("encrypted container is missing"))?;
    if bundle_meta.file_type().is_symlink() || !bundle_meta.is_dir() {
        return Err(crypt_err("encrypted container is not a valid bundle"));
    }
    if let Some(at) = mounted_at() {
        return Ok(at);
    }
    // A record left by a mount the Mac's restart ended.
    place::forget(layout, id).map_err(|e| crypt_err(format!("cannot clear old mountpoint: {}", e.kind())))?;
    let mnt = place::fresh(layout, id)?;
    let args = [
        OsStr::new("attach"),
        OsStr::new("-stdinpass"),
        OsStr::new("-mountpoint"),
        mnt.as_os_str(),
        OsStr::new("-nobrowse"),
        OsStr::new("-noautoopen"),
        OsStr::new("-owners"),
        OsStr::new("on"),
        bundle.as_os_str(),
    ];
    if let Err(err) = run_hdiutil(&args, Some(key), "attach") {
        let _ = place::forget(layout, id);
        return Err(err);
    }
    verify_attached(layout, id, &mnt, mounted_at, |path| {
        let _ = run_hdiutil(&[OsStr::new("detach"), path.as_os_str()], None, "detach");
    })?;
    let _ = fs::set_permissions(&mnt, fs::Permissions::from_mode(PRIVATE_DIR));
    Ok(mnt)
}

/// Detaches profile `id`'s container wherever it is mounted (`mounted_at`: its
/// recorded place, or the old one inside the profile folder), and removes the
/// mount point and its record.
pub(crate) fn detach(
    layout: &Layout,
    id: &ProfileId,
    mounted_at: impl Fn() -> Option<PathBuf>,
) -> Result<(), AppError> {
    let profile_dir = layout.profile(id);
    let legacy = layout.vault_mount(id);
    reject_symlink(&profile_dir)?;
    reject_symlink(&legacy)?;
    let forget = || {
        let _ = fs::remove_dir(&legacy);
        place::forget(layout, id).map_err(|e| crypt_err(format!("cannot clear mountpoint: {}", e.kind())))
    };
    let Some(mnt) = mounted_at() else {
        return forget();
    };
    for attempt in 0..DETACH_RETRY_ATTEMPTS {
        let _ = run_hdiutil(&[OsStr::new("detach"), mnt.as_os_str()], None, "detach");
        if mounted_at().is_none() {
            return forget();
        }
        if attempt + 1 < DETACH_RETRY_ATTEMPTS {
            sleep(DETACH_RETRY_DELAY);
        }
    }
    Err(crypt_err(
        "encrypted container is still busy and could not be detached",
    ))
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use super::*;

    #[test]
    fn verify_attached_detaches_and_forgets_when_mountpoint_mismatch() {
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        let id = ProfileId::try_from("p-mismatch").unwrap();
        fs::create_dir_all(layout.profile(&id)).unwrap();
        let mnt = place::fresh(&layout, &id).unwrap();

        let mut detached = None;
        let err = verify_attached(&layout, &id, &mnt, || None, |p| {
            detached = Some(p.to_path_buf());
        })
        .unwrap_err();
        assert!(err.to_string().contains("did not mount"), "{err}");
        assert_eq!(detached.as_deref(), Some(mnt.as_path()));
        assert!(!mnt.exists(), "mountpoint dir forgotten");
        assert!(!layout.profile(&id).join("mnt.at").exists(), "record forgotten");
    }

    #[test]
    fn verify_attached_forgets_without_detaching_when_mountpoint_is_symlink() {
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        let id = ProfileId::try_from("p-symlink").unwrap();
        fs::create_dir_all(layout.profile(&id)).unwrap();
        let recorded = place::fresh(&layout, &id).unwrap();

        let target = dir.path().join("target");
        fs::create_dir(&target).unwrap();
        let link = dir.path().join("link");
        symlink(&target, &link).unwrap();

        let mut detached = None;
        let err = verify_attached(
            &layout,
            &id,
            &link,
            || Some(link.clone()),
            |p| detached = Some(p.to_path_buf()),
        )
        .unwrap_err();
        assert!(err.to_string().contains("symlink"), "{err}");
        assert!(detached.is_none(), "must never follow symlink with hdiutil detach");
        assert!(!recorded.exists(), "recorded mountpoint dir forgotten");
        assert!(!layout.profile(&id).join("mnt.at").exists(), "record forgotten");
    }

    #[test]
    fn verify_attached_keeps_mount_when_verified() {
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        let id = ProfileId::try_from("p-ok").unwrap();
        fs::create_dir_all(layout.profile(&id)).unwrap();
        let mnt = place::fresh(&layout, &id).unwrap();

        let mut detached = false;
        verify_attached(&layout, &id, &mnt, || Some(mnt.clone()), |_| {
            detached = true;
        })
        .unwrap();
        assert!(!detached);
        assert!(mnt.exists());
        assert!(layout.profile(&id).join("mnt.at").exists());

        place::forget(&layout, &id).unwrap();
    }
}
