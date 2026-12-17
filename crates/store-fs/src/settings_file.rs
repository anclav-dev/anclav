//! Reading `settings.json` without ever trusting a guess: a file that exists
//! but cannot be read or understood is an error, never the defaults. The
//! defaults turn the global entry hop off, so reading a damaged file as them
//! would send every profile's traffic from this computer's own address.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::json;

/// Next to `settings.json`: the last damaged copy, kept for the person (or a
/// bug report) whatever later happens to the file itself.
const DAMAGED_SUFFIX: &str = "damaged";

/// `settings.json` exists but cannot be read or understood. Everything that
/// depends on it (starting machines, the checks of their route) is refused
/// until the file is fixed or removed; the file is left as it is.
#[derive(Debug, thiserror::Error)]
#[error(
    "the settings file {} cannot be read ({why}): anything that depends on it is refused until it is fixed \
     (removing it instead turns the global entry hop and every other setting back to the defaults){}",
    path.display(),
    kept.as_ref().map(|k| format!("; a copy was kept at {}", k.display())).unwrap_or_default()
)]
pub struct SettingsUnreadable {
    pub path: PathBuf,
    pub why: String,
    /// The damaged file's copy, when it could be read and was kept.
    pub kept: Option<PathBuf>,
}

impl SettingsUnreadable {
    /// The file could not be read at all (`EACCES`, `EIO`, …).
    pub(crate) fn io(path: &Path, e: &io::Error) -> Self {
        Self {
            path: path.to_owned(),
            why: e.to_string(),
            kept: None,
        }
    }

    /// The file was read but does not parse (truncated, edited by hand, or
    /// holding a value this version does not know): a copy is kept first.
    pub(crate) fn damaged(path: &Path, bytes: &[u8], e: &serde_json::Error) -> Self {
        Self {
            path: path.to_owned(),
            why: e.to_string(),
            kept: keep_copy(path, bytes).ok(),
        }
    }
}

/// `settings.json.damaged`, written only when it does not hold these bytes yet.
fn keep_copy(path: &Path, bytes: &[u8]) -> io::Result<PathBuf> {
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(".");
    name.push(DAMAGED_SUFFIX);
    let copy = path.with_file_name(name);
    match fs::read(&copy) {
        Ok(kept) if kept == bytes => return Ok(copy),
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    json::write_durable(&copy, bytes)?;
    Ok(copy)
}
