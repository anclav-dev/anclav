//! The Firefox add-on's id is this computer's own. A Firefox id is a free
//! string, not bound to a signing key as Chrome's is: a fixed id shipped with
//! the extension could be claimed on addons.mozilla.org by anyone, and an add-on
//! signed there under it would be let in by the native host. So each data
//! directory draws a random id once (`{uuid}`, which nobody can claim ahead),
//! registers only that one, and keeps a ready copy of the extension whose
//! Firefox manifest carries it, for the person to load (`native_host_copy.rs`).

use std::fs::{self, OpenOptions};
use std::io::{self, Write as _};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::sync::atomic::Ordering;

use rand::Rng;

use super::{NativeHostError, TEMP_SEQ, io_err, validate_firefox_id};
use crate::json::{PRIVATE_FILE, private_dir};

/// This data directory's Firefox add-on id, drawn once.
pub const FIREFOX_ID_FILE: &str = "firefox-addon-id";

/// This data directory's Firefox add-on id: the one already drawn, or a new
/// random `{uuid}` kept in [`FIREFOX_ID_FILE`]. A file that holds anything else
/// is refused, never replaced: the id is what the person's Firefox knows. Two
/// processes drawing at once keep the first one linked into place.
pub fn firefox_addon_id(data_dir: &Path) -> Result<String, NativeHostError> {
    let path = data_dir.join(FIREFOX_ID_FILE);
    if let Some(id) = read_id(&path)? {
        return Ok(id);
    }
    private_dir(data_dir).map_err(|e| io_err(&e, "create", data_dir))?;
    let id = random_id(&mut rand::rng());
    let drawn = data_dir.join(format!(".{FIREFOX_ID_FILE}.{}.new", unique()));
    let linked = write_new(&drawn, format!("{id}\n").as_bytes())
        .and_then(|()| fs::hard_link(&drawn, &path).map_err(|e| io_err(&e, "create", &path)));
    let _ = fs::remove_file(&drawn);
    match linked {
        Ok(()) => Ok(id),
        Err(NativeHostError::Io(e)) if e.kind() == io::ErrorKind::AlreadyExists => {
            read_id(&path)?.ok_or_else(|| io_err(&e, "read", &path))
        }
        Err(e) => Err(e),
    }
}

/// The id kept at `path`; `None` when none was drawn yet.
fn read_id(path: &Path) -> Result<Option<String>, NativeHostError> {
    match fs::read_to_string(path) {
        Ok(text) => {
            let id = text.trim();
            validate_firefox_id(id).map_err(|_| NativeHostError::DamagedIdFile(path.to_owned()))?;
            Ok(Some(id.to_owned()))
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(io_err(&e, "read", path)),
    }
}

/// A new private file at `path` (never an existing one) holding `bytes`.
fn write_new(path: &Path, bytes: &[u8]) -> Result<(), NativeHostError> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(PRIVATE_FILE)
        .open(path)
        .map_err(|e| io_err(&e, "create", path))?;
    file.write_all(bytes)
        .and_then(|()| file.sync_all())
        .map_err(|e| io_err(&e, "write", path))
}

/// A name part no other temporary of this process or another one has.
fn unique() -> String {
    format!(
        "{}.{}",
        std::process::id(),
        TEMP_SEQ.fetch_add(1, Ordering::Relaxed)
    )
}

/// A random version-4 UUID in braces, as Firefox writes add-on ids.
fn random_id(rng: &mut impl Rng) -> String {
    let mut b: [u8; 16] = rng.random();
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h = anclav_domain::hex_encode(&b);
    format!(
        "{{{}-{}-{}-{}-{}}}",
        &h[0..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..32]
    )
}

#[cfg(test)]
#[path = "native_host_firefox_tests.rs"]
mod tests;
