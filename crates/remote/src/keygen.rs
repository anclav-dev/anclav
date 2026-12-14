//! An ed25519 key pair made in memory, in OpenSSH's own form (`PROTOCOL.key`):
//! the private half goes to the Keychain and reaches ssh through a private agent,
//! never a file. Its comment is empty: nothing names this computer or its user.

use std::io::Read;
use std::path::Path;

use anclav_app::{AdapterError, NewKey};
use anclav_domain::{KeyName, PUBLIC_KEY_MAX_BYTES, PrivateKey, PublicKey, parse_authorized_key_line};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use ring::rand::{SecureRandom, SystemRandom};
use ring::signature::{Ed25519KeyPair, KeyPair};
use rustix::fs::{Mode, OFlags, open, openat};

const KEY_TYPE: &str = "ssh-ed25519";
const MAGIC: &[u8] = b"openssh-key-v1\0";
/// An unencrypted key's private part is padded to this block size.
const BLOCK: usize = 8;
/// OpenSSH wraps the armoured key at this width.
const LINE: usize = 70;

fn put_string(out: &mut Vec<u8>, bytes: &[u8]) {
    let len = u32::try_from(bytes.len()).unwrap_or(u32::MAX);
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(bytes);
}

/// The public key as it travels: its type, then its 32 bytes.
fn public_blob(public: &[u8]) -> Vec<u8> {
    let mut blob = Vec::new();
    put_string(&mut blob, KEY_TYPE.as_bytes());
    put_string(&mut blob, public);
    blob
}

pub fn new_key() -> Result<NewKey, AdapterError> {
    let rng = SystemRandom::new();
    let mut seed = [0u8; 32];
    rng.fill(&mut seed)
        .map_err(|_| "the system's random source failed")?;
    let mut check = [0u8; 4];
    rng.fill(&mut check)
        .map_err(|_| "the system's random source failed")?;
    let pair = Ed25519KeyPair::from_seed_unchecked(&seed).map_err(|_| "could not make the key")?;
    encode(&seed, pair.public_key().as_ref(), check)
}

fn encode(seed: &[u8; 32], public: &[u8], check: [u8; 4]) -> Result<NewKey, AdapterError> {
    let blob = public_blob(public);
    let mut private = Vec::new();
    private.extend_from_slice(&check);
    private.extend_from_slice(&check);
    put_string(&mut private, KEY_TYPE.as_bytes());
    put_string(&mut private, public);
    let mut both = seed.to_vec();
    both.extend_from_slice(public);
    put_string(&mut private, &both);
    put_string(&mut private, b"");
    let mut pad = 1u8;
    while private.len() % BLOCK != 0 {
        private.push(pad);
        pad += 1;
    }

    let mut body = MAGIC.to_vec();
    put_string(&mut body, b"none");
    put_string(&mut body, b"none");
    put_string(&mut body, b"");
    body.extend_from_slice(&1u32.to_be_bytes());
    put_string(&mut body, &blob);
    put_string(&mut body, &private);

    let text = STANDARD.encode(&body);
    let mut armoured = String::from("-----BEGIN OPENSSH PRIVATE KEY-----\n");
    for line in text.as_bytes().chunks(LINE) {
        armoured.push_str(std::str::from_utf8(line)?);
        armoured.push('\n');
    }
    armoured.push_str("-----END OPENSSH PRIVATE KEY-----\n");
    Ok(NewKey {
        private: PrivateKey(armoured),
        public: PublicKey::try_from(format!("{KEY_TYPE} {}", STANDARD.encode(&blob)))?,
    })
}

/// Safely reads `~/.ssh/<name>.pub` without following symlinks on either
/// `~/.ssh` or the key file (closing TOCTOU via `open` + `openat` + `O_NOFOLLOW`
/// and `fstat` before bounded reading), returning a single validated OpenSSH
/// public key line with any host comment stripped.
pub fn own_public_key(home: &Path, name: &KeyName) -> Result<String, AdapterError> {
    let key_name = name.as_str();
    if key_name.contains(['/', '\\']) || key_name.contains("..") {
        return Err("invalid key name".into());
    }
    let dir_fd = open(
        home.join(".ssh"),
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )?;
    let file_fd = openat(
        &dir_fd,
        format!("{key_name}.pub"),
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    )?;
    let file = std::fs::File::from(file_fd);
    let meta = file.metadata()?;
    if !meta.file_type().is_file() {
        return Err("public key must be a regular file".into());
    }
    if meta.len() > PUBLIC_KEY_MAX_BYTES as u64 {
        return Err("public key file is too large".into());
    }
    let mut bytes = Vec::new();
    file.take((PUBLIC_KEY_MAX_BYTES + 1) as u64)
        .read_to_end(&mut bytes)?;
    if bytes.len() > PUBLIC_KEY_MAX_BYTES {
        return Err("public key file is too large".into());
    }
    Ok(parse_authorized_key_line(&String::from_utf8(bytes)?)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_keys_differ_and_the_public_half_has_no_comment() {
        let (a, b) = (new_key().unwrap(), new_key().unwrap());
        assert_ne!(a.public, b.public);
        assert_eq!(a.public.as_str().split(' ').count(), 2, "no comment");
        assert!(a.private.0.starts_with("-----BEGIN OPENSSH PRIVATE KEY-----\n"));
    }

    #[test]
    fn own_public_key_strips_comment_and_rejects_symlinks_and_oversized() {
        let dir = tempfile::tempdir().unwrap();
        let ssh = dir.path().join(".ssh");
        std::fs::create_dir(&ssh).unwrap();
        std::fs::write(ssh.join("id_ed25519.pub"), "ssh-ed25519 AAAA+/= me@host\n").unwrap();
        std::fs::write(ssh.join("big.pub"), format!("ssh-ed25519 {}\n", "A".repeat(9000))).unwrap();
        std::fs::write(ssh.join("multi.pub"), "ssh-ed25519 AAAA\nssh-ed25519 BBBB\n").unwrap();
        std::os::unix::fs::symlink(ssh.join("id_ed25519.pub"), ssh.join("link.pub")).unwrap();

        let read = |n: &str| own_public_key(dir.path(), &KeyName::try_from(n).unwrap());
        assert_eq!(read("id_ed25519").unwrap(), "ssh-ed25519 AAAA+/=");
        for bad in ["big", "multi", "link", "missing"] {
            assert!(read(bad).is_err(), "{bad}");
        }

        let link_home = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(&ssh, link_home.path().join(".ssh")).unwrap();
        assert!(own_public_key(link_home.path(), &KeyName::try_from("id_ed25519").unwrap()).is_err());
    }
}
