//! The extension as the person loads it: a copy of the shipped one in the data
//! directory, its Firefox manifests carrying this computer's add-on id. A
//! browser keeps an extension it loaded from a folder by that folder's path and
//! reads it again whenever it reloads the extension or starts: a moment without
//! the folder (or its manifest) there drops the extension from the browser for
//! good. So the copy is updated in place, file by file, each file swapped in
//! whole and the manifests last; the folder itself is never removed or moved.
//!
//! Every manifest of the copy carries a version made of the shipped one and a
//! number drawn from the shipped files' contents, so any change of the files
//! changes it: the running extension compares its own version with the copy's
//! (the native host tells it) and reloads itself when they differ.

use std::collections::BTreeSet;
use std::fs::{self, DirBuilder};
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use serde_json::Value;
use sha2::{Digest, Sha256};

use super::status::read_regular_manifest;
use super::{NativeHostError, atomic_write, io_err, validate_firefox_id};
use crate::json::{PRIVATE_FILE, private_dir};

/// The extension as the person loads it, in the data directory.
pub const EXTENSION_COPY_DIR: &str = "browser-extension";
/// The manifest Chromium browsers read (its `key` fixes the extension's id).
const CHROME_MANIFEST: &str = "manifest.json";
/// The Firefox manifests in the shipped extension (the ready folder's, and the
/// one the README has copied over `manifest.json`).
const FIREFOX_MANIFESTS: [&str; 2] = ["firefox/manifest.json", "manifest.firefox.json"];
/// Top-level folders of a checkout's extension no browser loads.
const NOT_SHIPPED: [&str; 1] = ["test"];
/// Version parts kept from the shipped manifest before the contents' number.
const SHIPPED_PARTS: usize = 3;
const DIR_MODE: u32 = 0o700;
/// Held while this process updates the copy.
static COPYING: Mutex<()> = Mutex::new(());

/// What [`sync_extension_copy`] left in place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtensionCopy {
    pub dir: PathBuf,
    /// The version every manifest of the copy carries.
    pub version: String,
    /// Whether anything in the copy was written or taken out.
    pub changed: bool,
}

/// One file of the extension: its path inside it and its bytes.
type Entry = (PathBuf, Vec<u8>);

/// Brings the copy of the shipped extension `source` in the data directory up
/// to date, in place: its Firefox manifests set to `firefox_id`, every manifest
/// to the copy's version, files that are the same left alone, files no longer
/// shipped taken out. Only folders and plain files are copied (a link in the
/// source is refused, as is a link or file in place of the copy's folder).
pub fn sync_extension_copy(
    source: &Path,
    data_dir: &Path,
    firefox_id: &str,
) -> Result<ExtensionCopy, NativeHostError> {
    validate_firefox_id(firefox_id)?;
    private_dir(data_dir).map_err(|e| io_err(&e, "create", data_dir))?;
    // One update at a time here: two (a start, an install) would write the
    // same files at once.
    let _one = COPYING.lock().unwrap_or_else(PoisonError::into_inner);
    let mut files = Vec::new();
    read_tree(source, Path::new(""), &mut files)?;
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let version = copy_version(&files);
    for (rel, bytes) in &mut files {
        let gecko = FIREFOX_MANIFESTS.iter().any(|m| rel == Path::new(m));
        if gecko || rel == Path::new(CHROME_MANIFEST) {
            *bytes = stamp(&source.join(&*rel), bytes, &version, gecko.then_some(firefox_id))?;
        }
    }
    let dest = data_dir.join(EXTENSION_COPY_DIR);
    ensure_own_dir(&dest)?;
    // The manifests last, Chrome's at the very end: a browser reading the
    // folder meanwhile finds a manifest whose files are all there.
    files.sort_by_key(|(rel, _)| manifest_rank(rel));
    let mut changed = false;
    for (rel, bytes) in &files {
        changed |= put(&dest, rel, bytes)?;
    }
    let keep: BTreeSet<&Path> = files.iter().map(|(rel, _)| rel.as_path()).collect();
    changed |= prune(&dest, Path::new(""), &keep)?;
    Ok(ExtensionCopy {
        dir: dest,
        version,
        changed,
    })
}

/// The version of the copy in `data_dir`, as its Chrome manifest says
/// (`None`: no copy, or not one this app made readable).
#[must_use]
pub fn extension_copy_version(data_dir: &Path) -> Option<String> {
    let manifest = read_regular_manifest(&data_dir.join(EXTENSION_COPY_DIR).join(CHROME_MANIFEST))?;
    manifest.get("version")?.as_str().map(str::to_owned)
}

fn manifest_rank(rel: &Path) -> u8 {
    if rel == Path::new(CHROME_MANIFEST) {
        2
    } else {
        u8::from(FIREFOX_MANIFESTS.iter().any(|m| rel == Path::new(m)))
    }
}

/// The shipped version's first parts and a number drawn from all the files'
/// contents: `0.2.0.41733`.
fn copy_version(files: &[Entry]) -> String {
    let shipped = files
        .iter()
        .find(|(rel, _)| rel == Path::new(CHROME_MANIFEST))
        .and_then(|(_, bytes)| serde_json::from_slice::<Value>(bytes).ok())
        .and_then(|m| m.get("version")?.as_str().map(str::to_owned))
        .unwrap_or_default();
    let mut parts: Vec<u32> = shipped
        .split('.')
        .map_while(|p| p.parse::<u16>().ok().map(u32::from))
        .take(SHIPPED_PARTS)
        .collect();
    parts.resize(SHIPPED_PARTS, 0);
    let mut hash = Sha256::new();
    for (rel, bytes) in files {
        hash.update(rel.to_string_lossy().as_bytes());
        hash.update([0]);
        hash.update(u64::try_from(bytes.len()).unwrap_or(u64::MAX).to_le_bytes());
        hash.update(bytes);
    }
    let digest = hash.finalize();
    parts.push(u32::from(u16::from_le_bytes([digest[0], digest[1]])));
    parts.iter().map(u32::to_string).collect::<Vec<_>>().join(".")
}

/// The manifest `bytes` (read from `path`) with `version` and, for Firefox's,
/// `browser_specific_settings.gecko.id` set.
fn stamp(
    path: &Path,
    bytes: &[u8],
    version: &str,
    gecko_id: Option<&str>,
) -> Result<Vec<u8>, NativeHostError> {
    let bad =
        |why: &dyn std::fmt::Display| NativeHostError::InvalidPath(format!("{}: {why}", path.display()));
    let mut manifest: Value = serde_json::from_slice(bytes).map_err(|e| bad(&e))?;
    let fields = manifest.as_object_mut().ok_or_else(|| bad(&"not an object"))?;
    fields.insert("version".into(), Value::String(version.to_owned()));
    if let Some(id) = gecko_id {
        let gecko = manifest
            .pointer_mut("/browser_specific_settings/gecko")
            .and_then(Value::as_object_mut)
            .ok_or_else(|| bad(&"no gecko settings"))?;
        gecko.insert("id".into(), Value::String(id.to_owned()));
    }
    let mut out =
        serde_json::to_string_pretty(&manifest).map_err(|e| NativeHostError::Io(io::Error::other(e)))?;
    out.push('\n');
    Ok(out.into_bytes())
}

/// Every plain file under `root.join(rel)`, with its path inside `root`.
fn read_tree(root: &Path, rel: &Path, out: &mut Vec<Entry>) -> Result<(), NativeHostError> {
    let dir = root.join(rel);
    for entry in fs::read_dir(&dir).map_err(|e| io_err(&e, "read", &dir))? {
        let entry = entry.map_err(|e| io_err(&e, "read", &dir))?;
        let name = entry.file_name();
        if rel.as_os_str().is_empty() && NOT_SHIPPED.iter().any(|n| name == *n) {
            continue;
        }
        let path = entry.path();
        let kind = entry.file_type().map_err(|e| io_err(&e, "inspect", &path))?;
        let child = rel.join(&name);
        if kind.is_dir() {
            read_tree(root, &child, out)?;
        } else if kind.is_file() {
            out.push((child, fs::read(&path).map_err(|e| io_err(&e, "read", &path))?));
        } else {
            return Err(NativeHostError::InvalidPath(format!(
                "{} is not a plain file",
                path.display()
            )));
        }
    }
    Ok(())
}

/// Makes `dir` a folder of its own: made when missing; a link or a file in
/// its place is refused (never followed, never replaced).
fn ensure_own_dir(dir: &Path) -> Result<(), NativeHostError> {
    match fs::symlink_metadata(dir) {
        Ok(meta) if meta.file_type().is_dir() => Ok(()),
        Ok(_) => Err(NativeHostError::InvalidPath(format!(
            "{} is not a folder",
            dir.display()
        ))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => DirBuilder::new()
            .mode(DIR_MODE)
            .create(dir)
            .map_err(|e| io_err(&e, "create", dir)),
        Err(e) => Err(io_err(&e, "inspect", dir)),
    }
}

/// Writes `bytes` at `rel` in the copy unless the same bytes are there; what
/// stands in the way inside the copy (a folder, a link) is taken out first.
fn put(dest: &Path, rel: &Path, bytes: &[u8]) -> Result<bool, NativeHostError> {
    let mut at = dest.to_path_buf();
    for part in rel.parent().into_iter().flat_map(Path::components) {
        at.push(part);
        match fs::symlink_metadata(&at) {
            Ok(meta) if meta.file_type().is_dir() => continue,
            Ok(_) => fs::remove_file(&at).map_err(|e| io_err(&e, "remove", &at))?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(io_err(&e, "inspect", &at)),
        }
        DirBuilder::new()
            .mode(DIR_MODE)
            .create(&at)
            .map_err(|e| io_err(&e, "create", &at))?;
    }
    let target = dest.join(rel);
    match fs::symlink_metadata(&target) {
        Ok(meta) if meta.file_type().is_file() => {
            if fs::read(&target).map_err(|e| io_err(&e, "read", &target))? == bytes {
                return Ok(false);
            }
        }
        Ok(meta) if meta.file_type().is_dir() => {
            fs::remove_dir_all(&target).map_err(|e| io_err(&e, "remove", &target))?;
        }
        // A link is replaced by the rename below, never followed.
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(io_err(&e, "inspect", &target)),
    }
    atomic_write(&target, bytes, PRIVATE_FILE)?;
    Ok(true)
}

/// Takes out of the copy what is not shipped any more (a temporary being
/// written beside a file is left to its writer).
fn prune(dest: &Path, rel: &Path, keep: &BTreeSet<&Path>) -> Result<bool, NativeHostError> {
    let dir = dest.join(rel);
    let mut changed = false;
    for entry in fs::read_dir(&dir).map_err(|e| io_err(&e, "read", &dir))? {
        let entry = entry.map_err(|e| io_err(&e, "read", &dir))?;
        let name = entry.file_name();
        let child = rel.join(&name);
        let path = entry.path();
        let kind = entry.file_type().map_err(|e| io_err(&e, "inspect", &path))?;
        if kind.is_dir() && keep.iter().any(|k| k.starts_with(&child)) {
            changed |= prune(dest, &child, keep)?;
        } else if kind.is_dir() {
            fs::remove_dir_all(&path).map_err(|e| io_err(&e, "remove", &path))?;
            changed = true;
        } else if !keep.contains(child.as_path()) && !is_temporary(&name) {
            fs::remove_file(&path).map_err(|e| io_err(&e, "remove", &path))?;
            changed = true;
        }
    }
    Ok(changed)
}

/// A temporary [`atomic_write`] makes beside its target: `.<name>.<pid>.<n>.tmp`.
fn is_temporary(name: &std::ffi::OsStr) -> bool {
    name.to_str().is_some_and(|n| n.starts_with('.'))
        && Path::new(name).extension().is_some_and(|e| e == "tmp")
}

#[cfg(test)]
#[path = "native_host_copy_tests.rs"]
mod tests;
