//! VMM spec and run-dir socket constants for the opt-in host build bridge (`vsock:7003`, ADR 0030).

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use anclav_domain::HostBuildMode;
use serde::{Deserialize, Serialize};

/// Host-side Unix socket in the machine's run directory bridged to `vsock:7003`
/// (`anclav_guest_protocol::HOST_BUILD_PORT`). Only bound when host builds are
/// explicitly enabled for the profile.
pub const HOST_BUILD_SOCKET: &str = "host-build.sock";

/// Plain filename (inside `<run_dir>`) pointing to the reverse-forwarded Unix socket
/// that `anclav-vmm` relays `vsock:7003` connections to on a remote KVM server (ADR 0038).
pub const HOST_BUILD_PATH_FILE: &str = "host-build.path";

/// The machine's last host build, in its run directory: what the settings show
/// as the live status. Written by `anclav-vmm`, read by the app.
pub const HOST_BUILD_LAST_FILE: &str = "host-build-last.json";
/// A record larger than this is not read.
const LAST_MAX_BYTES: u64 = 4 * 1024;

/// How the last host build ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HostBuildResult {
    Succeeded,
    Failed,
    /// Paused: the project's build scripts changed and wait for the person's «yes».
    NeedsApproval,
    /// Not started (unknown project, a rule refused it, the bridge was busy).
    Refused,
    /// Not started: the machine's image is too old for builds on this
    /// computer (its guest agent still asks in the older way) and needs updating.
    OlderImage,
}

/// The last host build of a machine: which project, when (Unix seconds), how it ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HostBuildLast {
    pub project: String,
    pub finished_at: u64,
    pub result: HostBuildResult,
}

/// Reads the last build's record from `run_dir`; `None` when there is none or it
/// is unreadable.
pub fn read_last_build(run_dir: &Path) -> Option<HostBuildLast> {
    let file = fs::File::open(run_dir.join(HOST_BUILD_LAST_FILE)).ok()?;
    let mut bytes = Vec::new();
    file.take(LAST_MAX_BYTES).read_to_end(&mut bytes).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// Replaces the last build's record in `run_dir` whole (owner-only file, renamed into place).
pub fn write_last_build(run_dir: &Path, last: &HostBuildLast) -> io::Result<()> {
    let bytes = serde_json::to_vec(last).map_err(io::Error::other)?;
    let tmp = run_dir.join(format!(".{HOST_BUILD_LAST_FILE}.tmp"));
    let _ = fs::remove_file(&tmp);
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)?;
    file.write_all(&bytes)?;
    file.sync_all()?;
    fs::rename(&tmp, run_dir.join(HOST_BUILD_LAST_FILE))
}

/// One runnable computer tool enabled for a profile (ADR 0038).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnabledToolSpec {
    pub id: String,
    pub name: String,
    pub program_path: PathBuf,
}

/// Lightweight remote KVM relay spec: guest connects over `vsock:7003`,
/// `anclav-vmm` relays each connection to the reverse-forwarded Unix socket
/// named in `<run_dir>/host-build.path` on the server (ADR 0038).
/// Contains ONLY plain tool names — never host paths or secrets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostBuildRelaySpec {
    #[serde(default)]
    pub enabled_tools: Vec<String>,
}

/// Opt-in configuration for computer tools and the sandboxed bridge (`vsock:7003`, ADR 0038).
///
/// OFF by default (`VmSpec::host_build == None`). When `enabled` is `true`,
/// `anclav-vmm` binds `run_dir/host-build.sock` (`0o600`), exposes `vsock:7003`,
/// gates runs through the unified permission model, and runs enabled tools
/// for projects listed in [`Self::projects`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostBuildSpec {
    #[serde(default)]
    pub enabled: bool,
    /// Host build execution mode (`Off`, `Restricted`, or `Full`).
    #[serde(default)]
    pub mode: HostBuildMode,
    pub profile_id: String,
    /// Runnable computer tools enabled for this profile (ADR 0038).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub enabled_tools: Vec<EnabledToolSpec>,
    /// Read-only library, SDK, and version-manager folders exposed inside the cage (ADR 0038).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub read_roots: Vec<PathBuf>,
    /// Path to `<ANCLAV_HOME>/permissions.json` (shared permission store, ADR 0038).
    #[serde(default)]
    pub permissions_path: PathBuf,
    /// Map of guest-visible project name (`~/work/<name>`) to its synced host path.
    /// Requests for projects not present here are strictly refused.
    #[serde(default)]
    pub projects: BTreeMap<String, PathBuf>,
    /// Path to `<ANCLAV_HOME>/host-build-trust.json` (read-only by the VMM).
    pub trust_store_path: PathBuf,
    /// Host `ANCLAV_HOME` directory (explicitly denied inside Seatbelt).
    pub anclav_home: PathBuf,
    /// Root directory under which ephemeral APFS copy-on-write build snapshots are created.
    pub scratch_root: PathBuf,
    /// Real host home directory (explicitly denied inside Seatbelt and redacted from logs).
    pub host_home: PathBuf,
    /// Real host username (redacted from all stdout/stderr returned to the guest).
    pub host_username: String,
    /// Real host computer name (redacted from all stdout/stderr returned to the guest).
    pub host_hostname: String,
    /// Optional additional read-only toolchain roots allowed inside Seatbelt.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra_readonly_roots: Vec<PathBuf>,
    /// Optional `DEVELOPER_DIR` override (read-only inside Seatbelt).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub developer_dir: Option<PathBuf>,
    /// Optional read-only `CARGO_HOME` (only `registry/`, `git/`, `bin/` are exposed).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cargo_home_readonly: Option<PathBuf>,
    /// Optional read-only `RUSTUP_HOME`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rustup_home_readonly: Option<PathBuf>,
    /// Optional scrubbed `PATH` a build's own programs search.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_search_path: Option<String>,
    /// More folders whose programs count as developer tools besides the developer
    /// directory, `xcrun` and rustup's (none unless the person configured one).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tool_dirs: Vec<PathBuf>,
}

impl HostBuildSpec {
    /// Returns the effective host build mode, treating legacy `enabled: true`
    /// without an explicit `mode` as [`HostBuildMode::Restricted`].
    pub const fn effective_mode(&self) -> HostBuildMode {
        match self.mode {
            HostBuildMode::Off if self.enabled => HostBuildMode::Restricted,
            other => other,
        }
    }
}

/// Removes `host-build.sock` from `run_dir` if present. Safe to call repeatedly.
pub fn cleanup_host_build(run_dir: &Path) {
    let _ = fs::remove_file(run_dir.join(HOST_BUILD_SOCKET));
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests fail by panicking")]
mod tests {
    use super::*;

    #[test]
    fn host_build_spec_round_trips_and_omits_empty_optional_fields() {
        let spec = HostBuildSpec {
            enabled: true,
            mode: HostBuildMode::Restricted,
            profile_id: "mac-dev".into(),
            enabled_tools: Vec::new(),
            read_roots: Vec::new(),
            permissions_path: PathBuf::from("/tmp/anclav/permissions.json"),
            projects: BTreeMap::from([("app".into(), PathBuf::from("/Users/dev/app"))]),
            trust_store_path: PathBuf::from("/tmp/anclav/host-build-trust.json"),
            anclav_home: PathBuf::from("/tmp/anclav"),
            scratch_root: PathBuf::from("/tmp/scratch"),
            host_home: PathBuf::from("/Users/dev"),
            host_username: "dev".into(),
            host_hostname: "macbook".into(),
            extra_readonly_roots: Vec::new(),
            developer_dir: None,
            cargo_home_readonly: None,
            rustup_home_readonly: None,
            tool_search_path: None,
            tool_dirs: Vec::new(),
        };
        let json = serde_json::to_string(&spec).unwrap();
        assert!(!json.contains("extra_readonly_roots"));
        assert!(!json.contains("developer_dir"));
        assert!(!json.contains("enabled_tools"));
        assert!(!json.contains("read_roots"));
        let decoded: HostBuildSpec = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, spec);
        assert_eq!(decoded.effective_mode(), HostBuildMode::Restricted);

        let with_tools = HostBuildSpec {
            enabled_tools: vec![EnabledToolSpec {
                id: "apple/xcodebuild".into(),
                name: "xcodebuild".into(),
                program_path: PathBuf::from("/usr/bin/xcodebuild"),
            }],
            read_roots: vec![PathBuf::from("/Applications/Xcode.app/Contents/Developer")],
            mode: HostBuildMode::Full,
            ..spec
        };
        let with_tools_json = serde_json::to_string(&with_tools).unwrap();
        assert_eq!(
            serde_json::from_str::<HostBuildSpec>(&with_tools_json).unwrap(),
            with_tools
        );
        assert_eq!(with_tools.effective_mode(), HostBuildMode::Full);
    }

    #[test]
    fn cleanup_host_build_removes_socket_and_is_idempotent() {
        let dir = tempfile::tempdir().unwrap();
        let sock = dir.path().join(HOST_BUILD_SOCKET);
        fs::write(&sock, b"").unwrap();
        cleanup_host_build(dir.path());
        assert!(!sock.exists());
        cleanup_host_build(dir.path());
    }

    #[test]
    fn the_last_build_record_round_trips_and_a_broken_one_reads_as_none() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(read_last_build(dir.path()), None);
        let last = HostBuildLast {
            project: "app".into(),
            finished_at: 1_765_000_000,
            result: HostBuildResult::NeedsApproval,
        };
        write_last_build(dir.path(), &last).unwrap();
        write_last_build(dir.path(), &last).unwrap();
        assert_eq!(read_last_build(dir.path()), Some(last));
        let text = fs::read_to_string(dir.path().join(HOST_BUILD_LAST_FILE)).unwrap();
        assert!(text.contains("\"needsApproval\""), "{text}");
        fs::write(dir.path().join(HOST_BUILD_LAST_FILE), b"{").unwrap();
        assert_eq!(read_last_build(dir.path()), None);
    }

    #[test]
    fn host_build_relay_spec_round_trips_and_defaults_enabled_tools() {
        let empty: HostBuildRelaySpec = serde_json::from_str("{}").unwrap();
        assert!(empty.enabled_tools.is_empty());
        let relay = HostBuildRelaySpec {
            enabled_tools: vec!["cargo".into(), "xcodebuild".into()],
        };
        let json = serde_json::to_string(&relay).unwrap();
        assert_eq!(serde_json::from_str::<HostBuildRelaySpec>(&json).unwrap(), relay);
    }
}
