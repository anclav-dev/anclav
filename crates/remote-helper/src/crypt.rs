//! Optional per-profile `gocryptfs` container on a server (ADR 0019, Phase 5a).
//!
//! Ciphertext lives in `<data>/profiles/<id>.crypt/` (mode 0700) and mounts
//! onto `<data>/profiles/<id>/` (mode 0700). Passphrases arrive strictly on
//! stdin, are held inside `zeroize::Zeroizing`, and are piped to `gocryptfs`
//! over stdin — never in command-line arguments, environment variables, or files.

use std::fs;
use std::io::{ErrorKind, Read};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use zeroize::Zeroizing;

use crate::machine::{Places, Units, is_running, private_dir, unit};

const CRYPT_SUFFIX: &str = ".crypt";
const GOCRYPTFS_CONF: &str = "gocryptfs.conf";
/// Upper bound for a passphrase read from stdin (a 32-byte hex key is 64 bytes).
const MAX_PASSPHRASE_BYTES: usize = 4096;

/// State of a profile's optional `gocryptfs` container.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CryptState {
    Plain,
    Locked,
    Unlocked,
}

impl CryptState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Plain => "plain",
            Self::Locked => "locked",
            Self::Unlocked => "unlocked",
        }
    }
}

/// Container filesystem operations, mocked in tests (`system::Linux` implements it).
pub trait Crypt {
    /// Initializes a new `gocryptfs` ciphertext directory with `passphrase` on stdin.
    fn init(&self, cipher_dir: &Path, passphrase: &[u8]) -> Result<()>;
    /// Mounts `cipher_dir` onto `mountpoint` with `passphrase` on stdin.
    fn mount(&self, cipher_dir: &Path, mountpoint: &Path, passphrase: &[u8]) -> Result<()>;
    /// Unmounts `mountpoint` via `fusermount3 -u` (fallback `fusermount -u`).
    fn unmount(&self, mountpoint: &Path) -> Result<()>;
    /// Reports whether `mountpoint` is currently mounted.
    fn is_mounted(&self, mountpoint: &Path) -> Result<bool>;
}

/// Ciphertext folder `<data>/profiles/<id>.crypt`.
pub fn cipher_dir(places: &Places, id: &str) -> PathBuf {
    places.data.join("profiles").join(format!("{id}{CRYPT_SUFFIX}"))
}

fn reject_symlink(path: &Path) -> Result<Option<fs::Metadata>> {
    match fs::symlink_metadata(path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                bail!("refusing symlink at {}", path.display());
            }
            Ok(Some(meta))
        }
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("stat {}", path.display())),
    }
}

/// Current container state for profile `id`.
pub fn state(places: &Places, id: &str, crypt: &impl Crypt) -> Result<CryptState> {
    let cipher = cipher_dir(places, id);
    let plain = places.profile(id);
    let cipher_meta = reject_symlink(&cipher)?;
    let _ = reject_symlink(&plain)?;
    if !cipher_meta.is_some_and(|m| m.is_dir()) {
        return Ok(CryptState::Plain);
    }
    if crypt.is_mounted(&plain)? {
        Ok(CryptState::Unlocked)
    } else {
        Ok(CryptState::Locked)
    }
}

/// Reads a single passphrase line from `input` into a zeroizing buffer.
fn read_passphrase(input: &mut impl Read) -> Result<Zeroizing<Vec<u8>>> {
    let mut raw = Zeroizing::new(Vec::new());
    input
        .take((MAX_PASSPHRASE_BYTES + 1) as u64)
        .read_to_end(&mut raw)
        .context("read passphrase from stdin")?;
    if raw.len() > MAX_PASSPHRASE_BYTES {
        bail!("passphrase exceeds maximum length");
    }
    if raw.last() == Some(&b'\n') {
        raw.pop();
        if raw.last() == Some(&b'\r') {
            raw.pop();
        }
    }
    if raw.is_empty() {
        bail!("empty passphrase on stdin");
    }
    if raw.iter().any(|&b| matches!(b, b'\n' | b'\r' | b'\0')) {
        bail!("passphrase must be a single line without NUL bytes");
    }
    Ok(raw)
}

fn dir_non_empty(path: &Path) -> Result<bool> {
    match fs::read_dir(path) {
        Ok(mut entries) => Ok(entries.next().is_some()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e).with_context(|| format!("read {}", path.display())),
    }
}

/// Initializes `profiles/<id>.crypt` with the passphrase on `input`.
/// Refuses if the machine is running, a container/symlink already exists, or the
/// plain profile folder already contains files.
pub fn init_crypt(
    places: &Places,
    id: &str,
    units: &impl Units,
    crypt: &impl Crypt,
    input: &mut impl Read,
) -> Result<()> {
    if is_running(&units.state(&unit(id))?) {
        bail!("the machine is running");
    }
    let passphrase = read_passphrase(input)?;
    let cipher = cipher_dir(places, id);
    match fs::symlink_metadata(&cipher) {
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Ok(meta) if meta.file_type().is_symlink() => bail!("refusing symlink at {}", cipher.display()),
        Ok(_) => bail!("an encrypted container already exists for this profile"),
        Err(e) => return Err(e).with_context(|| format!("stat {}", cipher.display())),
    }
    let plain = places.profile(id);
    if let Some(meta) = reject_symlink(&plain)?
        && !meta.is_dir()
    {
        bail!("profile path {} is not a directory", plain.display());
    }
    if crypt.is_mounted(&plain)? {
        bail!("the profile folder is already mounted");
    }
    if dir_non_empty(&plain)? {
        bail!("the profile folder already has unencrypted files");
    }
    private_dir(&cipher)?;
    private_dir(&plain)?;
    if let Err(err) = crypt.init(&cipher, &passphrase) {
        if !cipher.join(GOCRYPTFS_CONF).exists() {
            let _ = fs::remove_dir(&cipher);
        }
        return Err(err);
    }
    Ok(())
}

/// Mounts `profiles/<id>.crypt` onto `profiles/<id>` with the passphrase on `input`.
/// Stops any in-flight `anclav-lock@<id>.service` first so an async post-exit
/// lock cannot unmount right after this mount. Refuses when no `.crypt` directory
/// exists (never silently initializes).
pub fn unlock(
    places: &Places,
    id: &str,
    units: &impl Units,
    crypt: &impl Crypt,
    input: &mut impl Read,
) -> Result<()> {
    let passphrase = read_passphrase(input)?;
    let cipher = cipher_dir(places, id);
    if !reject_symlink(&cipher)?.is_some_and(|m| m.is_dir()) {
        bail!("no encrypted container for this profile");
    }
    let plain = places.profile(id);
    if let Some(meta) = reject_symlink(&plain)?
        && !meta.is_dir()
    {
        bail!("profile path {} is not a directory", plain.display());
    }
    units.stop_lock(id)?;
    if crypt.is_mounted(&plain)? {
        return Ok(());
    }
    if dir_non_empty(&plain)? {
        bail!("the profile mountpoint is not empty");
    }
    private_dir(&plain)?;
    crypt.mount(&cipher, &plain, &passphrase)
}

/// Unmounts `profiles/<id>` if mounted; strictly refused unless the machine
/// unit is inactive or failed.
pub fn lock(places: &Places, id: &str, units: &impl Units, crypt: &impl Crypt) -> Result<()> {
    if is_running(&units.state(&unit(id))?) {
        bail!("the machine is running");
    }
    let plain = places.profile(id);
    let _ = reject_symlink(&plain)?;
    if !crypt.is_mounted(&plain)? {
        return Ok(());
    }
    crypt.unmount(&plain)
}

/// Decodes `/proc/mounts` octal escapes (`\040`, `\011`, `\012`, `\134`, …)
/// into raw path bytes without panicking on malformed input.
pub fn unescape_mount_field(field: &str) -> Vec<u8> {
    let bytes = field.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\'
            && i + 3 < bytes.len()
            && let (Some(d0), Some(d1), Some(d2)) = (
                octal_digit(bytes[i + 1]),
                octal_digit(bytes[i + 2]),
                octal_digit(bytes[i + 3]),
            )
            && let Ok(val) = u8::try_from((u16::from(d0) << 6) | (u16::from(d1) << 3) | u16::from(d2))
        {
            out.push(val);
            i += 4;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    out
}

const fn octal_digit(b: u8) -> Option<u8> {
    if b >= b'0' && b <= b'7' {
        Some(b - b'0')
    } else {
        None
    }
}

fn strip_trailing_slashes(mut bytes: &[u8]) -> &[u8] {
    while bytes.len() > 1 && bytes.last() == Some(&b'/') {
        bytes = &bytes[..bytes.len() - 1];
    }
    bytes
}

/// Returns `true` iff `/proc/mounts` `contents` contains an exact mountpoint
/// entry matching `target`.
pub fn proc_mounts_has(contents: &str, target: &Path) -> bool {
    let want = strip_trailing_slashes(target.as_os_str().as_bytes());
    if want.is_empty() {
        return false;
    }
    contents.lines().any(|line| {
        let Some(field) = line.split_ascii_whitespace().nth(1) else {
            return false;
        };
        let decoded = unescape_mount_field(field);
        strip_trailing_slashes(&decoded) == want
    })
}

#[cfg(test)]
#[path = "crypt_tests.rs"]
mod tests;
