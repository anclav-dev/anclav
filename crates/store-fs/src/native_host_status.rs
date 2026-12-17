//! Read-only inspection and ownership checks for installed Native Messaging host manifests.

use std::fs::{self, File};
use std::io::Read;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::retired::allows_retired;
use super::{
    BrowserKind, CHROME_ORIGIN_PREFIX, HOST_NAME, MANIFEST_FILE, TARGETS, WRAPPER_FILE, existing_manifests,
    validate_chrome_id, validate_firefox_id,
};

/// Upper bound on manifest files read during status/ownership inspection.
pub(super) const MAX_MANIFEST_BYTES: u64 = 64 * 1024;
/// Owner execute permission bit required on the wrapper script.
const OWNER_EXEC_BIT: u32 = 0o100;
/// Group/world write permission bits forbidden on the wrapper script.
const GROUP_WORLD_WRITE_BITS: u32 = 0o022;

/// Structured status of one browser's Native Messaging host registration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrowserHostStatus {
    pub id: &'static str,
    pub label: &'static str,
    pub kind: BrowserKind,
    pub installed: bool,
    pub valid_wrapper: bool,
    pub allowed_id: Option<String>,
    /// Every id the manifest lets in, when it runs this data directory's
    /// helper (another one's lets in nothing through it).
    pub allowed_ids: Vec<String>,
    pub manifest_path: PathBuf,
}

/// Returns manifests under `user_home` belonging to `data_dir` (for custom `ANCLAV_HOME`,
/// only manifests whose `"path"` points to `data_dir/native-host`).
pub fn owned_manifests(user_home: &Path, data_dir: &Path, is_platform_default: bool) -> Vec<PathBuf> {
    let all = existing_manifests(user_home);
    if is_platform_default {
        return all;
    }
    let expected = data_dir.join(WRAPPER_FILE);
    let canon = expected.canonicalize().ok();
    all.into_iter()
        .filter(|m| {
            read_regular_manifest(m).is_some_and(|v| manifest_points_to(&v, &expected, canon.as_deref()))
        })
        .collect()
}

/// Reads structured registration status for every supported browser under `user_home`.
pub fn status_in(user_home: &Path, data_dir: &Path) -> Vec<BrowserHostStatus> {
    let expected = data_dir.join(WRAPPER_FILE);
    let canon = expected.canonicalize().ok();
    let wrapper_ok = is_safe_executable_wrapper(&expected);

    TARGETS
        .iter()
        .map(|t| {
            let manifest_path = user_home.join(t.rel_dir).join(MANIFEST_FILE);
            let installed = fs::symlink_metadata(&manifest_path).is_ok();
            let (valid_wrapper, allowed_id, allowed_ids) =
                read_regular_manifest(&manifest_path).map_or((false, None, Vec::new()), |v| {
                    let ours = manifest_points_to(&v, &expected, canon.as_deref());
                    // A manifest that still lets in a retired id needs an update.
                    let valid = wrapper_ok
                        && manifest_is_valid_host(&v)
                        && ours
                        && !(t.kind == BrowserKind::Firefox && allows_retired(&v));
                    let ids = allowed_ids(&v, t.kind);
                    (valid, ids.first().cloned(), if ours { ids } else { Vec::new() })
                });
            BrowserHostStatus {
                id: t.id,
                label: t.label,
                kind: t.kind,
                installed,
                valid_wrapper,
                allowed_id,
                allowed_ids,
                manifest_path,
            }
        })
        .collect()
}

fn is_safe_executable_wrapper(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| {
        let mode = meta.permissions().mode();
        meta.file_type().is_file() && (mode & OWNER_EXEC_BIT) != 0 && (mode & GROUP_WORLD_WRITE_BITS) == 0
    })
}

pub(super) fn read_regular_manifest(path: &Path) -> Option<Value> {
    let lmeta = fs::symlink_metadata(path).ok()?;
    if !lmeta.file_type().is_file() || lmeta.len() > MAX_MANIFEST_BYTES {
        return None;
    }
    let file = File::open(path).ok()?;
    let fmeta = file.metadata().ok()?;
    if !fmeta.file_type().is_file()
        || fmeta.len() > MAX_MANIFEST_BYTES
        || fmeta.dev() != lmeta.dev()
        || fmeta.ino() != lmeta.ino()
    {
        return None;
    }
    let cap = usize::try_from(MAX_MANIFEST_BYTES).ok()?;
    let mut buf = Vec::new();
    file.take(MAX_MANIFEST_BYTES + 1).read_to_end(&mut buf).ok()?;
    if buf.len() > cap {
        return None;
    }
    serde_json::from_slice(&buf).ok()
}

fn manifest_is_valid_host(val: &Value) -> bool {
    val.get("name").and_then(Value::as_str) == Some(HOST_NAME)
        && val.get("type").and_then(Value::as_str) == Some("stdio")
}

pub(super) fn manifest_points_to(val: &Value, expected: &Path, expected_canon: Option<&Path>) -> bool {
    let Some(p) = val.get("path").and_then(Value::as_str).map(Path::new) else {
        return false;
    };
    p == expected
        || expected_canon
            .zip(p.canonicalize().ok())
            .is_some_and(|(a, b)| a == b)
}

/// The valid ids the manifest `val` lets in, in its order.
fn allowed_ids(val: &Value, kind: BrowserKind) -> Vec<String> {
    let key = if kind == BrowserKind::Chrome {
        "allowed_origins"
    } else {
        "allowed_extensions"
    };
    val.get(key)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter_map(|e| match kind {
            BrowserKind::Chrome => {
                let id = e.strip_prefix(CHROME_ORIGIN_PREFIX)?.strip_suffix('/')?;
                validate_chrome_id(id).is_ok().then(|| id.to_owned())
            }
            BrowserKind::Firefox => validate_firefox_id(e).is_ok().then(|| e.to_owned()),
        })
        .collect()
}
