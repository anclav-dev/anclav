//! Computer tools bridge client, shims, and launchers for `DirectHost` VPS
//! profiles (ADR 0038).
//!
//! Talks the exact same length-prefixed JSON wire protocol
//! (`anclav-guest-protocol::host_build`) over the reverse-forwarded Unix socket
//! recorded in `<run_dir>/host-build.path` as KVM VMs speak over `vsock:7003`.

#[path = "direct_tools_cli.rs"]
mod cli;
#[path = "direct_tools_sync.rs"]
mod sync;

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{ErrorKind, Read};
use std::os::unix::fs::FileTypeExt;
use std::os::unix::net::UnixStream;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use anclav_guest_protocol::host_build::{
    HostBuildFrameError, HostBuildWireRequest, HostBuildWireResponse, MAX_REQUEST_BYTES, MAX_RESPONSE_BYTES,
    read_frame, write_frame,
};
use rustix::fs::{Mode, OFlags, open};

#[cfg(test)]
pub use cli::{CliAction, parse_cli_args, run_host_build_cli_with};
pub use cli::{infer_project_and_cwd, run_host_build_cli, validate_project_arg};
#[cfg(test)]
pub use sync::sync_direct_tools;
pub use sync::{DirectToolsGuard, apply_direct_tools, apply_enabled_specs, cleanup_direct_tools};
pub(crate) use sync::{remove_if_present, write_if_changed};

/// Active reverse-forwarded host-build Unix socket path (updated atomically by host).
pub const HOST_BUILD_PATH_FILE: &str = "host-build.path";
/// Live JSON list of enabled computer tool names read by `host-tools-mcp`.
pub const COMPUTER_TOOLS_FILE: &str = "computer-tools.json";
/// Per-user launchers directory appended to the end of `PATH` in `env-<id>.sh`.
pub const HOST_TOOLS_BIN_REL: &str = ".local/share/dev-tools/bin";
/// Legacy launchers directory cleaned up during sync and teardown.
pub(super) const LEGACY_HOST_TOOLS_BIN_REL: &str = ".local/share/anclav/host-tools/bin";
/// Per-user binary directory holding tagged `host-build` and `host-tools-mcp` shims.
pub const LOCAL_BIN_REL: &str = ".local/bin";
/// Forwarder CLI binary name under `~/.local/bin`.
pub const HOST_BUILD_BIN_NAME: &str = "host-build";
/// Stdio MCP server binary name under `~/.local/bin`.
pub const HOST_TOOLS_MCP_BIN_NAME: &str = "host-tools-mcp";

/// Neutral message returned when the computer tools bridge is unavailable.
pub(crate) const BRIDGE_DISABLED_MSG: &str = "computer tools bridge is not enabled for this machine";

const CLIENT_WRITE_TIMEOUT: Duration = Duration::from_secs(30);
const CLIENT_READ_TIMEOUT: Duration = Duration::from_secs(33 * 60);
const PATH_FILE_MAX_BYTES: u64 = 4096;
const TOOLS_STATE_MAX_BYTES: u64 = 64 * 1024;

/// Filters, deduplicates, and sorts `tools` to valid plain program names only.
pub fn validated_tools(tools: &[String]) -> Vec<String> {
    let set: BTreeSet<&str> = tools
        .iter()
        .map(String::as_str)
        .filter(|name| anclav_guest_protocol::is_program_name(name))
        .collect();
    set.into_iter().map(str::to_owned).collect()
}

/// Reads the live enabled tool list from `<run_dir>/computer-tools.json`,
/// returning an empty list when missing, unreadable, or malformed.
pub fn read_enabled_tools(path: &Path) -> Vec<String> {
    let Ok(Some(bytes)) = read_regular_bounded(path, TOOLS_STATE_MAX_BYTES) else {
        return Vec::new();
    };
    let Ok(list) = serde_json::from_slice::<Vec<String>>(&bytes) else {
        return Vec::new();
    };
    validated_tools(&list)
}

/// Returns `true` when the reverse-forwarded computer-tools bridge socket path
/// file is present and valid inside `run_dir` (bridge enabled on host).
pub fn is_bridge_enabled(run_dir: &Path) -> bool {
    resolve_bridge_socket(run_dir).is_ok()
}

/// Safely resolves the active reverse-forwarded bridge socket from
/// `<run_dir>/host-build.path`, validating that it is a single-level entry
/// directly inside `run_dir` with no `..` traversal or symlink escape.
pub fn resolve_bridge_socket(run_dir: &Path) -> Result<PathBuf, String> {
    let path_file = run_dir.join(HOST_BUILD_PATH_FILE);
    let raw_bytes = match read_regular_bounded(&path_file, PATH_FILE_MAX_BYTES) {
        Ok(Some(bytes)) => bytes,
        Ok(None) => return Err(BRIDGE_DISABLED_MSG.to_owned()),
        Err(msg) => return Err(format!("invalid {HOST_BUILD_PATH_FILE}: {msg}")),
    };
    let raw =
        std::str::from_utf8(&raw_bytes).map_err(|_| format!("invalid {HOST_BUILD_PATH_FILE}: not UTF-8"))?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(BRIDGE_DISABLED_MSG.to_owned());
    }
    if trimmed.contains(['\0', '\n', '\r']) {
        return Err(format!(
            "invalid {HOST_BUILD_PATH_FILE}: control character in path"
        ));
    }

    let candidate = Path::new(trimmed);
    if candidate.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(format!(
            "invalid {HOST_BUILD_PATH_FILE}: parent traversal is forbidden"
        ));
    }

    let canon_run = fs::canonicalize(run_dir).map_err(|_| BRIDGE_DISABLED_MSG.to_owned())?;
    let resolved = if candidate.is_relative() {
        let mut comps = candidate.components();
        match (comps.next(), comps.next()) {
            (Some(Component::Normal(name)), None) => canon_run.join(name),
            _ => {
                return Err(format!(
                    "invalid {HOST_BUILD_PATH_FILE}: socket must be a single filename in run dir"
                ));
            }
        }
    } else {
        let Some(parent) = candidate.parent() else {
            return Err(format!(
                "invalid {HOST_BUILD_PATH_FILE}: missing parent directory"
            ));
        };
        let Some(file_name) = candidate.file_name() else {
            return Err(format!("invalid {HOST_BUILD_PATH_FILE}: missing socket filename"));
        };
        let parent_ok = (parent == run_dir || parent == canon_run.as_path())
            && fs::canonicalize(parent).ok().as_deref() == Some(canon_run.as_path());
        if !parent_ok {
            return Err(format!(
                "invalid {HOST_BUILD_PATH_FILE}: socket path must stay inside run directory"
            ));
        }
        canon_run.join(file_name)
    };

    if let Ok(meta) = fs::symlink_metadata(&resolved) {
        if meta.file_type().is_symlink() {
            return Err(format!(
                "invalid {HOST_BUILD_PATH_FILE}: bridge socket must not be a symlink"
            ));
        }
        if !meta.file_type().is_socket() {
            return Err(format!(
                "invalid {HOST_BUILD_PATH_FILE}: bridge path is not a Unix socket"
            ));
        }
    }
    Ok(resolved)
}

/// Sends one `HostBuildWireRequest` to the resolved bridge socket and returns
/// the `HostBuildWireResponse`.
pub fn exchange(run_dir: &Path, req: &HostBuildWireRequest) -> Result<HostBuildWireResponse, String> {
    let sock = resolve_bridge_socket(run_dir)?;
    let mut stream =
        UnixStream::connect(&sock).map_err(|e| wire_error_message(&HostBuildFrameError::Io(e)).to_owned())?;
    stream
        .set_write_timeout(Some(CLIENT_WRITE_TIMEOUT))
        .map_err(|e| wire_error_message(&HostBuildFrameError::Io(e)).to_owned())?;
    stream
        .set_read_timeout(Some(CLIENT_READ_TIMEOUT))
        .map_err(|e| wire_error_message(&HostBuildFrameError::Io(e)).to_owned())?;
    write_frame(&mut stream, req, MAX_REQUEST_BYTES).map_err(|e| wire_error_message(&e).to_owned())?;
    read_frame(&mut stream, MAX_RESPONSE_BYTES).map_err(|e| wire_error_message(&e).to_owned())
}

pub(super) fn read_regular_bounded(path: &Path, max_bytes: u64) -> Result<Option<Vec<u8>>, String> {
    let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
    let fd = match open(path, flags, Mode::empty()) {
        Ok(fd) => fd,
        Err(rustix::io::Errno::NOENT) => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    let file = File::from(fd);
    let meta = file.metadata().map_err(|e| e.to_string())?;
    if !meta.is_file() {
        return Err("not a regular file".to_owned());
    }
    if meta.len() > max_bytes {
        return Err("exceeds size limit".to_owned());
    }
    let mut buf = Vec::new();
    file.take(max_bytes + 1)
        .read_to_end(&mut buf)
        .map_err(|e| e.to_string())?;
    if buf.len() as u64 > max_bytes {
        return Err("exceeds size limit".to_owned());
    }
    Ok(Some(buf))
}

fn wire_error_message(err: &HostBuildFrameError) -> &'static str {
    match err {
        HostBuildFrameError::Closed => "connection to computer tools bridge closed unexpectedly",
        HostBuildFrameError::EmptyFrame => "received empty response from computer tools bridge",
        HostBuildFrameError::TooLarge { .. } => "computer tools message exceeded protocol size limit",
        HostBuildFrameError::Io(io_err)
            if matches!(
                io_err.kind(),
                ErrorKind::ConnectionRefused
                    | ErrorKind::ConnectionReset
                    | ErrorKind::BrokenPipe
                    | ErrorKind::NotFound
            ) =>
        {
            BRIDGE_DISABLED_MSG
        }
        HostBuildFrameError::Io(_) => "failed to communicate with computer tools bridge",
        HostBuildFrameError::Json(_) => "received malformed response from computer tools bridge",
    }
}

#[cfg(test)]
#[path = "direct_tools_tests.rs"]
mod tests;
