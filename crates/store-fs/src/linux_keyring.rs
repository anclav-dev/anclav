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

#[path = "linux_secret_tool.rs"]
mod secret_tool;

use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use anclav_app::AdapterError;
use anclav_domain::{ProfileSecrets, ServerSecrets};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use zeroize::Zeroizing;

pub(crate) use self::secret_tool::available as secret_service_available;
use crate::local_vault::VAULT_KEY_SERVICE;
use crate::vault_crypto::{MASTER_KEY_LEN, MasterKey, MasterKeyProvider, VaultError, decode_master_key};
use crate::vault_migrate::LegacySource;

type PortResult<T> = Result<T, AdapterError>;

const KEY_DIR_MODE: u32 = 0o700;
const KEY_FILE_MODE: u32 = 0o600;
const MAX_KEY_FILE_BYTES: u64 = 256;
static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// Human-readable label of the active Linux master-key backend for diagnostics.
#[must_use]
pub fn backend_label() -> &'static str {
    if secret_service_available() {
        "Linux Secret Service (secret-tool)"
    } else {
        "local keyfile (~/.config/anclav/keys)"
    }
}

fn resolve_key_dir(
    xdg: Option<PathBuf>,
    home: Option<PathBuf>,
    passwd_home: Option<PathBuf>,
) -> Option<PathBuf> {
    if let Some(dir) = xdg.filter(|p| p.is_absolute()) {
        return Some(dir.join("anclav/keys"));
    }
    if let Some(dir) = home.filter(|p| p.is_absolute()) {
        return Some(dir.join(".config/anclav/keys"));
    }
    passwd_home
        .filter(|p| p.is_absolute())
        .map(|dir| dir.join(".config/anclav/keys"))
}

fn passwd_home() -> Option<PathBuf> {
    nix::unistd::User::from_uid(nix::unistd::Uid::current())
        .ok()
        .flatten()
        .map(|u| u.dir)
}

fn default_key_dir() -> Option<PathBuf> {
    resolve_key_dir(
        std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from),
        std::env::var_os("HOME").map(PathBuf::from),
        passwd_home(),
    )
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
    if !dir.is_absolute() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "master key directory must be an absolute path",
        )
        .into());
    }
    let acct = sanitize_account(account)?;
    let svc = sanitize_account(service)?;
    Ok(dir.join(format!("{svc}.{acct}.key")))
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
    if !dir.is_absolute() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "master key directory must be an absolute path",
        )
        .into());
    }
    DirBuilder::new().recursive(true).mode(KEY_DIR_MODE).create(dir)?;
    fs::set_permissions(dir, fs::Permissions::from_mode(KEY_DIR_MODE))?;
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = dir.join(format!(".key-{}-{seq}.tmp", std::process::id()));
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
    key_dir: Option<PathBuf>,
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
            key_dir: Some(key_dir),
            use_secret_service: false,
        }
    }

    fn require_key_dir(&self) -> PortResult<&Path> {
        let Some(dir) = self.key_dir.as_deref() else {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "could not resolve an absolute master key directory",
            )
            .into());
        };
        if !dir.is_absolute() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "master key directory must be an absolute path",
            )
            .into());
        }
        Ok(dir)
    }
}

impl MasterKeyProvider for LinuxMasterKey {
    fn load(&self, account: &str) -> PortResult<Option<MasterKey>> {
        let account = sanitize_account(account)?;
        if self.use_secret_service
            && let Some(encoded) = secret_tool::lookup(VAULT_KEY_SERVICE, account)
        {
            return decode_base64_master_key(&encoded).map(Some);
        }
        let dir = self.require_key_dir()?;
        let path = key_file_path(dir, VAULT_KEY_SERVICE, account)?;
        read_keyfile(&path)
    }

    fn store(&self, account: &str, key: &MasterKey) -> PortResult<()> {
        let account = sanitize_account(account)?;
        let encoded = Zeroizing::new(STANDARD.encode(&key[..]));
        if self.use_secret_service && secret_tool::store(VAULT_KEY_SERVICE, account, &encoded) {
            // Remove any stale fallback keyfile so Secret Service and disk never diverge.
            if let Ok(dir) = self.require_key_dir()
                && let Ok(path) = key_file_path(dir, VAULT_KEY_SERVICE, account)
            {
                let _ = fs::remove_file(path);
            }
            return Ok(());
        }
        let dir = self.require_key_dir()?;
        let path = key_file_path(dir, VAULT_KEY_SERVICE, account)?;
        write_keyfile(dir, &path, &encoded)?;
        // Clear any stale Secret Service entry after writing to the keyfile backend.
        if self.use_secret_service {
            secret_tool::clear(VAULT_KEY_SERVICE, account);
        }
        Ok(())
    }

    fn delete(&self, account: &str) -> PortResult<()> {
        let account = sanitize_account(account)?;
        if self.use_secret_service {
            secret_tool::clear(VAULT_KEY_SERVICE, account);
        }
        let dir = self.require_key_dir()?;
        let path = key_file_path(dir, VAULT_KEY_SERVICE, account)?;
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
    let mut found = secret_tool::accounts(service);
    let prefix = format!("{service}.");
    if let Some(dir) = default_key_dir()
        && let Ok(entries) = fs::read_dir(dir)
    {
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
    secret_tool::clear(service, account);
    let Some(dir) = default_key_dir() else {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "could not resolve an absolute master key directory",
        )
        .into());
    };
    let path = key_file_path(&dir, service, account)?;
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
#[path = "linux_keyring_tests.rs"]
mod tests;
