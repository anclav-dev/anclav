//! Installs, removes, and inspects Native Messaging host manifests
//! (`app.anclav.transfer.json`) for Chrome, Brave, Chromium, and Firefox.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::json;
use thiserror::Error;

use crate::json::{PRIVATE_FILE, private_dir};

#[path = "native_host_browsers.rs"]
mod browsers;
#[path = "native_host_contacts.rs"]
mod contacts;
#[path = "native_host_copy.rs"]
mod copy;
#[path = "native_host_firefox.rs"]
mod firefox;
#[path = "native_host_retired.rs"]
mod retired;
#[path = "native_host_status.rs"]
mod status;
#[path = "native_host_targets.rs"]
mod targets;

pub use browsers::{BROWSER_APPS, BrowserApp, browser_app, browser_of_exe};
pub use contacts::{
    CONTACT_REFRESH_SECS, CONTACTS_FILE, ExtensionContact, extension_contacts, record_extension_contact,
};
pub use copy::{EXTENSION_COPY_DIR, ExtensionCopy, extension_copy_version, sync_extension_copy};
pub use firefox::{FIREFOX_ID_FILE, firefox_addon_id};
pub use retired::{RETIRED_FIREFOX_IDS, retire_firefox_ids};
pub use status::{BrowserHostStatus, owned_manifests, status_in};
pub use targets::{BrowserKind, HostTarget, TARGETS};

/// Native Messaging host identifier registered with desktop browsers.
pub const HOST_NAME: &str = "app.anclav.transfer";
/// Manifest filename inside each browser's `NativeMessagingHosts` directory.
pub const MANIFEST_FILE: &str = "app.anclav.transfer.json";
/// Wrapper script filename inside `ANCLAV_HOME` (browsers cannot pass args in `"path"`).
pub const WRAPPER_FILE: &str = "native-host";
/// Deterministic Chromium extension ID derived from `"key"` in `extensions/session-transfer/manifest.json`.
pub const DEFAULT_CHROME_ID: &str = "cldmgddemipohbgefdbgjdemdgcoedcc";

pub(crate) const CHROME_ORIGIN_PREFIX: &str = "chrome-extension://";
const CHROME_ID_LEN: usize = 32;
const FIREFOX_ID_MAX_LEN: usize = 128;
const UUID_BRACED_LEN: usize = 38;
const UUID_PART_LENS: [usize; 5] = [8, 4, 4, 4, 12];
const HOST_DESCRIPTION: &str = "Transfer a browser session into an anclav profile";
const WRAPPER_MODE: u32 = 0o700;
const TEMP_ATTEMPTS: usize = 16;
static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// Typed errors returned by Native Messaging host validation and installation.
#[derive(Debug, Error)]
pub enum NativeHostError {
    #[error("invalid Chromium extension id: expected 32 lowercase characters in a-p")]
    InvalidChromeId,
    #[error("invalid Firefox add-on id: expected name@domain or {{xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx}}")]
    InvalidFirefoxId,
    #[error("invalid native host path: {0}")]
    InvalidPath(String),
    #[error(
        "the file keeping this computer's Firefox add-on id is damaged: remove {}, then install the \
         browser helper again and load the extension anew",
        .0.display()
    )]
    DamagedIdFile(PathBuf),
    #[error(transparent)]
    Io(#[from] io::Error),
}

/// Summary of what [`install_in`] wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallReport {
    pub wrapper: PathBuf,
    pub manifests: Vec<PathBuf>,
}

/// Summary of what [`uninstall_in`] removed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UninstallReport {
    pub removed: Vec<PathBuf>,
}

/// Validates a Chromium extension ID: strictly 32 lowercase characters in `a..=p`.
pub fn validate_chrome_id(id: &str) -> Result<(), NativeHostError> {
    (id.len() == CHROME_ID_LEN && id.bytes().all(|b| matches!(b, b'a'..=b'p')))
        .then_some(())
        .ok_or(NativeHostError::InvalidChromeId)
}

/// Validates a Firefox add-on ID: `{8-4-4-4-12}` hex UUID or `local@domain`.
pub fn validate_firefox_id(id: &str) -> Result<(), NativeHostError> {
    (!id.is_empty() && id.len() <= FIREFOX_ID_MAX_LEN && (is_braced_uuid(id) || is_email_addon_id(id)))
        .then_some(())
        .ok_or(NativeHostError::InvalidFirefoxId)
}

fn is_braced_uuid(id: &str) -> bool {
    let b = id.as_bytes();
    if b.len() != UUID_BRACED_LEN || b[0] != b'{' || b[UUID_BRACED_LEN - 1] != b'}' {
        return false;
    }
    let mut parts = id[1..UUID_BRACED_LEN - 1].split('-');
    UUID_PART_LENS.iter().all(|&len| {
        parts
            .next()
            .is_some_and(|p| p.len() == len && p.bytes().all(|c| c.is_ascii_hexdigit()))
    }) && parts.next().is_none()
}

fn is_email_addon_id(id: &str) -> bool {
    let Some((local, domain)) = id.split_once('@') else {
        return false;
    };
    if domain.contains('@') || id.contains(['{', '}']) || !domain.contains('.') {
        return false;
    }
    let valid_part = |s: &str, edge: char, allow: fn(u8) -> bool| {
        !s.is_empty() && !s.starts_with(edge) && !s.ends_with(edge) && s.bytes().all(allow)
    };
    valid_part(local, '.', |b| b.is_ascii_alphanumeric() || b".-_".contains(&b))
        && !local.contains("..")
        && domain
            .split('.')
            .all(|l| valid_part(l, '-', |b| b.is_ascii_alphanumeric() || b == b'-'))
}

/// Installs the wrapper script under `data_dir` and Native Messaging manifests under `user_home`.
/// Chromium manifests require an explicit `chrome_id`; Firefox lets in `firefox_id`, or by
/// default only this data directory's own id ([`firefox_addon_id`]), never a fixed one.
/// Each manifest lets in exactly the id asked for and the one anclav's own copy of the
/// extension carries ([`DEFAULT_CHROME_ID`], this data directory's Firefox id), so the
/// copy in use is never cut off and nothing else stays let in from an earlier install.
pub fn install_in(
    user_home: &Path,
    data_dir: &Path,
    anclav_exe: &Path,
    chrome_id: Option<&str>,
    firefox_id: Option<&str>,
) -> Result<InstallReport, NativeHostError> {
    install_for(user_home, data_dir, anclav_exe, (chrome_id, firefox_id), &[])
}

/// [`install_in`] for the targets written always, those whose browser has its
/// data folder here, and the targets in `also` (browsers the app found
/// installed, which may not have made that folder yet).
pub fn install_for(
    user_home: &Path,
    data_dir: &Path,
    anclav_exe: &Path,
    (chrome_id, firefox_id): (Option<&str>, Option<&str>),
    also: &[&str],
) -> Result<InstallReport, NativeHostError> {
    require_abs(user_home, "user home path")?;
    require_abs(data_dir, "data directory path")?;
    if let Some(cid) = chrome_id {
        validate_chrome_id(cid)?;
    }
    let own_ff = firefox_addon_id(data_dir)?;
    let ff_id = firefox_id.unwrap_or(&own_ff).to_owned();
    validate_firefox_id(&ff_id)?;

    let script = wrapper_script(anclav_exe)?;
    private_dir(data_dir).map_err(|e| io_err(&e, "create", data_dir))?;

    let wrapper = data_dir.join(WRAPPER_FILE);
    let wrapper_str = validate_abs_utf8(&wrapper, "native host wrapper path")?;
    atomic_write(&wrapper, script.as_bytes(), WRAPPER_MODE)?;

    let mut manifests = Vec::new();
    for target in TARGETS {
        let (Some(id), own) = (match target.kind {
            BrowserKind::Chrome => (chrome_id, DEFAULT_CHROME_ID),
            BrowserKind::Firefox => (Some(ff_id.as_str()), own_ff.as_str()),
        }) else {
            continue;
        };
        let dir = user_home.join(target.rel_dir);
        let used_here = dir.parent().is_some_and(Path::is_dir);
        if !(target.always || used_here || also.contains(&target.id)) {
            continue;
        }
        fs::create_dir_all(&dir).map_err(|e| io_err(&e, "create", &dir))?;
        let path = dir.join(MANIFEST_FILE);
        let mut ids = vec![id.to_owned()];
        if own != id {
            ids.push(own.to_owned());
        }
        let (key, allowed): (_, Vec<String>) = match target.kind {
            BrowserKind::Chrome => (
                "allowed_origins",
                ids.iter()
                    .map(|i| format!("{CHROME_ORIGIN_PREFIX}{i}/"))
                    .collect(),
            ),
            BrowserKind::Firefox => ("allowed_extensions", ids),
        };
        let body = json!({
            "name": HOST_NAME,
            "description": HOST_DESCRIPTION,
            "path": wrapper_str,
            "type": "stdio",
            key: allowed,
        });
        let mut text =
            serde_json::to_string_pretty(&body).map_err(|e| NativeHostError::Io(io::Error::other(e)))?;
        text.push('\n');
        atomic_write(&path, text.as_bytes(), PRIVATE_FILE)?;
        manifests.push(path);
    }
    Ok(InstallReport { wrapper, manifests })
}

/// The wrapper's text: runs the command line at `anclav_exe` as the native host.
fn wrapper_script(anclav_exe: &Path) -> Result<String, NativeHostError> {
    let resolved = anclav_exe
        .canonicalize()
        .unwrap_or_else(|_| anclav_exe.to_path_buf());
    let exe_str = validate_abs_utf8(&resolved, "anclav binary path")?;
    Ok(format!(
        "#!/bin/sh\nexec '{}' native-host\n",
        exe_str.replace('\'', "'\\''")
    ))
}

/// The command line an installed wrapper under `data_dir` runs, when the
/// wrapper is one anclav wrote (`None`: none installed, or not in that form).
#[must_use]
pub fn wrapper_target(data_dir: &Path) -> Option<PathBuf> {
    let meta = fs::symlink_metadata(data_dir.join(WRAPPER_FILE)).ok()?;
    if !meta.is_file() {
        return None;
    }
    let text = fs::read_to_string(data_dir.join(WRAPPER_FILE)).ok()?;
    let quoted = text
        .strip_prefix("#!/bin/sh\nexec '")?
        .strip_suffix("' native-host\n")?;
    Some(PathBuf::from(quoted.replace("'\\''", "'")))
}

/// Points the installed wrapper under `data_dir` at `anclav_exe`; the caller
/// decides that the one it runs now is stale (nothing installed: nothing written).
pub fn rewrite_wrapper(data_dir: &Path, anclav_exe: &Path) -> Result<bool, NativeHostError> {
    if fs::symlink_metadata(data_dir.join(WRAPPER_FILE)).is_err() {
        return Ok(false);
    }
    let script = wrapper_script(anclav_exe)?;
    atomic_write(&data_dir.join(WRAPPER_FILE), script.as_bytes(), WRAPPER_MODE)?;
    Ok(true)
}

/// Takes the wrapper under `data_dir` out (the browsers' manifests stay and
/// show the host as broken until it is installed again).
pub fn remove_wrapper(data_dir: &Path) -> io::Result<bool> {
    match fs::remove_file(data_dir.join(WRAPPER_FILE)) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

/// Removes installed manifests under `user_home`, and the wrapper script and the
/// record of the browsers the extension talked from under `data_dir`.
pub fn uninstall_in(user_home: &Path, data_dir: &Path) -> Result<UninstallReport, NativeHostError> {
    let mut candidates = existing_manifests(user_home);
    for own in [WRAPPER_FILE, CONTACTS_FILE] {
        let path = data_dir.join(own);
        if path.symlink_metadata().is_ok() {
            candidates.push(path);
        }
    }
    for path in &candidates {
        if let Err(e) = fs::remove_file(path)
            && e.kind() != io::ErrorKind::NotFound
        {
            return Err(io_err(&e, "remove", path));
        }
    }
    Ok(UninstallReport { removed: candidates })
}

/// Returns every `app.anclav.transfer.json` currently installed under `user_home`.
pub fn existing_manifests(user_home: &Path) -> Vec<PathBuf> {
    TARGETS
        .iter()
        .map(|t| user_home.join(t.rel_dir).join(MANIFEST_FILE))
        .filter(|p| p.symlink_metadata().is_ok())
        .collect()
}

fn require_abs(path: &Path, label: &str) -> Result<(), NativeHostError> {
    path.is_absolute()
        .then_some(())
        .ok_or_else(|| NativeHostError::InvalidPath(format!("{label} must be absolute: {}", path.display())))
}

fn validate_abs_utf8<'a>(path: &'a Path, label: &str) -> Result<&'a str, NativeHostError> {
    require_abs(path, label)?;
    let s = path
        .to_str()
        .ok_or_else(|| NativeHostError::InvalidPath(format!("{label} is not valid UTF-8")))?;
    (!s.chars().any(char::is_control))
        .then_some(s)
        .ok_or_else(|| NativeHostError::InvalidPath(format!("{label} contains control characters")))
}

/// Writes `bytes` to a unique sibling temp file (`O_CREAT | O_EXCL`), syncs it,
/// and atomically renames it onto `target` (replacing symlinks without following).
fn atomic_write(target: &Path, bytes: &[u8], mode: u32) -> Result<(), NativeHostError> {
    let parent = target.parent().ok_or_else(|| {
        NativeHostError::InvalidPath(format!("no parent directory for {}", target.display()))
    })?;
    let stem = target.file_name().and_then(|n| n.to_str()).unwrap_or("tmp");
    let pid = std::process::id();
    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true).mode(mode);
    let (tmp, mut file) = (|| -> Result<(PathBuf, fs::File), NativeHostError> {
        for _ in 0..TEMP_ATTEMPTS {
            let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
            let candidate = parent.join(format!(".{stem}.{pid}.{seq}.tmp"));
            match opts.open(&candidate) {
                Ok(file) => return Ok((candidate, file)),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(io_err(&e, "create temp file in", parent)),
            }
        }
        Err(io_err(
            &io::Error::from(io::ErrorKind::AlreadyExists),
            "allocate temp in",
            parent,
        ))
    })()?;
    let res = file
        .write_all(bytes)
        .and_then(|()| file.set_permissions(fs::Permissions::from_mode(mode)))
        .and_then(|()| file.sync_all());
    drop(file);
    res.and_then(|()| fs::rename(&tmp, target)).map_err(|err| {
        let _ = fs::remove_file(&tmp);
        io_err(&err, "write", target)
    })
}

fn io_err(err: &io::Error, op: &str, path: &Path) -> NativeHostError {
    NativeHostError::Io(io::Error::new(
        err.kind(),
        format!("{op} {}: {err}", path.display()),
    ))
}

#[cfg(test)]
#[path = "native_host_tests.rs"]
mod tests;
