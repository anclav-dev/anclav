//! Ids of deleted profiles, never handed out again. A profile's id names more
//! than its folder: its ssh entry (`anclav-<id>`, which agent apps remember),
//! its folder on a server, the app's per-profile state and the page's storage.
//! A new profile with a deleted one's name would get its id back and inherit
//! all of that; with the id retired it gets the next one (`work-2`).
//!
//! Kept as `retired-ids` in the data directory: a random salt on the first
//! line, then one keyed digest per id, never the id itself, so the file names
//! no deleted profile (it can only confirm a guessed one).

use std::fs::{self, OpenOptions};
use std::io::{self, Write as _};
use std::os::unix::fs::OpenOptionsExt as _;
use std::path::Path;

use anclav_domain::ProfileId;
use sha2::{Digest, Sha256};

use crate::scope::create_new;

const RETIRED_FILE: &str = "retired-ids";
const SALT_PREFIX: &str = "salt ";
/// Bytes of the salt (written as lowercase hex).
const SALT_BYTES: usize = 16;
/// Bytes of each id's digest kept (written as lowercase hex).
const DIGEST_BYTES: usize = 16;
const PRIVATE_FILE: u32 = 0o600;

/// Retires `id` in the data directory at `home`: no profile is made with it again.
pub(crate) fn retire(home: &Path, id: &ProfileId) -> io::Result<()> {
    let salt = salt(home)?;
    let mut file = OpenOptions::new()
        .append(true)
        .mode(PRIVATE_FILE)
        .open(home.join(RETIRED_FILE))?;
    // One write of a short line: appends of two processes never mix.
    file.write_all(format!("{}\n", digest(&salt, id)).as_bytes())?;
    file.sync_all()
}

/// Whether `id` was retired in the data directory at `home`. A file that is
/// not one of ours is an error, never "nothing retired".
pub(crate) fn is_retired(home: &Path, id: &ProfileId) -> io::Result<bool> {
    let text = match fs::read_to_string(home.join(RETIRED_FILE)) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    };
    let mut lines = text.lines();
    let salt = lines.next().and_then(parse_salt).ok_or_else(not_ours)?;
    let wanted = digest(&salt, id);
    Ok(lines.any(|line| line == wanted))
}

/// The file's salt, made with the file on first use.
fn salt(home: &Path) -> io::Result<String> {
    let path = home.join(RETIRED_FILE);
    loop {
        match fs::read_to_string(&path) {
            Ok(text) => return text.lines().next().and_then(parse_salt).ok_or_else(not_ours),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                let mut rng = rand::rng();
                let made = format!(
                    "{SALT_PREFIX}{}\n",
                    anclav_domain::random_hex(&mut rng, SALT_BYTES * 2)
                );
                // Another process may make it at the same moment: whichever
                // landed first is read back.
                create_new(&path, &made)?;
            }
            Err(e) => return Err(e),
        }
    }
}

fn parse_salt(line: &str) -> Option<String> {
    let hex = line.strip_prefix(SALT_PREFIX)?;
    (hex.len() == SALT_BYTES * 2 && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
        .then(|| hex.to_owned())
}

fn digest(salt: &str, id: &ProfileId) -> String {
    let sum = Sha256::new()
        .chain_update(salt.as_bytes())
        .chain_update([0u8])
        .chain_update(id.as_str().as_bytes())
        .finalize();
    anclav_domain::hex_encode(&sum[..DIGEST_BYTES])
}

fn not_ours() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!("{RETIRED_FILE} is not anclav's list of deleted profile ids"),
    )
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt as _;

    use super::*;

    fn id(s: &str) -> ProfileId {
        ProfileId::try_from(s).unwrap()
    }

    #[test]
    fn a_retired_id_is_known_by_its_digest_only() {
        let dir = tempfile::tempdir().unwrap();
        assert!(
            !is_retired(dir.path(), &id("work")).unwrap(),
            "nothing retired yet"
        );
        retire(dir.path(), &id("work")).unwrap();
        retire(dir.path(), &id("shop")).unwrap();
        assert!(is_retired(dir.path(), &id("work")).unwrap());
        assert!(is_retired(dir.path(), &id("shop")).unwrap());
        assert!(!is_retired(dir.path(), &id("work-2")).unwrap());

        let path = dir.path().join(RETIRED_FILE);
        let text = fs::read_to_string(&path).unwrap();
        assert!(!text.contains("work") && !text.contains("shop"), "{text}");
        assert_eq!(text.lines().count(), 3);
        assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);

        let other = tempfile::tempdir().unwrap();
        retire(other.path(), &id("work")).unwrap();
        let theirs = fs::read_to_string(other.path().join(RETIRED_FILE)).unwrap();
        assert_ne!(
            theirs.lines().nth(1),
            text.lines().nth(1),
            "salted per data directory"
        );
    }

    #[test]
    fn a_damaged_list_is_an_error_not_an_empty_one() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(RETIRED_FILE), "garbage\n").unwrap();
        assert!(is_retired(dir.path(), &id("work")).is_err());
        assert!(retire(dir.path(), &id("work")).is_err());
    }
}
