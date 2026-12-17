//! The files an SSH proxy exit is read from (ADR 0034): a private key the
//! person picked, and a saved server's pinned host key.

use std::io::Read as _;
#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt as _;
use std::path::Path;

use anclav_domain::{
    MAX_SSH_PRIVATE_KEY_BYTES, SshExitError, validate_ssh_host_key, validate_ssh_private_key,
};
use zeroize::Zeroizing;

use crate::error::{CommandError, CommandResult};

/// Never blocks on a FIFO. Symlinks are followed on purpose: the person picks
/// the file, and dotfile managers often link `~/.ssh` keys. `libc` is linked on
/// macOS only; `O_NONBLOCK` is `0o4000` on Linux `x86_64` and `arm64`.
#[cfg(target_os = "macos")]
const OPEN_NONBLOCK: i32 = libc::O_NONBLOCK;
#[cfg(all(unix, not(target_os = "macos")))]
const OPEN_NONBLOCK: i32 = 0o4000;

/// Reads a regular private-key file non-blockingly with the `MAX_SSH_PRIVATE_KEY_BYTES`
/// cap and validates its PEM/`OpenSSH` markers.
pub(crate) fn read_ssh_private_key_file(path: &Path) -> CommandResult<String> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    options.custom_flags(OPEN_NONBLOCK);
    let file = options.open(path)?;
    if !file.metadata()?.file_type().is_file() {
        return Err(CommandError::from(&SshExitError::InvalidPrivateKey));
    }
    let mut bytes = Zeroizing::new(Vec::new());
    file.take(MAX_SSH_PRIVATE_KEY_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > MAX_SSH_PRIVATE_KEY_BYTES {
        return Err(CommandError::from(&SshExitError::InvalidPrivateKey));
    }
    let raw = std::mem::take(&mut *bytes);
    let text = match String::from_utf8(raw) {
        Ok(s) => s,
        Err(e) => {
            let _ = Zeroizing::new(e.into_bytes());
            return Err(CommandError::from(&SshExitError::InvalidPrivateKey));
        }
    };
    if let Err(err) = validate_ssh_private_key(&text) {
        let _ = Zeroizing::new(text);
        return Err(CommandError::from(&err));
    }
    Ok(text)
}

/// Extracts the first valid `<key-type> <base64>` host key and `SHA256` fingerprint
/// from a server's pinned `known_hosts` file.
pub(crate) fn read_pinned_server_host_key(known_hosts: &Path) -> CommandResult<Option<(String, String)>> {
    let text = match std::fs::read_to_string(known_hosts) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(CommandError::failed(e)),
    };
    for line in text.lines() {
        let trimmed = line.trim_start();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('@') {
            continue;
        }
        let mut words = trimmed.split_ascii_whitespace();
        let (Some(_host), Some(key_type), Some(blob)) = (words.next(), words.next(), words.next()) else {
            continue;
        };
        let candidate = format!("{key_type} {blob}");
        if let Ok((canonical, fingerprint)) = validate_ssh_host_key(&candidate) {
            return Ok(Some((canonical, fingerprint)));
        }
    }
    Ok(None)
}
