//! Shims, launchers, `computer-tools.json`, and lifecycle cleanup for
//! `DirectHost` VPS computer tools (ADR 0038).

use std::collections::BTreeSet;
use std::fs;
use std::io::{self, ErrorKind, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use anclav_domain::shell_quote_single;
use anclav_vmm_protocol::EnabledToolSpec;

use super::{
    COMPUTER_TOOLS_FILE, HOST_BUILD_BIN_NAME, HOST_BUILD_PATH_FILE, HOST_TOOLS_BIN_REL,
    HOST_TOOLS_MCP_BIN_NAME, LEGACY_HOST_TOOLS_BIN_REL, LOCAL_BIN_REL, read_regular_bounded, validated_tools,
};

pub(super) const HOST_BUILD_MARKER: &str = "# anclav-direct-host-build";
pub(super) const HOST_TOOLS_MCP_MARKER: &str = "# anclav-direct-host-tools-mcp";
const SHIM_MAX_BYTES: u64 = 8 * 1024;
const EXEC_MODE: u32 = 0o755;
const PRIVATE_FILE: u32 = 0o600;

static NEXT_TMP_ID: AtomicU64 = AtomicU64::new(0);

/// RAII cleanup guard for `direct_daemon::run` so tool shims, launchers, and MCP
/// registrations are removed cleanly on both normal shutdown and early exit.
#[derive(Debug)]
pub struct DirectToolsGuard {
    home: PathBuf,
    run_dir: PathBuf,
}

impl DirectToolsGuard {
    pub const fn new(home: PathBuf, run_dir: PathBuf) -> Self {
        Self { home, run_dir }
    }
}

impl Drop for DirectToolsGuard {
    fn drop(&mut self) {
        shutdown_direct_tools(&self.home, &self.run_dir);
    }
}

/// Syncs `<run_dir>/computer-tools.json`, tagged `~/.local/bin/{host-build,host-tools-mcp}`
/// shims, and `~/.local/share/dev-tools/bin/<tool>` launchers.
/// When `bridge_enabled` is true with 0 individual tools, per-tool launchers are
/// removed while `host-tools-mcp` and `host-build` stay active for `request_computer_tool`.
pub fn sync_direct_tools(
    home: &Path,
    run_dir: &Path,
    self_exe: &Path,
    tools: &[String],
    bridge_enabled: bool,
) -> Result<(), String> {
    cleanup_legacy_launchers(home);
    let valid = validated_tools(tools);
    if fs::symlink_metadata(run_dir).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err("refusing symlinked run directory".to_owned());
    }
    fs::create_dir_all(run_dir).map_err(|e| format!("create run dir: {e}"))?;

    let mut state_bytes = serde_json::to_vec(&valid).map_err(|e| format!("encode tools list: {e}"))?;
    state_bytes.push(b'\n');
    write_if_changed(&run_dir.join(COMPUTER_TOOLS_FILE), &state_bytes, PRIVATE_FILE)
        .map_err(|e| format!("write {COMPUTER_TOOLS_FILE}: {e}"))?;

    let local_bin = home.join(LOCAL_BIN_REL);
    let launchers_dir = home.join(HOST_TOOLS_BIN_REL);
    if !bridge_enabled && valid.is_empty() {
        remove_dir_if_present(&launchers_dir).map_err(|e| format!("remove launchers dir: {e}"))?;
        remove_tagged_shim(&local_bin.join(HOST_BUILD_BIN_NAME), HOST_BUILD_MARKER);
        remove_tagged_shim(&local_bin.join(HOST_TOOLS_MCP_BIN_NAME), HOST_TOOLS_MCP_MARKER);
        return Ok(());
    }

    fs::create_dir_all(&local_bin).map_err(|e| format!("create {LOCAL_BIN_REL}: {e}"))?;
    let exe_q = shell_quote_single(&self_exe.to_string_lossy()).map_err(|e| e.to_string())?;
    let run_q = shell_quote_single(&run_dir.to_string_lossy()).map_err(|e| e.to_string())?;
    let cli_shim = format!("#!/bin/sh\n{HOST_BUILD_MARKER}\nexec {exe_q} host-build --run {run_q} \"$@\"\n");
    let mcp_shim = format!("#!/bin/sh\n{HOST_TOOLS_MCP_MARKER}\nexec {exe_q} host-tools-mcp --run {run_q}\n");
    write_tagged_shim(
        &local_bin.join(HOST_BUILD_BIN_NAME),
        HOST_BUILD_MARKER,
        cli_shim.as_bytes(),
    )?;
    write_tagged_shim(
        &local_bin.join(HOST_TOOLS_MCP_BIN_NAME),
        HOST_TOOLS_MCP_MARKER,
        mcp_shim.as_bytes(),
    )?;
    if valid.is_empty() {
        remove_dir_if_present(&launchers_dir).map_err(|e| format!("remove launchers dir: {e}"))
    } else {
        sync_launchers(&launchers_dir, &valid)
    }
}

/// Removes launchers, tagged shims, `<run_dir>/computer-tools.json`, and
/// `<run_dir>/host-build.path`. Never removes untagged user binaries.
pub fn cleanup_direct_tools(home: &Path, run_dir: &Path) {
    cleanup_legacy_launchers(home);
    let launchers = home.join(HOST_TOOLS_BIN_REL);
    let _ = remove_dir_if_present(&launchers);
    if let Some(parent) = launchers.parent() {
        let _ = fs::remove_dir(parent);
    }
    let local_bin = home.join(LOCAL_BIN_REL);
    remove_tagged_shim(&local_bin.join(HOST_BUILD_BIN_NAME), HOST_BUILD_MARKER);
    remove_tagged_shim(&local_bin.join(HOST_TOOLS_MCP_BIN_NAME), HOST_TOOLS_MCP_MARKER);
    let _ = remove_if_present(&run_dir.join(COMPUTER_TOOLS_FILE));
    let _ = remove_if_present(&run_dir.join(HOST_BUILD_PATH_FILE));
}

fn cleanup_legacy_launchers(home: &Path) {
    let legacy = home.join(LEGACY_HOST_TOOLS_BIN_REL);
    let _ = remove_dir_if_present(&legacy);
    if let Some(parent) = legacy.parent() {
        let _ = fs::remove_dir(parent);
        if let Some(grandparent) = parent.parent() {
            let _ = fs::remove_dir(grandparent);
        }
    }
}

/// Applies enabled tool names to shims, launchers, `computer-tools.json`, and
/// harness MCP configs, returning the validated sorted list.
pub fn apply_direct_tools(
    home: &Path,
    run_dir: &Path,
    tools: &[String],
    bridge_enabled: bool,
) -> Vec<String> {
    let valid = validated_tools(tools);
    let keep_bridge = bridge_enabled || !valid.is_empty();
    let self_exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("anclav-remote"));
    if let Err(err) = sync_direct_tools(home, run_dir, &self_exe, &valid, keep_bridge) {
        eprintln!("anclav-remote: sync computer tools: {err}");
    }
    if let Err(err) = crate::direct_mcp_wiring::sync_direct_mcp_wiring(home, keep_bridge) {
        eprintln!("anclav-remote: sync computer tools MCP wiring: {err}");
    }
    valid
}

/// Convenience wrapper for `ControlRequest::ComputerTools`.
pub fn apply_enabled_specs(
    home: &Path,
    run_dir: &Path,
    specs: &[EnabledToolSpec],
    bridge_enabled: bool,
) -> Vec<String> {
    let names: Vec<String> = specs.iter().map(|s| s.name.clone()).collect();
    apply_direct_tools(home, run_dir, &names, bridge_enabled)
}

/// Cleans up all computer-tools artifacts and harness MCP registrations.
pub fn shutdown_direct_tools(home: &Path, run_dir: &Path) {
    cleanup_direct_tools(home, run_dir);
    crate::direct_mcp_wiring::remove_direct_mcp_wiring(home);
}

fn sync_launchers(dir: &Path, valid: &[String]) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("create launchers dir: {e}"))?;
    fs::set_permissions(dir, fs::Permissions::from_mode(EXEC_MODE))
        .map_err(|e| format!("chmod launchers dir: {e}"))?;
    let wanted: BTreeSet<&str> = valid.iter().map(String::as_str).collect();
    for entry in fs::read_dir(dir).map_err(|e| format!("read launchers dir: {e}"))? {
        let entry = entry.map_err(|e| format!("read launcher entry: {e}"))?;
        let keep = entry
            .file_name()
            .to_str()
            .is_some_and(|name| wanted.contains(name));
        if !keep {
            let path = entry.path();
            if entry
                .file_type()
                .map_err(|e| format!("stat launcher: {e}"))?
                .is_dir()
            {
                remove_dir_if_present(&path).map_err(|e| format!("remove stale launcher dir: {e}"))?;
            } else {
                remove_if_present(&path).map_err(|e| format!("remove stale launcher: {e}"))?;
            }
        }
    }
    for name in valid {
        let path = dir.join(name);
        if let Ok(meta) = fs::symlink_metadata(&path) {
            if meta.is_dir() {
                remove_dir_if_present(&path).map_err(|e| format!("replace launcher dir: {e}"))?;
            } else if meta.file_type().is_symlink() {
                remove_if_present(&path).map_err(|e| format!("replace launcher symlink: {e}"))?;
            }
        }
        let script =
            format!("#!/bin/sh\nexec \"$HOME/{LOCAL_BIN_REL}/{HOST_BUILD_BIN_NAME}\" -- '{name}' \"$@\"\n");
        write_if_changed(&path, script.as_bytes(), EXEC_MODE)
            .map_err(|e| format!("write launcher {name}: {e}"))?;
    }
    Ok(())
}

fn write_tagged_shim(path: &Path, marker: &str, body: &[u8]) -> Result<(), String> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Ok(_) if is_tagged_shim(path, marker) => {}
        Ok(_) => {
            eprintln!(
                "anclav-remote: refusing to overwrite untagged file at {}",
                path.display()
            );
            return Ok(());
        }
        Err(e) => return Err(format!("stat {}: {e}", path.display())),
    }
    write_if_changed(path, body, EXEC_MODE).map_err(|e| format!("write {}: {e}", path.display()))
}

fn remove_tagged_shim(path: &Path, marker: &str) {
    if is_tagged_shim(path, marker) {
        let _ = remove_if_present(path);
    }
}

fn is_tagged_shim(path: &Path, marker: &str) -> bool {
    let Ok(Some(bytes)) = read_regular_bounded(path, SHIM_MAX_BYTES) else {
        return false;
    };
    std::str::from_utf8(&bytes).is_ok_and(|text| text.lines().any(|line| line.trim() == marker))
}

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
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(mode)
            .open(&tmp)?;
        file.set_permissions(fs::Permissions::from_mode(mode))?;
        file.write_all(bytes)?;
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

fn remove_dir_if_present(path: &Path) -> io::Result<()> {
    match fs::remove_dir_all(path) {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}
