//! Linux master-key storage for `vault.enc`: `FreeDesktop` Secret Service
//! (`secret-tool` over D-Bus) when a desktop keyring session is active, with a
//! private `0o600` host-local fallback keyfile under `$XDG_CONFIG_HOME/anclav/keys`
//! (`~/.config/anclav/keys`) for headless CLI / SSH / minimal-WM sessions.
//!
//! Security invariants:
//! - Master keys are 32 random bytes stored base64-encoded (zeroized in memory).
//! - Keyfile fallback lives outside `ANCLAV_HOME`, in a `0o700` directory with
//!   `0o600` regular files, opened with `O_NOFOLLOW` so symlinks are never followed.
//! - Zero `unsafe`.

use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anclav_app::AdapterError;
use anclav_domain::{ProfileSecrets, ServerSecrets};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use zeroize::Zeroizing;

use crate::local_vault::VAULT_KEY_SERVICE;
use crate::vault_crypto::{MASTER_KEY_LEN, MasterKey, MasterKeyProvider, VaultError, decode_master_key};
use crate::vault_migrate::LegacySource;

type PortResult<T> = Result<T, AdapterError>;

const KEY_DIR_MODE: u32 = 0o700;
const KEY_FILE_MODE: u32 = 0o600;
const SECRET_TOOL_BIN: &str = "secret-tool";
const MAX_KEY_FILE_BYTES: u64 = 256;

/// Returns whether a `FreeDesktop` Secret Service session appears usable.
pub(crate) fn secret_service_available() -> bool {
    let has_dbus = std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_some_and(|v| !v.is_empty());
    if !has_dbus {
        return false;
    }
    Command::new(SECRET_TOOL_BIN)
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok()
}

/// Human-readable label of the active Linux master-key backend for diagnostics.
#[must_use]
pub fn backend_label() -> &'static str {
    if secret_service_available() {
        "Linux Secret Service (secret-tool)"
    } else {
        "local keyfile (~/.config/anclav/keys)"
    }
}

fn default_key_dir() -> PathBuf {
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
    {
        return xdg.join("anclav/keys");
    }
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    home.join(".config/anclav/keys")
}

fn sanitize_account(account: &str) -> Result<&str, AdapterError> {
    let ok = !account.is_empty()
        && account.len() <= 128
        && !account.contains("..")
        && account
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'));
    if !ok {
        return Err(Box::new(VaultError::InvalidMasterKey));
    }
    Ok(account)
}

fn key_file_path(dir: &Path, service: &str, account: &str) -> Result<PathBuf, AdapterError> {
    let acct = sanitize_account(account)?;
    let svc = sanitize_account(service)?;
    Ok(dir.join(format!("{svc}.{acct}.key")))
}

fn secret_tool_lookup(service: &str, account: &str) -> Option<Zeroizing<String>> {
    if !secret_service_available() {
        return None;
    }
    let out = Command::new(SECRET_TOOL_BIN)
        .args(["lookup", "service", service, "account", account])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8(out.stdout).ok()?;
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(Zeroizing::new(trimmed.to_owned()))
}

fn secret_tool_store(service: &str, account: &str, encoded: &str) -> bool {
    if !secret_service_available() {
        return false;
    }
    let Ok(mut child) = Command::new(SECRET_TOOL_BIN)
        .args([
            "store",
            "--label=anclav vault master key",
            "service",
            service,
            "account",
            account,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    let written = child
        .stdin
        .take()
        .is_some_and(|mut stdin| stdin.write_all(encoded.as_bytes()).is_ok());
    written && child.wait().is_ok_and(|s| s.success())
}

fn secret_tool_clear(service: &str, account: &str) {
    if !secret_service_available() {
        return;
    }
    let _ = Command::new(SECRET_TOOL_BIN)
        .args(["clear", "service", service, "account", account])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

fn secret_tool_accounts(service: &str) -> Vec<String> {
    if !secret_service_available() {
        return Vec::new();
    }
    let Ok(out) = Command::new(SECRET_TOOL_BIN)
        .args(["search", "--all", "service", service])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
    else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|line| line.trim().strip_prefix("attribute.account = "))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

fn read_keyfile(path: &Path) -> PortResult<Option<MasterKey>> {
    let file = match OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)
    {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let meta = file.metadata()?;
    if !meta.is_file() {
        return Err(Box::new(VaultError::InvalidMasterKey));
    }
    let mut raw = Zeroizing::new(String::new());
    file.take(MAX_KEY_FILE_BYTES).read_to_string(&mut raw)?;
    decode_base64_master_key(raw.trim()).map(Some)
}

fn write_keyfile(dir: &Path, path: &Path, encoded: &str) -> PortResult<()> {
    DirBuilder::new().recursive(true).mode(KEY_DIR_MODE).create(dir)?;
    fs::set_permissions(dir, fs::Permissions::from_mode(KEY_DIR_MODE))?;
    let tmp = dir.join(format!(".key-{}.tmp", std::process::id()));
    let _ = fs::remove_file(&tmp);
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(KEY_FILE_MODE)
        .custom_flags(libc::O_NOFOLLOW)
        .open(&tmp)?;
    let write_res = file
        .write_all(encoded.as_bytes())
        .and_then(|()| file.write_all(b"\n"))
        .and_then(|()| file.set_permissions(fs::Permissions::from_mode(KEY_FILE_MODE)))
        .and_then(|()| file.sync_all());
    drop(file);
    if let Err(e) = write_res {
        let _ = fs::remove_file(&tmp);
        return Err(e.into());
    }
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(e.into());
    }
    if let Ok(d) = File::open(dir) {
        let _ = d.sync_all();
    }
    Ok(())
}

fn decode_base64_master_key(encoded: &str) -> PortResult<MasterKey> {
    let bytes = Zeroizing::new(
        STANDARD
            .decode(encoded.as_bytes())
            .map_err(|_| Box::new(VaultError::InvalidMasterKey) as AdapterError)?,
    );
    if bytes.len() != MASTER_KEY_LEN {
        return Err(Box::new(VaultError::InvalidMasterKey));
    }
    decode_master_key(&bytes)
}

/// Linux implementation of [`MasterKeyProvider`]: prefers Secret Service via
/// `secret-tool`, falling back cleanly to a `0o600` file outside `ANCLAV_HOME`.
#[derive(Debug, Clone)]
pub(crate) struct LinuxMasterKey {
    key_dir: PathBuf,
    use_secret_service: bool,
}

impl Default for LinuxMasterKey {
    fn default() -> Self {
        Self {
            key_dir: default_key_dir(),
            use_secret_service: true,
        }
    }
}

impl LinuxMasterKey {
    #[cfg(test)]
    fn file_only(key_dir: PathBuf) -> Self {
        Self {
            key_dir,
            use_secret_service: false,
        }
    }
}

impl MasterKeyProvider for LinuxMasterKey {
    fn load(&self, account: &str) -> PortResult<Option<MasterKey>> {
        let account = sanitize_account(account)?;
        if self.use_secret_service
            && let Some(encoded) = secret_tool_lookup(VAULT_KEY_SERVICE, account)
        {
            return decode_base64_master_key(&encoded).map(Some);
        }
        let path = key_file_path(&self.key_dir, VAULT_KEY_SERVICE, account)?;
        read_keyfile(&path)
    }

    fn store(&self, account: &str, key: &MasterKey) -> PortResult<()> {
        let account = sanitize_account(account)?;
        let encoded = Zeroizing::new(STANDARD.encode(&key[..]));
        if self.use_secret_service && secret_tool_store(VAULT_KEY_SERVICE, account, &encoded) {
            return Ok(());
        }
        let path = key_file_path(&self.key_dir, VAULT_KEY_SERVICE, account)?;
        write_keyfile(&self.key_dir, &path, &encoded)
    }

    fn delete(&self, account: &str) -> PortResult<()> {
        let account = sanitize_account(account)?;
        if self.use_secret_service {
            secret_tool_clear(VAULT_KEY_SERVICE, account);
        }
        let path = key_file_path(&self.key_dir, VAULT_KEY_SERVICE, account)?;
        match fs::remove_file(&path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        }
    }
}

/// Lists stored account names under `service` across Secret Service and keyfiles.
#[allow(
    clippy::unnecessary_wraps,
    reason = "matches macOS keychain::accounts signature"
)]
pub(crate) fn accounts(service: &str) -> PortResult<Vec<String>> {
    let mut found = secret_tool_accounts(service);
    let prefix = format!("{service}.");
    if let Ok(entries) = fs::read_dir(default_key_dir()) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if let Some(acct) = name
                .strip_prefix(&prefix)
                .and_then(|rest| rest.strip_suffix(".key"))
                && !found.iter().any(|existing| existing == acct)
            {
                found.push(acct.to_owned());
            }
        }
    }
    Ok(found)
}

/// Removes an item from Secret Service and keyfiles.
pub(crate) fn forget_item(service: &str, account: &str) -> PortResult<()> {
    secret_tool_clear(service, account);
    let path = key_file_path(&default_key_dir(), service, account)?;
    match fs::remove_file(&path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

/// Linux has no legacy macOS Keychain per-profile/per-server items to migrate.
#[derive(Debug, Default)]
pub(crate) struct NoopLegacySource;

impl LegacySource for NoopLegacySource {
    fn accounts(&self, _service: &'static str) -> PortResult<Vec<String>> {
        Ok(Vec::new())
    }

    fn read_profile(&self, _service: &'static str, _account: &str) -> PortResult<ProfileSecrets> {
        Ok(ProfileSecrets::default())
    }

    fn read_server(&self, _service: &'static str, _account: &str) -> PortResult<ServerSecrets> {
        Ok(ServerSecrets::default())
    }

    fn delete(&self, _service: &'static str, _account: &str) -> PortResult<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault_crypto::generate_master_key;

    #[test]
    fn keyfile_roundtrips_and_enforces_private_mode() {
        let dir = tempfile::tempdir().unwrap();
        let store = LinuxMasterKey::file_only(dir.path().join("keys"));
        let acct = "0123456789abcdef.master";
        assert!(store.load(acct).unwrap().is_none());

        let key = generate_master_key();
        store.store(acct, &key).unwrap();
        let loaded = store.load(acct).unwrap().unwrap();
        assert_eq!(*loaded, *key);

        let path = key_file_path(&store.key_dir, VAULT_KEY_SERVICE, acct).unwrap();
        let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, KEY_FILE_MODE);

        store.delete(acct).unwrap();
        assert!(store.load(acct).unwrap().is_none());
    }

    #[test]
    fn rejects_invalid_account_names() {
        let dir = tempfile::tempdir().unwrap();
        let store = LinuxMasterKey::file_only(dir.path().to_path_buf());
        for bad in ["", "../escape", "a/b", "a\0b", "has space"] {
            assert!(store.load(bad).is_err(), "{bad:?}");
        }
    }
}
