//! VMM spec and run-dir socket constants for the opt-in host build bridge (`vsock:7003`, ADR 0030).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anclav_domain::HostBuildMode;
use serde::{Deserialize, Serialize};

/// Host-side Unix socket in the machine's run directory bridged to `vsock:7003`
/// (`anclav_guest_protocol::HOST_BUILD_PORT`). Only bound when host builds are
/// explicitly enabled for the profile.
pub const HOST_BUILD_SOCKET: &str = "host-build.sock";

/// Opt-in configuration for the sandboxed macOS host build bridge (`vsock:7003`).
///
/// OFF by default (`VmSpec::host_build == None`). When `enabled` is `true`,
/// `anclav-vmm` binds `run_dir/host-build.sock` (`0o600`), exposes `vsock:7003`,
/// and executes allowlisted build tools for projects listed in [`Self::projects`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostBuildSpec {
    #[serde(default)]
    pub enabled: bool,
    /// Host build execution mode (`Off`, `Restricted`, or `Full`).
    #[serde(default)]
    pub mode: HostBuildMode,
    pub profile_id: String,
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
    /// Optional scrubbed `PATH` searched for allowlisted build tools.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_search_path: Option<String>,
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
    let _ = std::fs::remove_file(run_dir.join(HOST_BUILD_SOCKET));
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
        };
        let json = serde_json::to_string(&spec).unwrap();
        assert!(!json.contains("extra_readonly_roots"));
        assert!(!json.contains("developer_dir"));
        let decoded: HostBuildSpec = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, spec);
        assert_eq!(decoded.effective_mode(), HostBuildMode::Restricted);

        let full = HostBuildSpec {
            mode: HostBuildMode::Full,
            ..spec
        };
        assert_eq!(full.effective_mode(), HostBuildMode::Full);
    }

    #[test]
    fn cleanup_host_build_removes_socket_and_is_idempotent() {
        let dir = tempfile::tempdir().unwrap();
        let sock = dir.path().join(HOST_BUILD_SOCKET);
        std::fs::write(&sock, b"").unwrap();
        cleanup_host_build(dir.path());
        assert!(!sock.exists());
        cleanup_host_build(dir.path());
    }
}
