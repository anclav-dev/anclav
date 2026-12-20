//! `wsl.exe` command construction and stdio daemon process launch.

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use anclav_win_bridge::{BridgeClient, BridgeError, HelloReq, HostActionHandler, mux::BridgeEvent};
use thiserror::Error;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::process::{Child, Command};
use tokio::sync::mpsc;

use crate::{ENGINE_CLI_PATH, ENGINE_DAEMON_PATH, ENGINE_USER};

#[path = "wsl_scripts.rs"]
mod scripts;

pub(crate) use scripts::SYNC_TEMP_PREFIX;
use scripts::{PROBE_SCRIPT, REPAIR_KVM_PERMS_SCRIPT, STAMP_BUNDLE_SHA_SCRIPT, SYNC_ENGINE_SCRIPT};

const DAEMON_HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(30);

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Environment variables that must never leak into `wsl.exe` (prevents `LD_PRELOAD`
/// injection into `anclav-daemon` via Windows `WSLENV`).
pub const CLEARED_ENV_VARS: &[&str] = &["WSLENV"];

#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("invalid WSL distribution name")]
pub struct InvalidDistroName;

/// Validates a WSL distribution name (`1..=64` ASCII `[A-Za-z0-9._-]`, cannot start with `-`).
pub fn validate_distro_name(name: &str) -> Result<&str, InvalidDistroName> {
    if name.is_empty() || name.len() > 64 || name.starts_with('-') {
        return Err(InvalidDistroName);
    }
    if !name
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
    {
        return Err(InvalidDistroName);
    }
    Ok(name)
}

/// A `wsl.exe` invocation built as pure data so tests can inspect exact arguments and env.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WslCommandSpec {
    pub program: PathBuf,
    pub args: Vec<OsString>,
    pub env: Vec<(OsString, OsString)>,
    pub cleared_env: Vec<OsString>,
    pub stdin: Option<Vec<u8>>,
}

impl WslCommandSpec {
    /// Converts this spec into an async [`tokio::process::Command`].
    pub fn to_tokio_command(&self) -> Command {
        let mut cmd = Command::new(&self.program);
        cmd.args(&self.args);
        for key in &self.cleared_env { cmd.env_remove(key); }
        for (k, v) in &self.env { cmd.env(k, v); }
        #[cfg(target_os = "windows")]
        cmd.creation_flags(CREATE_NO_WINDOW);
        cmd
    }

    /// Converts this spec into a synchronous [`std::process::Command`] inheriting
    /// the caller's console (for CLI shims).
    pub fn to_std_command(&self) -> std::process::Command {
        let mut cmd = std::process::Command::new(&self.program);
        cmd.args(&self.args);
        for key in &self.cleared_env { cmd.env_remove(key); }
        for (k, v) in &self.env { cmd.env(k, v); }
        cmd
    }

    /// Converts this spec into a synchronous [`std::process::Command`] with
    /// `CREATE_NO_WINDOW` on Windows (for GUI background probes/imports).
    pub fn to_std_command_hidden(&self) -> std::process::Command {
        #[allow(unused_mut)]
        let mut cmd = self.to_std_command();
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        cmd
    }
}

/// Resolves the trusted system `wsl.exe` path on Windows (`%SystemRoot%\System32\wsl.exe`),
/// never trusting an arbitrary directory on `PATH`.
pub fn system_wsl_program() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        let p = crate::paths::system_windows_root().join("System32").join("wsl.exe");
        if crate::paths::validate_win_path_lexical(&p).is_ok() && p.is_file() {
            return p;
        }
        PathBuf::from(r"C:\Windows\System32\wsl.exe")
    }
    #[cfg(not(target_os = "windows"))]
    {
        PathBuf::from("wsl.exe")
    }
}

fn base_spec(args: Vec<OsString>) -> WslCommandSpec {
    WslCommandSpec {
        program: system_wsl_program(),
        args,
        env: vec![(OsString::from("WSL_UTF8"), OsString::from("1"))],
        cleared_env: CLEARED_ENV_VARS.iter().map(OsString::from).collect(),
        stdin: None,
    }
}

fn base_spec_with_stdin(args: Vec<OsString>, script: &str) -> WslCommandSpec {
    let mut spec = base_spec(args);
    spec.stdin = Some(script.as_bytes().to_vec());
    spec
}

/// Builds `wsl.exe --status` (succeeds even when 0 distros are installed).
pub fn wsl_status_spec() -> WslCommandSpec {
    base_spec(vec!["--status".into()])
}

/// Builds `wsl.exe --version` (exits 0 on Store/MSI WSL2, non-zero on legacy inbox WSL).
pub fn wsl_version_spec() -> WslCommandSpec {
    base_spec(vec!["--version".into()])
}

/// Builds `wsl.exe --list --quiet`.
pub fn list_distros_spec() -> WslCommandSpec {
    base_spec(vec!["--list".into(), "--quiet".into()])
}

/// Builds `wsl.exe --import <distro> <install_dir> <rootfs_tar> --version 2`.
pub fn import_engine_spec(distro: &str, install_dir: &Path, rootfs_tar: &Path) -> Result<WslCommandSpec, InvalidDistroName> {
    validate_distro_name(distro)?;
    Ok(base_spec(vec![
        "--import".into(), distro.into(), install_dir.as_os_str().to_os_string(),
        rootfs_tar.as_os_str().to_os_string(), "--version".into(), "2".into(),
    ]))
}

/// Builds `wsl.exe --unregister <distro>`.
pub fn unregister_engine_spec(distro: &str) -> Result<WslCommandSpec, InvalidDistroName> {
    validate_distro_name(distro)?;
    Ok(base_spec(vec!["--unregister".into(), distro.into()]))
}

fn distro_exec_prefix(
    distro: &str,
    extra_env: &[(&str, &str)],
) -> Result<Vec<OsString>, InvalidDistroName> {
    validate_distro_name(distro)?;
    let mut full: Vec<OsString> = vec!["-d".into(), distro.into(), "-u".into(), ENGINE_USER.into(), "--".into()];
    if !extra_env.is_empty() {
        full.push("/usr/bin/env".into());
        full.push("--".into());
        for &(k, v) in extra_env {
            if k.is_empty()
                || k.starts_with('-')
                || !k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                || v.contains('\0')
            {
                return Err(InvalidDistroName);
            }
            full.push(format!("{k}={v}").into());
        }
    }
    Ok(full)
}

/// Builds `wsl.exe -d <distro> -u anclav -e /bin/sh -eu -s` with `PROBE_SCRIPT`
/// piped over `stdin` (direct `execve`, no login-shell expansion).
pub fn probe_spec(distro: &str) -> Result<WslCommandSpec, InvalidDistroName> {
    validate_distro_name(distro)?;
    Ok(base_spec_with_stdin(
        ["-d", distro, "-u", ENGINE_USER, "-e", "/bin/sh", "-eu", "-s"]
            .map(OsString::from)
            .into(),
        PROBE_SCRIPT,
    ))
}

pub(crate) fn is_valid_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Builds `wsl.exe -d <distro> -u root -e /bin/sh -eu -s -- <wsl_tar_path> <bundle_sha256>`
/// with `SYNC_ENGINE_SCRIPT` piped over `stdin` to atomically update `/usr/lib/anclav/*`
/// in place without touching `/home/anclav`.
pub fn sync_engine_binaries_spec(
    distro: &str,
    wsl_tar_path: &str,
    bundle_sha256: &str,
) -> Result<WslCommandSpec, InvalidDistroName> {
    validate_distro_name(distro)?;
    if wsl_tar_path.len() <= "/mnt/".len()
        || !wsl_tar_path.starts_with("/mnt/")
        || wsl_tar_path.contains('\0')
        || !is_valid_sha256_hex(bundle_sha256)
    {
        return Err(InvalidDistroName);
    }
    Ok(base_spec_with_stdin(
        [
            "-d", distro, "-u", "root", "-e", "/bin/sh", "-eu", "-s", "--",
            wsl_tar_path, bundle_sha256,
        ]
        .map(OsString::from)
        .into(),
        SYNC_ENGINE_SCRIPT,
    ))
}

/// Builds `wsl.exe -d <distro> -u root -e /bin/sh -eu -s` to restore `0666` on
/// `/dev/kvm` when a sibling WSL2 distro with a different `kvm` GID resets it to `0660`.
pub fn repair_kvm_permissions_spec(distro: &str) -> Result<WslCommandSpec, InvalidDistroName> {
    validate_distro_name(distro)?;
    Ok(base_spec_with_stdin(
        ["-d", distro, "-u", "root", "-e", "/bin/sh", "-eu", "-s"].map(OsString::from).into(),
        REPAIR_KVM_PERMS_SCRIPT,
    ))
}

/// Builds `wsl.exe -d <distro> -u root -e /bin/sh -eu -s -- <bundle_sha256>`
/// with `STAMP_BUNDLE_SHA_SCRIPT` piped over `stdin` to atomically record
/// `/usr/lib/anclav/.bundle_sha256` without re-extracting the tarball.
pub fn stamp_bundle_sha256_spec(
    distro: &str,
    bundle_sha256: &str,
) -> Result<WslCommandSpec, InvalidDistroName> {
    validate_distro_name(distro)?;
    if !is_valid_sha256_hex(bundle_sha256) {
        return Err(InvalidDistroName);
    }
    Ok(base_spec_with_stdin(
        ["-d", distro, "-u", "root", "-e", "/bin/sh", "-eu", "-s", "--", bundle_sha256]
            .map(OsString::from)
            .into(),
        STAMP_BUNDLE_SHA_SCRIPT,
    ))
}

/// Builds `wsl.exe -d <distro> -u anclav -- /usr/lib/anclav/anclav-daemon --stdio`.
pub fn daemon_stdio_spec(distro: &str) -> Result<WslCommandSpec, InvalidDistroName> {
    daemon_stdio_spec_with_env(distro, &[])
}

/// Builds `wsl.exe -d <distro> -u anclav -- [/usr/bin/env -- K=V ...] /usr/lib/anclav/anclav-daemon --stdio`,
/// clearing `WSLENV` so untrusted Windows variables never leak into WSL2.
pub fn daemon_stdio_spec_with_env(
    distro: &str,
    extra_env: &[(&str, &str)],
) -> Result<WslCommandSpec, InvalidDistroName> {
    let mut args = distro_exec_prefix(distro, extra_env)?;
    args.extend([ENGINE_DAEMON_PATH, "--stdio"].map(OsString::from));
    Ok(base_spec(args))
}

/// Builds `wsl.exe -d <distro> -u anclav -- /usr/lib/anclav/anclav-daemon --serve-vault-key`.
pub fn daemon_vault_key_spec(distro: &str) -> Result<WslCommandSpec, InvalidDistroName> {
    let mut args = distro_exec_prefix(distro, &[])?;
    args.extend([ENGINE_DAEMON_PATH, "--serve-vault-key"].map(OsString::from));
    Ok(base_spec(args))
}

/// Builds `wsl.exe -d <distro> -u anclav -- /usr/bin/anclav <args...>`.
pub fn cli_shim_spec<I, S>(distro: &str, args: I) -> Result<WslCommandSpec, InvalidDistroName>
where
    I: IntoIterator<Item = S>,
    S: Into<OsString>,
{
    cli_shim_spec_with_env(distro, args, &[])
}

/// Builds `wsl.exe -d <distro> -u anclav -- [/usr/bin/env -- K=V ...] /usr/bin/anclav <args...>`,
/// clearing `WSLENV` so untrusted Windows variables never leak into WSL2.
pub fn cli_shim_spec_with_env<I, S>(
    distro: &str,
    args: I,
    extra_env: &[(&str, &str)],
) -> Result<WslCommandSpec, InvalidDistroName>
where
    I: IntoIterator<Item = S>,
    S: Into<OsString>,
{
    let mut full = distro_exec_prefix(distro, extra_env)?;
    full.push(ENGINE_CLI_PATH.into());
    full.extend(args.into_iter().map(Into::into));
    Ok(base_spec(full))
}

#[derive(Debug, Error)]
pub enum WslLaunchError {
    #[error("invalid distro name or env")]
    InvalidDistro(#[from] InvalidDistroName),
    #[error("failed to spawn wsl daemon: {0}")]
    Spawn(#[from] io::Error),
    #[error("daemon child did not expose stdio pipes")]
    MissingStdio,
    #[error("bridge handshake failed: {0}")]
    Bridge(#[from] BridgeError),
    #[error("bridge handshake timed out after {0:?}")]
    HandshakeTimeout(Duration),
}

/// Running `anclav-daemon --stdio` child process together with its multiplexed client.
#[derive(Debug)]
pub struct DaemonProcess {
    pub child: Child,
    pub client: BridgeClient,
    pub events: mpsc::Receiver<BridgeEvent>,
}

/// Spawns `anclav-daemon --stdio` inside `distro` with optional validated env vars
/// (passed via `/usr/bin/env`, never `WSLENV`) and installs `host_actions` before
/// the bridge reader starts processing frames.
pub async fn spawn_daemon_with_env(
    distro: &str,
    extra_env: &[(&str, &str)],
    hello: HelloReq,
    host_actions: Option<Arc<dyn HostActionHandler>>,
) -> Result<DaemonProcess, WslLaunchError> {
    let spec = daemon_stdio_spec_with_env(distro, extra_env)?;
    spawn_daemon_bridge_with_handler(&spec, hello, host_actions).await
}

/// Spawns `anclav-daemon --stdio` inside `distro` with no extra env vars.
pub async fn spawn_daemon(
    distro: &str,
    hello: HelloReq,
    host_actions: Option<Arc<dyn HostActionHandler>>,
) -> Result<DaemonProcess, WslLaunchError> {
    spawn_daemon_with_env(distro, &[], hello, host_actions).await
}

async fn connect_bridge_with_timeout<R, W>(
    reader: R,
    writer: W,
    hello: HelloReq,
    host_actions: Option<Arc<dyn HostActionHandler>>,
    timeout: Duration,
) -> Result<(BridgeClient, mpsc::Receiver<BridgeEvent>), WslLaunchError>
where
    R: AsyncRead + Unpin + Send + 'static,
    W: AsyncWrite + Unpin + Send + 'static,
{
    tokio::time::timeout(timeout, BridgeClient::connect_with_handler(reader, writer, hello, host_actions))
        .await
        .map_err(|_| WslLaunchError::HandshakeTimeout(timeout))?
        .map_err(WslLaunchError::Bridge)
}

/// Spawns `spec` with piped `stdin`/`stdout` (`stderr` inherited for diagnostics)
/// and performs the `anclav-win-bridge` handshake bounded by `DAEMON_HANDSHAKE_TIMEOUT`.
pub async fn spawn_daemon_bridge(
    spec: &WslCommandSpec,
    hello: HelloReq,
) -> Result<DaemonProcess, WslLaunchError> {
    spawn_daemon_bridge_with_handler(spec, hello, None).await
}

/// Spawns `spec` and installs `host_actions` before the bridge reader loop starts.
pub async fn spawn_daemon_bridge_with_handler(
    spec: &WslCommandSpec,
    hello: HelloReq,
    host_actions: Option<Arc<dyn HostActionHandler>>,
) -> Result<DaemonProcess, WslLaunchError> {
    let mut cmd = spec.to_tokio_command();
    cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::inherit()).kill_on_drop(true);
    let mut child = cmd.spawn()?;
    let stdin = child.stdin.take().ok_or(WslLaunchError::MissingStdio)?;
    let stdout = child.stdout.take().ok_or(WslLaunchError::MissingStdio)?;
    let (client, events) =
        match connect_bridge_with_timeout(stdout, stdin, hello, host_actions, DAEMON_HANDSHAKE_TIMEOUT).await {
            Ok(pair) => pair,
            Err(err) => {
                let _ = child.start_kill();
                return Err(err);
            }
        };
    Ok(DaemonProcess { child, client, events })
}

#[cfg(test)]
#[allow(clippy::expect_used)]
#[path = "wsl_tests.rs"]
mod tests;
