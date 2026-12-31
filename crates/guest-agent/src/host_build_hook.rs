//! Enabled-tools-only launchers and live enabled list for computer tools (ADR 0038).
//!
//! When one or more computer tools are enabled for this profile:
//! - `/var/lib/host-tools/bin` (root-owned `0o755`) holds one launcher per enabled
//!   program name (`0o755`), exec-ing `/usr/local/bin/host-build -- '<name>' "$@"`.
//!   Stale launchers not in the current list are removed on every sync.
//! - `/etc/profile.d/host-tools.sh` appends `/var/lib/host-tools/bin` to the END of
//!   `PATH` so native Linux binaries always take precedence.
//! - `/run/guest-agent/computer-tools.json` (`0o644`) holds the sorted enabled list
//!   for the guest stdio MCP server (`host-tools-mcp`) to read live on every call.
//!
//! When no computer tools are enabled, `/etc/profile.d/host-tools.sh`,
//! `/var/lib/host-tools/bin`, `/run/guest-agent/computer-tools.json`, and
//! agent-owned `/usr/local/bin/{host-build,host-tools-mcp}` symlinks are removed.

#![cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "called from run on Linux; unit-tested on all hosts")
)]

use std::collections::BTreeSet;
use std::fs;
use std::io::{self, ErrorKind, Write};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::rules::{
    AGENT_NAME, AtOpener, HOST_BUILD_CLI, SYSTEM_LAYER_DIR, TOOLS_MCP_CLI, is_agent_link,
    replace_opener,
};

/// Monotonic suffix so concurrent atomic temp files beside the same target never collide.
static NEXT_TMP_ID: AtomicU64 = AtomicU64::new(0);

/// Shell profile snippet appending the launchers directory to the end of `PATH`.
const HOOK_FILE: &str = "etc/profile.d/host-tools.sh";
/// Root-owned directory holding launchers for currently enabled computer tools.
const LAUNCHERS_DIR: &str = "var/lib/host-tools/bin";
/// Live JSON list of currently enabled tool names read by `host-tools-mcp`.
const TOOLS_STATE_FILE: &str = "run/guest-agent/computer-tools.json";
/// Forwarder CLI executed by every launcher.
const FORWARDER: &str = "/usr/local/bin/host-build";
/// Mode for directories and executable launchers (root-owned, world-readable/runnable).
const EXEC_MODE: u32 = 0o755;
/// Mode for `/run/guest-agent` (traverse-only for unprivileged users).
const TRAVERSE_MODE: u32 = 0o711;
/// Mode for profile script and live state JSON (root-owned, world-readable).
const FILE_MODE: u32 = 0o644;
/// Upper bound when reading `/run/guest-agent/computer-tools.json`.
const TOOLS_STATE_MAX_BYTES: u64 = 64 * 1024;
/// CLI symlinks synced only while one or more computer tools are enabled.
const CLI_LINKS: [&str; 2] = [HOST_BUILD_CLI, TOOLS_MCP_CLI];

/// Absolute path to the launchers directory inside the guest.
pub fn launchers_dir() -> PathBuf {
    Path::new("/").join(LAUNCHERS_DIR)
}

/// Absolute path to the live enabled-tools JSON file inside the guest.
pub fn tools_state_path() -> PathBuf {
    Path::new("/").join(TOOLS_STATE_FILE)
}

/// Profile snippet text: appends the launchers directory to the end of `PATH`.
pub fn hook_text() -> String {
    let dir = launchers_dir();
    let dir = dir.display();
    format!("case \":$PATH:\" in *\":{dir}:\"*) ;; *) PATH=\"${{PATH:+$PATH:}}{dir}\"; export PATH ;; esac\n")
}

/// Launcher script text for one validated program name.
pub fn launcher_text(name: &str) -> String {
    format!("#!/bin/sh\nexec {FORWARDER} -- '{name}' \"$@\"\n")
}

/// Filters, deduplicates, and sorts `tools` to valid plain program names only.
pub fn validated_tools(tools: &[String]) -> Vec<String> {
    let set: BTreeSet<&str> = tools
        .iter()
        .map(String::as_str)
        .filter(|name| anclav_guest_protocol::is_program_name(name))
        .collect();
    set.into_iter().map(str::to_owned).collect()
}

/// Atomically syncs enabled computer tool launchers, `/etc/profile.d/host-tools.sh`,
/// `/run/guest-agent/computer-tools.json`, and `/usr/local/bin/{host-build,host-tools-mcp}`
/// under `root`. When no tools are enabled, all of those artifacts are removed.
///
/// Returns the deduplicated, sorted list of valid enabled program names.
pub fn sync_tools_in(root: &Path, tools: &[String]) -> io::Result<Vec<String>> {
    let valid = validated_tools(tools);
    let state_path = root.join(TOOLS_STATE_FILE);
    let hook = root.join(HOOK_FILE);
    let dir = root.join(LAUNCHERS_DIR);
    if valid.is_empty() {
        remove_if_present(&state_path)?;
        remove_if_present(&hook)?;
        remove_dir_if_present(&dir)?;
        for link in CLI_LINKS {
            let path = root.join(link.trim_start_matches('/'));
            if is_agent_link(&at_path(&path)) {
                remove_if_present(&path)?;
            }
        }
        return Ok(valid);
    }

    let exe = default_agent_exe();
    for link in CLI_LINKS {
        let path = root.join(link.trim_start_matches('/'));
        if !replace_opener(&at_path(&path), &exe) {
            continue;
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let seq = NEXT_TMP_ID.fetch_add(1, Ordering::Relaxed);
        let tmp = path.with_extension(format!("guest-agent.tmp.{seq}"));
        remove_if_present(&tmp)?;
        symlink(&exe, &tmp)?;
        if let Err(err) = fs::rename(&tmp, &path) {
            let _ = remove_if_present(&tmp);
            return Err(err);
        }
    }

    if let Some(parent) = state_path.parent() {
        fs::create_dir_all(parent)?;
        fs::set_permissions(parent, fs::Permissions::from_mode(TRAVERSE_MODE))?;
    }
    let mut state_bytes = serde_json::to_vec(&valid).map_err(io::Error::other)?;
    state_bytes.push(b'\n');
    write_if_changed(&state_path, &state_bytes, FILE_MODE)?;

    fs::create_dir_all(&dir)?;
    fs::set_permissions(&dir, fs::Permissions::from_mode(EXEC_MODE))?;

    let wanted: BTreeSet<&str> = valid.iter().map(String::as_str).collect();
    for entry in fs::read_dir(&dir)? {
        let entry = entry?;
        let keep = entry
            .file_name()
            .to_str()
            .is_some_and(|name| wanted.contains(name));
        if !keep {
            let path = entry.path();
            if entry.file_type()?.is_dir() {
                remove_dir_if_present(&path)?;
            } else {
                remove_if_present(&path)?;
            }
        }
    }

    for name in &valid {
        let path = dir.join(name);
        if let Ok(meta) = fs::symlink_metadata(&path) {
            if meta.is_dir() {
                remove_dir_if_present(&path)?;
            } else if meta.file_type().is_symlink() {
                remove_if_present(&path)?;
            }
        }
        write_if_changed(&path, launcher_text(name).as_bytes(), EXEC_MODE)?;
    }

    if let Some(parent) = hook.parent() {
        fs::create_dir_all(parent)?;
    }
    write_if_changed(&hook, hook_text().as_bytes(), FILE_MODE)?;
    Ok(valid)
}

/// Reads the live enabled tool list from `path`, returning an empty list when
/// missing or unreadable and filtering out any invalid program names.
pub fn read_enabled_tools(path: &Path) -> Vec<String> {
    let Some(bytes) = crate::fd_files::read_path_bounded(path, TOOLS_STATE_MAX_BYTES) else {
        return Vec::new();
    };
    let Ok(list) = serde_json::from_slice::<Vec<String>>(&bytes) else {
        return Vec::new();
    };
    validated_tools(&list)
}

/// Writes `path` whole unless it already holds `bytes` with `mode`.
pub(crate) fn write_if_changed(path: &Path, bytes: &[u8], mode: u32) -> io::Result<()> {
    let same = fs::read(path).is_ok_and(|old| old == bytes)
        && fs::symlink_metadata(path)
            .is_ok_and(|m| m.file_type().is_file() && (m.permissions().mode() & 0o7777) == mode);
    if same {
        Ok(())
    } else {
        write_whole(path, bytes, mode)
    }
}

/// Writes `path` whole: a temporary file beside it, synced and renamed into place.
/// Any failure cleans up the temporary file before returning the error.
fn write_whole(path: &Path, bytes: &[u8], mode: u32) -> io::Result<()> {
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::new(ErrorKind::InvalidInput, "no file name"))?;
    let seq = NEXT_TMP_ID.fetch_add(1, Ordering::Relaxed);
    let tmp = path.with_file_name(format!(
        ".{}.tmp.{}.{seq}",
        name.to_string_lossy(),
        std::process::id()
    ));
    remove_if_present(&tmp)?;
    let written = (|| -> io::Result<()> {
        let mut file = fs::OpenOptions::new().write(true).create_new(true).open(&tmp)?;
        file.write_all(bytes)?;
        file.set_permissions(fs::Permissions::from_mode(mode))?;
        file.sync_all()?;
        fs::rename(&tmp, path)
    })();
    if written.is_err() {
        let _ = remove_if_present(&tmp);
    }
    written
}

pub(crate) fn remove_if_present(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

fn default_agent_exe() -> PathBuf {
    std::env::current_exe()
        .ok()
        .filter(|p| p.file_name().is_some_and(|name| name == AGENT_NAME))
        .unwrap_or_else(|| Path::new(SYSTEM_LAYER_DIR).join(AGENT_NAME))
}

fn at_path(link: &Path) -> AtOpener {
    match fs::symlink_metadata(link) {
        Err(e) if e.kind() == ErrorKind::NotFound => AtOpener::Nothing,
        Ok(meta) if meta.file_type().is_symlink() => {
            fs::read_link(link).map_or(AtOpener::Other, AtOpener::Link)
        }
        _ => AtOpener::Other,
    }
}

fn remove_dir_if_present(path: &Path) -> io::Result<()> {
    match fs::remove_dir_all(path) {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

#[cfg(test)]
#[path = "host_build_hook_tests.rs"]
mod tests;
