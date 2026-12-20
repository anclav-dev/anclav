//! Windows host adapter for the private WSL2 `anclav-engine` distribution.
//!
//! Pure logic (path mapping, `.wslconfig` and `wsl.exe` output parsing, KVM
//! readiness diagnostics, command construction, 9p watcher, sealed master-key
//! storage, desktop shell helpers, and loopback VNC/port bridges) compiles and
//! is tested on all platforms; process flags such as `CREATE_NO_WINDOW` activate
//! on Windows.

pub mod diag;
pub mod diag_parse;
pub mod diag_summary;
pub mod lifecycle;
pub mod paths;
pub mod shell;
pub mod tcp_forward;
pub mod vault_key;
pub mod watcher;
pub mod ws_bridge;
mod ws_frame;
pub mod wsl;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_extra;

pub use diag::{
    CimProbeOutput, CpuVirt, EngineProbe, HostContext, HostSummary, KvmStatus,
    KvmUnavailableReason, WslReadiness, evaluate_readiness, is_hypervisor_probe_error,
    is_wsl_version_outdated, normalize_cpu_vendor, parse_cim_probe_json, parse_probe_output,
    parse_wsl_list_quiet, parse_wsl_version, parse_wsl_version_output,
    parse_wslconfig_nested_disabled, reboot_reason,
};
pub use diag_parse::read_wslconfig_nested_disabled;
pub use diag_summary::{CheckItem, CheckStatus, WinDiagnosticSummary};
pub use lifecycle::{
    CommandOutput, EngineManager, LifecycleError, SystemWslRunner, WslCommandRunner,
    file_sha256_hex, probe_needs_bundle_sync,
};
pub use paths::{
    PathMapError, strip_non_root_trailing_seps, system_windows_root, validate_win_path_lexical,
    windows_to_wsl, wsl_to_windows,
};
pub use shell::{
    WIN_AUTOSTART_REG_KEY, WIN_AUTOSTART_VALUE, WinShellError, WinShellState,
    map_picked_project_dir, terminal_ssh_spec, validate_external_url,
};
pub use tcp_forward::{LoopbackForwardHandle, start_loopback_forward};
pub use vault_key::{
    MasterKeyProtector, SealedKeyStore, VaultKeyError, check_path_and_ancestors_safe,
};
pub use watcher::{ProfileEpochSnapshot, ProjectKey, ProjectWatcher, WatchError};
pub use ws_bridge::{ViewWsHandle, start_view_ws};
pub use wsl::{
    CLEARED_ENV_VARS, DaemonProcess, InvalidDistroName, WslCommandSpec, WslLaunchError,
    cli_shim_spec, cli_shim_spec_with_env, daemon_stdio_spec, daemon_stdio_spec_with_env,
    daemon_vault_key_spec, import_engine_spec, list_distros_spec, probe_spec, spawn_daemon,
    spawn_daemon_bridge, spawn_daemon_with_env, stamp_bundle_sha256_spec,
    sync_engine_binaries_spec, unregister_engine_spec, validate_distro_name, wsl_status_spec,
    wsl_version_spec,
};

/// Default WSL2 distribution name managed exclusively by `anclav`.
pub const ENGINE_DISTRO: &str = "anclav-engine";
/// Non-root Linux user inside `anclav-engine`.
pub const ENGINE_USER: &str = "anclav";
/// Headless daemon binary inside the `anclav-engine` WSL2 rootfs.
pub const ENGINE_DAEMON_PATH: &str = "/usr/lib/anclav/anclav-daemon";
/// CLI binary inside the `anclav-engine` WSL2 rootfs.
pub const ENGINE_CLI_PATH: &str = "/usr/bin/anclav";
/// Minimum Windows build number supporting WSL2 nested virtualization (`/dev/kvm`).
pub const WIN11_MIN_BUILD: u32 = 22000;
