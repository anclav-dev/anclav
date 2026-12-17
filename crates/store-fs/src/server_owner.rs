//! This data directory's secret for naming itself to servers (ADR 0019): a server
//! keeps, beside each profile's folder, which install made it, and refuses the
//! commands of any other. The app sends each server only a token derived from
//! this secret and that server's id, so no two servers see the same name for
//! one install. Made once, kept in `server-owner` (mode 0600) with the rest of
//! the data: a restored data directory is the same install again.

use std::fs;
use std::io;
use std::path::Path;

use rand::RngCore as _;
use zeroize::Zeroizing;

use crate::scope::create_new;

const OWNER_FILE: &str = "server-owner";
/// Bytes of the secret (written as lowercase hex).
const SECRET_BYTES: usize = 32;

/// The secret of the data directory at `home`, made on first use.
pub fn server_owner_secret(home: &Path) -> io::Result<Zeroizing<String>> {
    let path = home.join(OWNER_FILE);
    loop {
        match fs::read_to_string(&path) {
            Ok(text) => {
                let secret = Zeroizing::new(text.trim().to_owned());
                if secret.len() != SECRET_BYTES * 2 || !secret.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        format!("{} is not this install's secret", path.display()),
                    ));
                }
                return Ok(secret);
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                let mut raw = Zeroizing::new([0u8; SECRET_BYTES]);
                rand::rng().fill_bytes(&mut *raw);
                let made = Zeroizing::new(anclav_domain::hex_encode(&*raw));
                // Another process may make it at the same moment: whichever
                // landed first is read back.
                create_new(&path, &made)?;
            }
            Err(e) => return Err(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt as _;

    use super::*;

    #[test]
    fn an_install_keeps_one_private_secret() {
        let dir = tempfile::tempdir().unwrap();
        let first = server_owner_secret(dir.path()).unwrap();
        assert_eq!(first.len(), 64);
        assert_eq!(*server_owner_secret(dir.path()).unwrap(), *first);
        let mode = fs::metadata(dir.path().join(OWNER_FILE))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);
        let other = tempfile::tempdir().unwrap();
        assert_ne!(*server_owner_secret(other.path()).unwrap(), *first);
    }
}
