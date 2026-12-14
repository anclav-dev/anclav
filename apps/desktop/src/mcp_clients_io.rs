//! Safe bounded JSON file reading, symlink containment checks, and atomic
//! `0o600` temp-file-and-rename writes for host MCP client configs.

use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
#[cfg(unix)]
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{Map, Value};

use crate::error::{CommandError, CommandResult};

const MAX_CONFIG_BYTES: u64 = 1024 * 1024;
const CONFIG_FILE_MODE: u32 = 0o600;
const TEMP_ATTEMPTS: usize = 16;
static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// Walks every existing path prefix from `home` down to `home/rel_config` and
/// rejects any symlink that is dangling or resolves outside `home`.
pub(super) fn reject_escaping_symlinks(home: &Path, rel_config: &str) -> CommandResult<PathBuf> {
    let canon_home = home
        .canonicalize()
        .map_err(|e| CommandError::failed(format!("resolve home directory: {e}")))?;
    let mut cur = home.to_path_buf();
    let components: Vec<_> = Path::new(rel_config).components().collect();
    for (idx, comp) in components.iter().enumerate() {
        cur.push(comp.as_os_str());
        let is_last = idx + 1 == components.len();
        match fs::symlink_metadata(&cur) {
            Err(e) if e.kind() == ErrorKind::NotFound => break,
            Err(e) => return Err(CommandError::failed(format!("inspect {}: {e}", cur.display()))),
            Ok(meta) => {
                if meta.file_type().is_symlink() {
                    let resolved = cur.canonicalize().map_err(|_| {
                        CommandError::failed(format!("refused dangling symlink: {}", cur.display()))
                    })?;
                    if !resolved.starts_with(&canon_home) {
                        return Err(CommandError::failed(format!(
                            "refused symlink outside home directory: {}",
                            cur.display()
                        )));
                    }
                    if is_last && !resolved.is_file() {
                        return Err(CommandError::failed(format!(
                            "config path is not a regular file: {}",
                            cur.display()
                        )));
                    }
                } else if !is_last && !meta.file_type().is_dir() {
                    return Err(CommandError::failed(format!(
                        "config parent is not a directory: {}",
                        cur.display()
                    )));
                } else if is_last && !meta.file_type().is_file() {
                    return Err(CommandError::failed(format!(
                        "config path is not a regular file: {}",
                        cur.display()
                    )));
                }
            }
        }
    }
    Ok(home.join(rel_config))
}

/// Reads and parses a JSON object from `path`, returning `Ok(None)` when absent.
/// Rejects oversized files, invalid JSON, and non-object roots without modifying `path`.
pub(super) fn read_json_object(path: &Path) -> CommandResult<Option<Map<String, Value>>> {
    let file = match File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(CommandError::failed(format!("open {}: {e}", path.display()))),
    };
    let mut bytes = Vec::new();
    file.take(MAX_CONFIG_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| CommandError::failed(format!("read {}: {e}", path.display())))?;
    let max = usize::try_from(MAX_CONFIG_BYTES).unwrap_or(usize::MAX);
    if bytes.len() > max {
        return Err(CommandError::failed(format!(
            "config file exceeds size limit: {}",
            path.display()
        )));
    }
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return Ok(Some(Map::new()));
    }
    let value: Value = serde_json::from_slice(&bytes)
        .map_err(|e| CommandError::failed(format!("invalid JSON in {}: {e}", path.display())))?;
    match value {
        Value::Object(map) => Ok(Some(map)),
        _ => Err(CommandError::failed(format!(
            "config root must be a JSON object: {}",
            path.display()
        ))),
    }
}

/// Writes `root` to a unique `0o600` sibling temp file (`O_CREAT | O_EXCL`),
/// syncs it, and atomically renames it onto `target`.
pub(super) fn atomic_write_json(target: &Path, root: &Map<String, Value>) -> CommandResult<()> {
    let parent = target
        .parent()
        .ok_or_else(|| CommandError::failed(format!("no parent directory for {}", target.display())))?;
    fs::create_dir_all(parent)
        .map_err(|e| CommandError::failed(format!("create {}: {e}", parent.display())))?;
    let mut payload = serde_json::to_string_pretty(&Value::Object(root.clone()))
        .map_err(|e| CommandError::failed(format!("serialize JSON: {e}")))?;
    payload.push('\n');

    let stem = target.file_name().and_then(|n| n.to_str()).unwrap_or("mcp");
    let pid = std::process::id();
    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    opts.mode(CONFIG_FILE_MODE);

    let (tmp_path, mut file) = (|| -> CommandResult<(PathBuf, File)> {
        for _ in 0..TEMP_ATTEMPTS {
            let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
            let candidate = parent.join(format!(".{stem}.{pid}.{seq}.tmp"));
            match opts.open(&candidate) {
                Ok(f) => return Ok((candidate, f)),
                Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
                Err(e) => {
                    return Err(CommandError::failed(format!(
                        "create temp file in {}: {e}",
                        parent.display()
                    )));
                }
            }
        }
        Err(CommandError::failed(format!(
            "allocate temp file in {}",
            parent.display()
        )))
    })()?;

    let write_res = file.write_all(payload.as_bytes()).and_then(|()| {
        #[cfg(unix)]
        {
            file.set_permissions(fs::Permissions::from_mode(CONFIG_FILE_MODE))?;
        }
        file.sync_all()
    });
    drop(file);
    write_res
        .and_then(|()| fs::rename(&tmp_path, target))
        .map_err(|e| {
            let _ = fs::remove_file(&tmp_path);
            CommandError::failed(format!("write {}: {e}", target.display()))
        })
}
