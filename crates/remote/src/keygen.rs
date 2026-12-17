//! An ed25519 key pair made in memory, in OpenSSH's own form (`PROTOCOL.key`):
//! the private half goes to the Keychain and reaches ssh through a private agent,
//! never a file. Its comment is empty: nothing names this computer or its user.

use std::io::Read;
use std::path::Path;

use anclav_app::{AdapterError, NewKey, OwnKeyInfo};
use anclav_domain::{KeyName, PUBLIC_KEY_MAX_BYTES, PrivateKey, PublicKey, parse_authorized_key_line};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use ring::rand::{SecureRandom, SystemRandom};
use ring::signature::{Ed25519KeyPair, KeyPair};
use rustix::fs::{Mode, OFlags, open, openat};
use zeroize::Zeroizing;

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
    let mut seed = Zeroizing::new([0u8; 32]);
    rng.fill(seed.as_mut_slice())
        .map_err(|_| "the system's random source failed")?;
    let mut check = [0u8; 4];
    rng.fill(&mut check)
        .map_err(|_| "the system's random source failed")?;
    let pair = Ed25519KeyPair::from_seed_unchecked(seed.as_slice()).map_err(|_| "could not make the key")?;
    encode(&seed, pair.public_key().as_ref(), check)
}

/// Every buffer that holds the private half is wiped when dropped; only the
/// armoured text leaves, as the `PrivateKey` the Keychain keeps.
fn encode(seed: &[u8; 32], public: &[u8], check: [u8; 4]) -> Result<NewKey, AdapterError> {
    let blob = public_blob(public);
    let mut private = Zeroizing::new(Vec::new());
    private.extend_from_slice(&check);
    private.extend_from_slice(&check);
    put_string(&mut private, KEY_TYPE.as_bytes());
    put_string(&mut private, public);
    let mut both = Zeroizing::new(seed.to_vec());
    both.extend_from_slice(public);
    put_string(&mut private, &both);
    put_string(&mut private, b"");
    let mut pad = 1u8;
    while private.len() % BLOCK != 0 {
        private.push(pad);
        pad += 1;
    }

    let mut body = Zeroizing::new(MAGIC.to_vec());
    put_string(&mut body, b"none");
    put_string(&mut body, b"none");
    put_string(&mut body, b"");
    body.extend_from_slice(&1u32.to_be_bytes());
    put_string(&mut body, &blob);
    put_string(&mut body, &private);

    let text = Zeroizing::new(STANDARD.encode(body.as_slice()));
    let mut armoured = String::with_capacity(text.len() + text.len() / LINE + 80);
    armoured.push_str("-----BEGIN OPENSSH PRIVATE KEY-----\n");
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

/// Key pairs in `home`'s `~/.ssh` (a private key beside its `.pub`), by name.
pub fn own_keys(home: &Path) -> Vec<KeyName> {
    let dir = home.join(".ssh");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut names: Vec<KeyName> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let private = name.strip_suffix(".pub")?;
            dir.join(private)
                .is_file()
                .then(|| KeyName::try_from(private).ok())?
        })
        .collect();
    names.sort();
    names
}

/// Safely reads `~/.ssh/<name>.pub` (see [`read_own_pub`]), returning a single
/// validated OpenSSH public key line with any host comment stripped.
pub fn own_public_key(home: &Path, name: &KeyName) -> Result<String, AdapterError> {
    Ok(parse_authorized_key_line(&read_own_pub(home, name)?)?)
}

/// The key pairs in `~/.ssh` with what tells them apart (their public halves
/// only): one whose `.pub` cannot be read is left out.
pub fn own_key_infos(home: &Path) -> Vec<OwnKeyInfo> {
    own_keys(home)
        .into_iter()
        .filter_map(|name| {
            let text = read_own_pub(home, &name).ok()?;
            let line = parse_authorized_key_line(&text).ok()?;
            let (kind, key) = line.split_once(' ')?;
            let blob = STANDARD.decode(key).ok()?;
            let comment: String = text
                .lines()
                .next()?
                .split_whitespace()
                .skip(2)
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .filter(|c| !c.is_control())
                .take(COMMENT_MAX)
                .collect();
            Some(OwnKeyInfo {
                kind: kind.to_owned(),
                fingerprint: crate::host_key::fingerprint(&blob),
                comment,
                passphrase: crate::own_key_lock::has_passphrase(home, &name),
                name,
            })
        })
        .collect()
}

/// A comment longer than this is cut: it only tells keys apart.
const COMMENT_MAX: usize = 80;

/// Safely reads `~/.ssh/<name>.pub` without following symlinks on either
/// `~/.ssh` or the key file (closing TOCTOU via `open` + `openat` + `O_NOFOLLOW`
/// and `fstat` before bounded reading).
fn read_own_pub(home: &Path, name: &KeyName) -> Result<String, AdapterError> {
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
    Ok(String::from_utf8(bytes)?)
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

        let infos = own_key_infos(dir.path());
        assert!(infos.is_empty(), "no private halves beside them: {infos:?}");

        let link_home = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(&ssh, link_home.path().join(".ssh")).unwrap();
        assert!(own_public_key(link_home.path(), &KeyName::try_from("id_ed25519").unwrap()).is_err());
    }

    #[test]
    fn a_key_pair_is_told_apart_by_its_fingerprint_and_comment() {
        let dir = tempfile::tempdir().unwrap();
        let ssh = dir.path().join(".ssh");
        std::fs::create_dir(&ssh).unwrap();
        let made = new_key().unwrap();
        std::fs::write(ssh.join("work"), "private").unwrap();
        std::fs::write(ssh.join("work.pub"), format!("{} me@laptop  work\n", made.public)).unwrap();
        std::fs::write(ssh.join("bad"), "private").unwrap();
        std::fs::write(ssh.join("bad.pub"), "not a key\n").unwrap();
        let infos = own_key_infos(dir.path());
        assert_eq!(infos.len(), 1, "{infos:?}");
        let blob = STANDARD
            .decode(made.public.as_str().split(' ').nth(1).unwrap())
            .unwrap();
        assert_eq!(infos[0].name.as_str(), "work");
        assert_eq!(infos[0].kind, "ssh-ed25519");
        assert_eq!(infos[0].fingerprint, crate::host_key::fingerprint(&blob));
        assert_eq!(infos[0].comment, "me@laptop work");
        assert!(
            !infos[0].passphrase,
            "an unreadable private half is not known to have one"
        );
    }
}
