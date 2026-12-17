//! Cross-platform private master-key file storage (`~/.config/anclav/keys`,
//! mode `0600`) for `vault.enc`.
//!
//! Security invariants:
//! - Master keys are 32 random bytes stored base64-encoded and zeroized in memory.
//! - Keyfiles live outside `ANCLAV_HOME`, in a `0o700` directory with `0o600`
//!   regular files, written atomically via temp file + `fsync` + `rename`.
//! - All reads and existence checks refuse symlinks (`O_NOFOLLOW` / `symlink_metadata`),
//!   for the key directory as for the key; both must be this user's, and a key or
//!   directory others could read (restored from a dotfiles repository, a synced
//!   folder) is made private again before it is used.
//! - On macOS, newly written keyfiles are marked excluded from Time Machine backups
//!   before `rename` so the keyfile is never backed up alongside `vault.enc`.
//! - Zero `unsafe`.

use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use anclav_app::AdapterError;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use rand::RngCore;
use zeroize::Zeroizing;

use crate::backup;
use crate::local_vault::VAULT_KEY_SERVICE;
use crate::vault_crypto::{MASTER_KEY_LEN, MasterKey, MasterKeyProvider, VaultError, decode_master_key};

type PortResult<T> = Result<T, AdapterError>;

pub(crate) const KEY_DIR_MODE: u32 = 0o700;
pub(crate) const KEY_FILE_MODE: u32 = 0o600;
const MAX_KEY_FILE_BYTES: u64 = 256;
static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

pub(crate) fn resolve_key_dir(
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

pub(crate) fn default_key_dir() -> Option<PathBuf> {
    resolve_key_dir(
        std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from),
        std::env::var_os("HOME").map(PathBuf::from),
        passwd_home(),
    )
}

pub(crate) fn sanitize_account(account: &str) -> Result<&str, AdapterError> {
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

pub(crate) fn key_file_path(dir: &Path, service: &str, account: &str) -> Result<PathBuf, AdapterError> {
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

pub(crate) fn decode_base64_master_key(encoded: &str) -> PortResult<MasterKey> {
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

/// Something in the key directory that is not this user's alone.
fn not_private(what: &str) -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        format!("the master key {what} must be a real one owned by this user"),
    )
}

/// `dir` (when it exists) is a real directory, this user's, private (`0700`).
fn check_key_dir(dir: &Path) -> io::Result<()> {
    let meta = match fs::symlink_metadata(dir) {
        Ok(meta) => meta,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    if meta.file_type().is_symlink() || !meta.is_dir() || meta.uid() != nix::unistd::geteuid().as_raw() {
        return Err(not_private("directory"));
    }
    if meta.mode() & 0o077 != 0 {
        fs::set_permissions(dir, fs::Permissions::from_mode(KEY_DIR_MODE))?;
    }
    Ok(())
}

pub(crate) fn read_keyfile(path: &Path) -> PortResult<Option<MasterKey>> {
    if let Some(dir) = path.parent() {
        check_key_dir(dir)?;
    }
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
    if meta.uid() != nix::unistd::geteuid().as_raw() {
        return Err(not_private("file").into());
    }
    if meta.mode() & 0o077 != 0 {
        file.set_permissions(fs::Permissions::from_mode(KEY_FILE_MODE))?;
    }
    let mut raw = Zeroizing::new(String::new());
    file.take(MAX_KEY_FILE_BYTES).read_to_string(&mut raw)?;
    decode_base64_master_key(raw.trim()).map(Some)
}

pub(crate) fn write_keyfile(dir: &Path, path: &Path, encoded: &str) -> PortResult<()> {
    if !dir.is_absolute() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "master key directory must be an absolute path",
        )
        .into());
    }
    DirBuilder::new().recursive(true).mode(KEY_DIR_MODE).create(dir)?;
    check_key_dir(dir)?;
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let mut nonce = [0u8; 8];
    rand::rng().fill_bytes(&mut nonce);
    let hex = u64::from_ne_bytes(nonce);
    let tmp = dir.join(format!(".key-{}-{seq}-{hex:016x}.tmp", std::process::id()));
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
    // Exclude from Time Machine on macOS before moving into place.
    let _ = backup::exclude(&tmp);
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(e.into());
    }
    if let Ok(d) = File::open(dir) {
        let _ = d.sync_all();
    }
    Ok(())
}

pub(crate) fn delete_keyfile(dir: &Path, service: &str, account: &str) -> PortResult<()> {
    let path = key_file_path(dir, service, account)?;
    match fs::remove_file(&path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

/// Returns `true` when a regular (non-symlink) keyfile exists for `(service, account)` in `dir`.
pub(crate) fn keyfile_exists_in(dir: &Path, service: &str, account: &str) -> bool {
    key_file_path(dir, service, account)
        .ok()
        .and_then(|path| fs::symlink_metadata(&path).ok())
        .is_some_and(|meta| meta.file_type().is_file())
}

pub(crate) fn list_keyfile_accounts_in(dir: &Path, service: &str) -> Vec<String> {
    let mut found = Vec::new();
    let prefix = format!("{service}.");
    let Ok(entries) = fs::read_dir(dir) else {
        return found;
    };
    for entry in entries.flatten() {
        if !entry.file_type().is_ok_and(|t| t.is_file()) {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if let Some(acct) = name
            .strip_prefix(&prefix)
            .and_then(|rest| rest.strip_suffix(".key"))
            && !found.iter().any(|existing| existing == acct)
        {
            found.push(acct.to_owned());
        }
    }
    found
}

pub(crate) fn list_keyfile_accounts(service: &str) -> Vec<String> {
    default_key_dir()
        .map(|dir| list_keyfile_accounts_in(&dir, service))
        .unwrap_or_default()
}

/// Local `0o600` keyfile implementation of [`MasterKeyProvider`].
#[derive(Debug, Clone)]
pub(crate) struct KeyfileMasterKey {
    key_dir: Option<PathBuf>,
}

impl Default for KeyfileMasterKey {
    fn default() -> Self {
        Self {
            key_dir: default_key_dir(),
        }
    }
}

impl KeyfileMasterKey {
    #[cfg(test)]
    pub(crate) fn in_dir(dir: PathBuf) -> Self {
        Self { key_dir: Some(dir) }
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

impl MasterKeyProvider for KeyfileMasterKey {
    fn load(&self, account: &str) -> PortResult<Option<MasterKey>> {
        let account = sanitize_account(account)?;
        let dir = self.require_key_dir()?;
        let path = key_file_path(dir, VAULT_KEY_SERVICE, account)?;
        read_keyfile(&path)
    }

    fn store(&self, account: &str, key: &MasterKey) -> PortResult<()> {
        let account = sanitize_account(account)?;
        let encoded = Zeroizing::new(STANDARD.encode(&key[..]));
        let dir = self.require_key_dir()?;
        let path = key_file_path(dir, VAULT_KEY_SERVICE, account)?;
        write_keyfile(dir, &path, &encoded)
    }

    fn delete(&self, account: &str) -> PortResult<()> {
        let account = sanitize_account(account)?;
        let dir = self.require_key_dir()?;
        delete_keyfile(dir, VAULT_KEY_SERVICE, account)
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use super::*;
    use crate::vault_crypto::generate_master_key;

    const ACCOUNT: &str = "0123456789abcdef.master";

    #[test]
    fn keys_others_could_read_are_made_private_and_symlinked_key_dirs_refused() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("keys");
        let store = KeyfileMasterKey::in_dir(dir.clone());
        let key = generate_master_key();
        store.store(ACCOUNT, &key).unwrap();
        let path = key_file_path(&dir, VAULT_KEY_SERVICE, ACCOUNT).unwrap();
        // As restored from a dotfiles repository.
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(store.load(ACCOUNT).unwrap(), Some(key.clone()));
        let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!((mode(&dir), mode(&path)), (KEY_DIR_MODE, KEY_FILE_MODE));

        // A key directory that is a symlink (to wherever) is never read.
        let linked = d.path().join("linked");
        symlink(&dir, &linked).unwrap();
        assert!(KeyfileMasterKey::in_dir(linked).load(ACCOUNT).is_err());
    }
}
