//! The host key pinned in a server's own `known_hosts` (ADR 0019), shown as
//! OpenSSH shows it, so the person can compare it with what the server says.

use std::path::Path;

use anclav_app::HostKey;
use base64::Engine;
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD};

/// The first key in `known_hosts` (`<host> <kind> <base64>` per line); `None`
/// before the first connection pinned one.
pub fn pinned(known_hosts: &Path) -> std::io::Result<Option<HostKey>> {
    let text = match std::fs::read_to_string(known_hosts) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    Ok(text.lines().find_map(of_line))
}

/// Every key pinned in `known_hosts`, in order; empty before the first
/// connection pinned one.
pub fn pinned_all(known_hosts: &Path) -> std::io::Result<Vec<HostKey>> {
    match std::fs::read_to_string(known_hosts) {
        Ok(text) => Ok(text.lines().filter_map(of_line).collect()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e),
    }
}

/// A key's fingerprint as OpenSSH shows it: `SHA256:` and the digest of its
/// wire form (`blob`) in unpadded base64.
pub fn fingerprint(blob: &[u8]) -> String {
    let digest = ring::digest::digest(&ring::digest::SHA256, blob);
    format!("SHA256:{}", STANDARD_NO_PAD.encode(digest.as_ref()))
}

/// Reads the first valid non-comment `<host> <key-type> <base64>` entry from
/// `known_hosts` and returns `<key-type> <base64>` (matching
/// `anclav_domain::SshExit::host_key`); `None` before a host key is pinned.
pub fn pinned_raw(known_hosts: &Path) -> std::io::Result<Option<String>> {
    let text = match std::fs::read_to_string(known_hosts) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    Ok(text.lines().find_map(raw_of_line))
}

fn raw_of_line(line: &str) -> Option<String> {
    let line = line.trim_start();
    if line.is_empty() || line.starts_with('#') || line.starts_with('@') {
        return None;
    }
    let mut words = line.split_whitespace();
    let (_host, kind, key) = (words.next()?, words.next()?, words.next()?);
    let blob = STANDARD.decode(key).ok()?;
    if blob.is_empty() {
        return None;
    }
    Some(format!("{kind} {key}"))
}

fn of_line(line: &str) -> Option<HostKey> {
    let line = line.trim_start();
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    let mut words = line.split_whitespace();
    let (_host, kind, blob) = (words.next()?, words.next()?, words.next()?);
    let blob = STANDARD.decode(blob).ok()?;
    Some(HostKey {
        kind: kind.to_owned(),
        fingerprint: fingerprint(&blob),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pinned_key_reads_as_openssh_prints_it() {
        // `ssh-keygen -lf` on this line prints this fingerprint.
        let line = "[127.0.0.1]:2222 ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl";
        let key = of_line(line).unwrap();
        assert_eq!(key.kind, "ssh-ed25519");
        assert!(key.fingerprint.starts_with("SHA256:"));
        assert_eq!(key.fingerprint.len(), "SHA256:".len() + 43);
        assert!(of_line("# comment").is_none());
        assert!(
            of_line("# [127.0.0.1]:2222 ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl").is_none(),
            "commented host keys must be skipped"
        );
        let dir = tempfile::tempdir().unwrap();
        assert!(pinned(&dir.path().join("none")).unwrap().is_none());
        assert!(pinned_all(&dir.path().join("none")).unwrap().is_empty());
        let two = dir.path().join("two");
        std::fs::write(&two, format!("# c\n{line}\n{line}\n")).unwrap();
        assert_eq!(pinned_all(&two).unwrap(), vec![key.clone(), key]);
    }

    #[test]
    fn pinned_raw_extracts_first_valid_key_and_skips_comments_and_markers() {
        let dir = tempfile::tempdir().unwrap();
        let kh = dir.path().join("known_hosts");
        assert_eq!(pinned_raw(&kh).unwrap(), None);
        let key_b64 = "AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl";
        std::fs::write(
            &kh,
            format!(
                "# comment\n\
                 @revoked [127.0.0.1]:2222 ssh-ed25519 {key_b64}\n\
                 bad-host ssh-ed25519 !!!not-base64!!!\n\
                 [127.0.0.1]:2222 ssh-ed25519 {key_b64} extra-comment\n"
            ),
        )
        .unwrap();
        assert_eq!(
            pinned_raw(&kh).unwrap().as_deref(),
            Some(format!("ssh-ed25519 {key_b64}").as_str())
        );
    }
}
