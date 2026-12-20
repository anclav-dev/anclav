//! High-level WSL2 engine lifecycle manager (`inspect`, `ensure_imported`, `start`).

use std::io::{self, Read};
use std::path::Path;
use std::time::Duration;

use anclav_win_bridge::{HelloReq, PROTOCOL_VERSION, VaultKeyMaterial};
use sha2::Digest as _;
use thiserror::Error;

use crate::diag::{
    WslReadiness, evaluate_readiness, is_hypervisor_probe_error, is_wsl_version_outdated,
    parse_probe_output, parse_wsl_list_quiet, reboot_reason,
};
pub use crate::diag::HostContext;
use crate::wsl::{
    DaemonProcess, InvalidDistroName, WslCommandSpec, WslLaunchError,
    daemon_stdio_spec_with_env, import_engine_spec, list_distros_spec, probe_spec,
    repair_kvm_permissions_spec, spawn_daemon_bridge, stamp_bundle_sha256_spec,
    sync_engine_binaries_spec, wsl_status_spec,
};

#[path = "lifecycle_proc.rs"]
mod proc;

#[cfg(test)]
use proc::{DEFAULT_WSL_TIMEOUT, IMPORT_WSL_TIMEOUT, PROBE_WSL_TIMEOUT, SYNC_WSL_TIMEOUT};
pub(crate) use proc::{command_timeout, run_command_with_timeout};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandOutput {
    pub success: bool,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

/// Abstraction over running one-shot `wsl.exe` commands, enabling deterministic unit tests.
pub trait WslCommandRunner: Send + Sync {
    fn run(&self, spec: &WslCommandSpec) -> io::Result<CommandOutput>;
}

/// Real OS runner that executes [`WslCommandSpec`] synchronously with bounded
/// timeouts and without flashing a console window.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemWslRunner;

impl WslCommandRunner for SystemWslRunner {
    fn run(&self, spec: &WslCommandSpec) -> io::Result<CommandOutput> {
        let mut cmd = spec.to_std_command_hidden();
        run_command_with_timeout(&mut cmd, spec.stdin.as_deref(), command_timeout(spec))
    }
}

#[derive(Debug, Error)]
pub enum LifecycleError {
    #[error("invalid distro name")]
    InvalidDistro(#[from] InvalidDistroName),
    #[error("wsl command failed: {0}")]
    Command(String),
    #[error("i/o error: {0}")]
    Io(#[from] io::Error),
    #[error("daemon launch failed: {0}")]
    Launch(#[from] WslLaunchError),
}

struct RebootSignal;

/// Decodes and combines `wsl.exe` failure diagnostics from both `stderr` and `stdout`
/// (Windows `wsl.exe` often writes HCS/Hypervisor/import errors to `stdout` with empty `stderr`).
fn decode_wsl_error(stdout: &[u8], stderr: &[u8]) -> String {
    let err = crate::diag::decode_wsl_output(stderr);
    let out = crate::diag::decode_wsl_output(stdout);
    match (err.trim(), out.trim()) {
        ("", o) => o.to_owned(),
        (e, "") => e.to_owned(),
        (e, o) => format!("{e}\n{o}"),
    }
}

/// Computes the streaming lowercase `SHA-256` hex digest of `path` using a 64 KiB buffer,
/// rejecting symlinks and unsafe reparse points before opening the file.
pub fn file_sha256_hex(path: &Path) -> io::Result<String> {
    crate::vault_key::check_path_and_ancestors_safe(path)?;
    let mut file = std::fs::File::open(path)?;
    let mut hasher = sha2::Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        match file.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => hasher.update(&buf[..n]),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(hex::encode(hasher.finalize()))
}

/// Returns `true` when the probed `anclav-engine` distro is usable (`Ready` or
/// `RemoteOnly`) and its installed `.bundle_sha256` marker differs from `expected_sha256`.
#[must_use]
pub fn probe_needs_bundle_sync(readiness: &WslReadiness, expected_sha256: &str) -> bool {
    match readiness {
        WslReadiness::Ready { probe, .. } | WslReadiness::RemoteOnly { probe, .. } => {
            probe.bundle_sha256.as_deref() != Some(expected_sha256)
        }
        _ => false,
    }
}

/// Orchestrates installation, diagnostics, and daemon launch for `anclav-engine`.
#[derive(Debug)]
pub struct EngineManager<R: WslCommandRunner> {
    distro: String,
    runner: R,
}

impl<R: WslCommandRunner> EngineManager<R> {
    pub fn new(distro: impl Into<String>, runner: R) -> Result<Self, InvalidDistroName> {
        let distro = distro.into();
        crate::wsl::validate_distro_name(&distro)?;
        Ok(Self { distro, runner })
    }

    pub fn distro(&self) -> &str {
        &self.distro
    }

    /// Checks whether WSL2 itself is installed (distinguishing fresh `wsl --install
    /// --no-distribution` with 0 distros from a missing WSL installation).
    fn is_wsl_installed(&self) -> Result<bool, LifecycleError> {
        match self.runner.run(&wsl_status_spec()) {
            Ok(out) => Ok(out.success),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e.into()),
        }
    }

    /// Lists registered WSL distros; returns an empty vec when WSL is installed with 0 distros.
    fn list_distros(&self) -> Result<Vec<String>, LifecycleError> {
        let out = self.runner.run(&list_distros_spec())?;
        if !out.success {
            // `wsl --list --quiet` exits non-zero on a fresh WSL2 install with zero distros.
            return Ok(Vec::new());
        }
        Ok(parse_wsl_list_quiet(&out.stdout))
    }

    /// Probes WSL2 availability, host hypervisor/version prerequisites, distro registration,
    /// `.wslconfig`, and `/dev/kvm`.
    pub fn inspect(&self, host: &HostContext) -> Result<WslReadiness, LifecycleError> {
        let nested_disabled = host
            .wslconfig_path
            .as_deref()
            .is_some_and(crate::diag_parse::read_wslconfig_nested_disabled);
        let summary = Some(host.to_summary(nested_disabled));

        if !self.is_wsl_installed()? {
            if host.hypervisor_present == Some(false)
                && host.virtual_machine_platform_enabled == Some(true)
            {
                return Ok(WslReadiness::RebootRequired {
                    reason: reboot_reason(host),
                    host: summary,
                });
            }
            return Ok(WslReadiness::WslNotInstalled { host: summary });
        }

        if host.hypervisor_present == Some(false) {
            return Ok(WslReadiness::RebootRequired {
                reason: reboot_reason(host),
                host: summary,
            });
        }

        if let Some(ver) = host.wsl_version.as_deref()
            && is_wsl_version_outdated(ver)
        {
            let current_version = (!ver.eq_ignore_ascii_case("legacy")).then(|| ver.to_owned());
            return Ok(WslReadiness::WslUpdateRequired {
                current_version,
                host: summary,
            });
        }

        let distros = self.list_distros()?;
        if !distros.iter().any(|d| d == &self.distro) {
            return Ok(WslReadiness::EngineNotImported { host: summary });
        }

        let mut probe = match self.run_probe_once()? {
            Ok(p) => p,
            Err(RebootSignal) => {
                return Ok(WslReadiness::RebootRequired {
                    reason: reboot_reason(host),
                    host: summary,
                });
            }
        };
        let kvm_eligible = host.windows_build >= crate::WIN11_MIN_BUILD
            && !nested_disabled
            && (host.host_arch.eq_ignore_ascii_case("amd64")
                || host.host_arch.eq_ignore_ascii_case("x86_64"));
        if probe.kvm == crate::diag::KvmStatus::PermissionDenied && kvm_eligible {
            let _ = self.runner.run(&repair_kvm_permissions_spec(&self.distro)?);
            if let Ok(Ok(retried)) = self.run_probe_once() {
                probe = retried;
            }
        } else if probe.kvm != crate::diag::KvmStatus::ReadWrite && kvm_eligible {
            std::thread::sleep(Duration::from_millis(400));
            if let Ok(Ok(retried)) = self.run_probe_once() {
                probe = retried;
            }
        }
        Ok(evaluate_readiness(host, nested_disabled, probe))
    }

    fn run_probe_once(&self) -> Result<Result<crate::diag::EngineProbe, RebootSignal>, LifecycleError> {
        let probe_out = self.runner.run(&probe_spec(&self.distro)?)?;
        if !probe_out.success {
            let msg = decode_wsl_error(&probe_out.stdout, &probe_out.stderr);
            if is_hypervisor_probe_error(&msg) {
                return Ok(Err(RebootSignal));
            }
            return Err(LifecycleError::Command(format!("engine probe failed: {msg}")));
        }
        Ok(Ok(parse_probe_output(&String::from_utf8_lossy(&probe_out.stdout))))
    }

    /// Imports `rootfs_tar` into `install_dir` if the engine distro is not yet registered.
    /// Returns `Ok(true)` if an import was performed, `Ok(false)` if already present.
    pub fn ensure_imported(
        &self,
        install_dir: &Path,
        rootfs_tar: &Path,
    ) -> Result<bool, LifecycleError> {
        if !self.is_wsl_installed()? {
            return Err(LifecycleError::Command("WSL2 is not installed".into()));
        }
        let distros = self.list_distros()?;
        if distros.iter().any(|d| d == &self.distro) {
            return Ok(false);
        }

        crate::vault_key::check_path_and_ancestors_safe(install_dir)?;
        crate::vault_key::check_path_and_ancestors_safe(rootfs_tar)?;
        std::fs::create_dir_all(install_dir)?;
        crate::vault_key::check_path_and_ancestors_safe(install_dir)?;
        let spec = import_engine_spec(&self.distro, install_dir, rootfs_tar)?;
        self.run_checked(&spec, "wsl --import")?;
        Ok(true)
    }

    fn run_checked(&self, spec: &WslCommandSpec, label: &str) -> Result<(), LifecycleError> {
        let out = self.runner.run(spec)?;
        if !out.success {
            let msg = decode_wsl_error(&out.stdout, &out.stderr);
            return Err(LifecycleError::Command(format!("{label} failed: {msg}")));
        }
        Ok(())
    }

    /// Atomically syncs `/usr/lib/anclav/*` inside the existing `anclav-engine` distro
    /// from `rootfs_tar` and records `expected_sha256` without touching `/home/anclav`.
    pub fn sync_engine_binaries(
        &self,
        rootfs_tar: &Path,
        expected_sha256: &str,
    ) -> Result<(), LifecycleError> {
        crate::vault_key::check_path_and_ancestors_safe(rootfs_tar)?;
        let wsl_tar = crate::paths::windows_to_wsl(&rootfs_tar.to_string_lossy())
            .map_err(|err| LifecycleError::Command(format!("invalid tarball path: {err}")))?;
        let spec = sync_engine_binaries_spec(&self.distro, &wsl_tar, expected_sha256)?;
        self.run_checked(&spec, "engine binary sync")
    }

    /// Atomically stamps `/usr/lib/anclav/.bundle_sha256` inside `anclav-engine`
    /// without re-extracting the tarball (used immediately after a fresh `wsl --import`).
    pub fn stamp_bundle_sha256(&self, bundle_sha256: &str) -> Result<(), LifecycleError> {
        let spec = stamp_bundle_sha256_spec(&self.distro, bundle_sha256)?;
        self.run_checked(&spec, "engine bundle stamp")
    }

    /// Launches `anclav-daemon --stdio` inside `anclav-engine` and completes the handshake.
    pub async fn start_daemon(
        &self,
        host_version: impl Into<String>,
        vault_key: Option<VaultKeyMaterial>,
    ) -> Result<DaemonProcess, LifecycleError> {
        self.start_daemon_with_env(host_version, vault_key, &[]).await
    }

    /// Launches `anclav-daemon --stdio` inside `anclav-engine` with validated
    /// `/usr/bin/env` variables (never `WSLENV`) and completes the handshake.
    pub async fn start_daemon_with_env(
        &self,
        host_version: impl Into<String>,
        vault_key: Option<VaultKeyMaterial>,
        extra_env: &[(&str, &str)],
    ) -> Result<DaemonProcess, LifecycleError> {
        let spec = daemon_stdio_spec_with_env(&self.distro, extra_env)?;
        let hello = HelloReq {
            protocol: PROTOCOL_VERSION,
            host_version: host_version.into(),
            vault_key,
        };
        Ok(spawn_daemon_bridge(&spec, hello).await?)
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
#[path = "lifecycle_tests.rs"]
mod tests;
