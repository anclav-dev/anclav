//! Whether a key pair in the person's `~/.ssh` has a passphrase. A one-time
//! login with it runs ssh with no agent and no prompt (`BatchMode=yes`), so
//! such a key can never sign there: it is shown as not usable instead of being
//! offered and then read as «the server did not take this key» (W6-06).

use std::io::Read;
use std::path::Path;

use anclav_domain::KeyName;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use zeroize::Zeroizing;

/// How much of a key file is read: its header and the start of its body.
const HEAD_BYTES: usize = 512;
/// Base64 characters decoded: 120 make 90 bytes, past the magic (15), the
/// length (4) and any cipher name OpenSSH uses.
const CIPHER_CHARS: usize = 120;
const OPENSSH_BEGIN: &str = concat!("-----BEGIN ", "OPENSSH PRIVATE KEY-----");
const MAGIC: &[u8] = b"openssh-key-v1\0";

/// Whether `~/.ssh/<name>` is encrypted with a passphrase. A key kept behind a
/// link (dotfile managers) is read through it; a file that cannot be read is
/// not known to have one.
pub fn has_passphrase(home: &Path, name: &KeyName) -> bool {
    read_head(home, name).is_some_and(|head| encrypted(&head))
}

/// The key file's first bytes, enough for its header and cipher name: the
/// rest of the private key is never read. Wiped from memory when dropped.
fn read_head(home: &Path, name: &KeyName) -> Option<Zeroizing<Vec<u8>>> {
    let file = std::fs::File::open(home.join(".ssh").join(name.as_str())).ok()?;
    if !file.metadata().ok()?.file_type().is_file() {
        return None;
    }
    let mut head = Zeroizing::new(Vec::with_capacity(HEAD_BYTES));
    file.take(HEAD_BYTES as u64).read_to_end(&mut head).ok()?;
    Some(head)
}

/// OpenSSH's own form names its cipher (`none` without a passphrase) right
/// after its magic; the older PEM forms say `ENCRYPTED` in their header.
fn encrypted(head: &[u8]) -> bool {
    // Borrowed, never copied: what is not UTF-8 ends the text read.
    let text = match std::str::from_utf8(head) {
        Ok(text) => text,
        Err(e) => std::str::from_utf8(head.get(..e.valid_up_to()).unwrap_or_default()).unwrap_or_default(),
    };
    if text.contains("Proc-Type: 4,ENCRYPTED") || text.contains("-----BEGIN ENCRYPTED PRIVATE KEY-----") {
        return true;
    }
    let Some((_, rest)) = text.split_once(OPENSSH_BEGIN) else {
        return false;
    };
    // The first base64 characters hold the magic, the length and the cipher name.
    let mut armoured = Zeroizing::new(String::new());
    armoured.extend(
        rest.chars()
            .filter(|c| !c.is_whitespace())
            .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '='))
            .take(CIPHER_CHARS),
    );
    let Ok(blob) = STANDARD.decode(armoured.as_bytes()).map(Zeroizing::new) else {
        return false;
    };
    let Some(rest) = blob.strip_prefix(MAGIC) else {
        return false;
    };
    let Some((len, rest)) = rest.split_first_chunk::<4>() else {
        return false;
    };
    let len = usize::try_from(u32::from_be_bytes(*len)).unwrap_or(usize::MAX);
    rest.get(..len).is_some_and(|cipher| cipher != b"none")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn armoured(cipher: &str) -> String {
        let mut blob = MAGIC.to_vec();
        blob.extend_from_slice(&u32::try_from(cipher.len()).unwrap().to_be_bytes());
        blob.extend_from_slice(cipher.as_bytes());
        blob.extend_from_slice(&[0, 0, 0, 0]);
        format!(
            "{OPENSSH_BEGIN}\n{}\n{}OPENSSH PRIVATE KEY-----\n",
            STANDARD.encode(blob),
            "-----END "
        )
    }

    #[test]
    fn a_key_with_a_passphrase_is_told_apart() {
        let dir = tempfile::tempdir().unwrap();
        let ssh = dir.path().join(".ssh");
        std::fs::create_dir(&ssh).unwrap();
        std::fs::write(ssh.join("plain"), armoured("none")).unwrap();
        std::fs::write(ssh.join("locked"), armoured("aes256-ctr")).unwrap();
        std::fs::write(
            ssh.join("pem"),
            concat!(
                "-----BEGIN ",
                "RSA PRIVATE KEY-----\nProc-Type: 4,ENCRYPTED\nDEK-Info: AES-128-CBC,00\n\nAAAA\n-----END ",
                "RSA PRIVATE KEY-----\n"
            ),
        )
        .unwrap();
        std::fs::write(
            ssh.join("made"),
            crate::keygen::new_key().unwrap().private.0.clone(),
        )
        .unwrap();
        std::os::unix::fs::symlink(ssh.join("locked"), ssh.join("link")).unwrap();
        let locked = |n: &str| has_passphrase(dir.path(), &KeyName::try_from(n).unwrap());
        assert!(locked("locked"));
        assert!(locked("pem"));
        assert!(!locked("plain"));
        assert!(!locked("made"), "the app's own keys have none");
        assert!(locked("link"), "a key behind a link is read through it");
        assert!(!locked("missing"));
    }
}
