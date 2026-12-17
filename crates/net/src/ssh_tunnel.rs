//! Managed host-side `OpenSSH` dynamic `SOCKS5` tunnel (`Exit::Ssh`, ADRs 0034, 0035).
//!
//! A hardened `ssh -F none -N -T -D <dir>/s` in a private `0o700` directory: its
//! `SOCKS5` listener is a socket only this user can open, never a TCP port. Each
//! start loads the key from memory into a private `ssh-agent` (`agent`); no key or
//! passphrase is ever written to a file. The tunnel keeps `ssh` running while it
//! lives (`supervise`) and stops it with zero `unsafe` (`SIGTERM` -> grace ->
//! `SIGKILL` -> `wait`).

#[path = "ssh_tunnel_agent.rs"]
mod agent;
#[path = "ssh_tunnel_keyscan.rs"]
mod keyscan;
#[path = "ssh_tunnel_ops.rs"]
mod ops;
#[path = "ssh_tunnel_pipe.rs"]
mod pipe;
#[path = "ssh_tunnel_reap.rs"]
mod reap;
#[path = "ssh_tunnel_supervise.rs"]
mod supervise;
#[path = "ssh_tunnel_watchdog.rs"]
mod watchdog;

pub use pipe::ProxyPipe;

use std::ffi::{OsStr, OsString};
use std::fmt;
use std::fs;
use std::io;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

use zeroize::Zeroizing;

pub use keyscan::{host_key_from_keyscan, probe_ssh_host_key};
pub use reap::reap_orphan_ssh_tunnel;

/// PID file name written for running VM `SSH` exit tunnels so orphans can be reaped.
pub const SSH_EXIT_PID_FILE: &str = "ssh-exit.pid";

/// Budget for one start; the runtime waits 25 s for an `Exit::Ssh` VMM's control
/// socket.
const STARTUP_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Debug, thiserror::Error)]
pub enum SshTunnelError {
    #[error("invalid SSH tunnel configuration: {0}")]
    InvalidConfig(String),
    #[error("SSH tunnel I/O error: {0}")]
    Io(#[from] io::Error),
    #[error("failed to spawn ssh process: {0}")]
    SpawnFailed(io::Error),
    #[error("ssh tunnel failed to start: {0}")]
    StartupFailed(String),
    #[error("ssh tunnel timed out waiting for its SOCKS5 socket")]
    StartupTimeout,
    #[error("ssh-keyscan failed: {0}")]
    KeyscanFailed(String),
    #[error("invalid SSH host key: {0}")]
    InvalidHostKey(String),
}

#[derive(Clone)]
pub struct SshTunnelConfig {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub known_hosts_line: String,
    pub private_key: Zeroizing<String>,
    pub passphrase: Option<Zeroizing<String>>,
    /// The way to the server (`<program> <verb> <socket>` as `ProxyCommand`,
    /// a pipe to the machine's server link): `ssh` reaches the server only
    /// through it, never directly.
    pub route: Option<ProxyPipe>,
}

impl fmt::Debug for SshTunnelConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SshTunnelConfig")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("user", &self.user)
            .field("known_hosts_line", &self.known_hosts_line)
            .field("private_key", &"[REDACTED]")
            .field("passphrase", &self.passphrase.as_ref().map(|_| "[REDACTED]"))
            .field("route", &self.route)
            .finish()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProbedHostKey {
    pub key_type: String,
    pub host_key: String,
    pub fingerprint: String,
}

pub struct SshTunnel {
    socket: PathBuf,
    work_dir: PathBuf,
    pid_file: Option<PathBuf>,
    running: Arc<supervise::Running>,
    supervisor: Option<JoinHandle<()>>,
}

impl fmt::Debug for SshTunnel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SshTunnel")
            .field("socket", &self.socket)
            .field("pid", &self.running.pid())
            .field("pid_file", &self.pid_file)
            .finish_non_exhaustive()
    }
}

impl Drop for SshTunnel {
    fn drop(&mut self) {
        self.stop();
    }
}

fn invalid(label: &str, what: &str) -> SshTunnelError {
    SshTunnelError::InvalidConfig(format!("{label} {what}"))
}

/// A host as `OpenSSH` gets it after `user@`: an IP address or ASCII DNS labels
/// (no wildcards, brackets, or anything `ssh` could read as an option).
fn validate_host(host: &str) -> Result<(), SshTunnelError> {
    if host.is_empty() || host.len() > 253 {
        return Err(invalid("host", "length is invalid"));
    }
    if host.parse::<IpAddr>().is_ok() {
        return Ok(());
    }
    let label_ok = |l: &str| {
        !l.is_empty()
            && l.len() <= 63
            && !l.starts_with('-')
            && !l.ends_with('-')
            && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    };
    if host.trim_end_matches('.').split('.').all(label_ok) {
        Ok(())
    } else {
        Err(invalid("host", "contains forbidden characters"))
    }
}

fn validate_user(user: &str) -> Result<(), SshTunnelError> {
    if user.is_empty() || user.len() > 64 {
        return Err(invalid("user", "length is invalid"));
    }
    if user.starts_with('-') {
        return Err(invalid("user", "must not start with '-'"));
    }
    if user
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
    {
        Ok(())
    } else {
        Err(invalid("user", "contains forbidden characters"))
    }
}

pub(crate) fn validate_host_port(host: &str, port: u16) -> Result<(), SshTunnelError> {
    validate_host(host)?;
    if port == 0 {
        return Err(SshTunnelError::InvalidConfig("port must be non-zero".to_owned()));
    }
    Ok(())
}

fn validate_config(cfg: &SshTunnelConfig) -> Result<(), SshTunnelError> {
    validate_host_port(&cfg.host, cfg.port)?;
    validate_user(&cfg.user)?;
    let kh = cfg.known_hosts_line.trim();
    if kh.is_empty()
        || kh.starts_with('#')
        || kh.starts_with('@')
        || cfg.known_hosts_line.contains(['\n', '\r'])
        || cfg.known_hosts_line.chars().any(char::is_control)
        || kh.split_whitespace().count() < 3
    {
        return Err(SshTunnelError::InvalidConfig(
            "known_hosts_line must be a single valid known_hosts entry".to_owned(),
        ));
    }
    if cfg.private_key.trim().is_empty() || cfg.private_key.contains('\0') {
        return Err(SshTunnelError::InvalidConfig(
            "private_key must be non-empty".to_owned(),
        ));
    }
    Ok(())
}

pub(crate) fn path_utf8(path: &Path) -> Result<&str, SshTunnelError> {
    let s = path
        .to_str()
        .ok_or_else(|| SshTunnelError::InvalidConfig("runtime path is not valid UTF-8".to_owned()))?;
    if s.chars().any(char::is_control) || s.contains('"') {
        return Err(SshTunnelError::InvalidConfig(
            "runtime path contains unsupported characters".to_owned(),
        ));
    }
    Ok(s)
}

fn push_opt(args: &mut Vec<OsString>, key: &str, value: impl AsRef<OsStr>) {
    let mut opt = OsString::from(format!("{key}="));
    opt.push(value);
    args.push(OsString::from("-o"));
    args.push(opt);
}

fn ssh_option_path(path: &Path) -> String {
    let text = path.to_string_lossy().replace('%', "%%");
    if text.contains(char::is_whitespace) {
        format!("\"{text}\"")
    } else {
        text
    }
}

/// Builds the hardened `OpenSSH` argv for a dynamic `SOCKS5` tunnel on a Unix
/// socket, logging in with the agent's key (`-i` names its public half).
///
/// Uses `-F none` to ignore `~/.ssh/config` and `/etc/ssh/ssh_config` instead of
/// `ClearAllForwardings=yes`, because `OpenSSH` clears CLI `-D` forwards when
/// `ClearAllForwardings=yes` is set.
fn build_ssh_args(cfg: &SshTunnelConfig, files: &ops::Files<'_>) -> Vec<OsString> {
    let mut args = vec![
        OsString::from("-F"),
        OsString::from("none"),
        OsString::from("-N"),
        OsString::from("-T"),
        OsString::from("-D"),
        // `ops::socket_path` made sure `ssh` takes it as it is.
        files.socket.as_os_str().to_owned(),
        OsString::from("-p"),
        OsString::from(cfg.port.to_string()),
        OsString::from("-i"),
        // `-i` expands `%` tokens; a standalone argv element needs no quotes.
        OsString::from(files.public_key.to_string_lossy().replace('%', "%%")),
    ];
    push_opt(&mut args, "ExitOnForwardFailure", "yes");
    push_opt(&mut args, "IdentitiesOnly", "yes");
    push_opt(&mut args, "IdentityAgent", ssh_option_path(files.agent));
    for (key, value) in [
        ("BatchMode", "yes"),
        ("StreamLocalBindMask", "0177"),
        ("StreamLocalBindUnlink", "yes"),
        ("PubkeyAuthentication", "yes"),
        ("PasswordAuthentication", "no"),
        ("KbdInteractiveAuthentication", "no"),
        ("ForwardAgent", "no"),
        ("ForwardX11", "no"),
        ("PermitLocalCommand", "no"),
        ("Tunnel", "no"),
        ("UpdateHostKeys", "no"),
        ("ServerAliveInterval", "15"),
        ("ServerAliveCountMax", "3"),
        ("ConnectTimeout", "15"),
        ("StrictHostKeyChecking", "yes"),
        ("GlobalKnownHostsFile", "/dev/null"),
        ("ControlMaster", "no"),
        ("ControlPath", "none"),
        ("ControlPersist", "no"),
    ] {
        push_opt(&mut args, key, value);
    }
    push_opt(
        &mut args,
        "UserKnownHostsFile",
        ssh_option_path(files.known_hosts),
    );
    if let Some(pipe) = &cfg.route {
        push_opt(&mut args, "ProxyCommand", pipe.command());
        push_opt(&mut args, "CheckHostIP", "no");
    }
    args.push(OsString::from("--"));
    args.push(OsString::from(format!("{}@{}", cfg.user, cfg.host)));
    args
}

struct WorkDirGuard(Option<PathBuf>);

impl Drop for WorkDirGuard {
    fn drop(&mut self) {
        if let Some(dir) = self.0.take() {
            let _ = fs::remove_dir_all(dir);
        }
    }
}

impl SshTunnel {
    /// Starts a managed `ssh -N -T -D <socket>` tunnel, waits until its `SOCKS5`
    /// socket takes connections, and keeps it running until stopped.
    pub fn start(
        base_dir: &Path,
        cfg: &SshTunnelConfig,
        pid_file: Option<&Path>,
    ) -> Result<Self, SshTunnelError> {
        Self::start_inner(base_dir, cfg, pid_file, OsStr::new("ssh"), STARTUP_TIMEOUT)
    }

    pub(crate) fn start_inner(
        base_dir: &Path,
        cfg: &SshTunnelConfig,
        pid_file: Option<&Path>,
        ssh_bin: &OsStr,
        timeout: Duration,
    ) -> Result<Self, SshTunnelError> {
        validate_config(cfg)?;
        if !fs::metadata(base_dir)?.is_dir() {
            return Err(SshTunnelError::InvalidConfig(
                "base runtime directory does not exist or is not a directory".to_owned(),
            ));
        }
        let work_dir = ops::create_private_work_dir(base_dir)?;
        let mut guard = WorkDirGuard(Some(work_dir.clone()));
        let socket = ops::socket_path(&work_dir, "s")?;
        let known_hosts = work_dir.join("known_hosts");
        let _ = path_utf8(&known_hosts)?;
        let line = format!("{}\n", cfg.known_hosts_line.trim());
        ops::write_new_file(&known_hosts, line.as_bytes(), ops::PRIVATE_FILE)?;
        let launcher = supervise::Launcher {
            cfg: cfg.clone(),
            work_dir: work_dir.clone(),
            socket: socket.clone(),
            known_hosts,
            pid_file: pid_file.map(Path::to_path_buf),
            ssh_bin: ssh_bin.to_owned(),
            timeout,
        };
        let child = launcher.launch(&|| false)?;
        let (running, supervisor) = supervise::watch(launcher, child).inspect_err(|_| {
            if let Some(pf) = pid_file {
                let _ = fs::remove_file(pf);
            }
        })?;
        guard.0 = None;
        Ok(Self {
            socket,
            work_dir,
            pid_file: pid_file.map(Path::to_path_buf),
            running,
            supervisor: Some(supervisor),
        })
    }

    /// The tunnel's `SOCKS5` socket, for `Exit::Ssh`.
    pub fn socket(&self) -> &Path {
        &self.socket
    }

    pub fn pid(&self) -> Option<u32> {
        self.running.pid()
    }

    /// Whether `ssh` runs right now (between a drop and its restart, it does not).
    pub fn is_alive(&self) -> bool {
        self.running.is_alive()
    }

    pub fn stop(&mut self) {
        if let Some(supervisor) = self.supervisor.take() {
            self.running.stop();
            let _ = supervisor.join();
        }
        self.running.kill_child();
        if let Some(pf) = &self.pid_file {
            let _ = fs::remove_file(pf);
        }
        let _ = fs::remove_dir_all(&self.work_dir);
    }
}

#[cfg(test)]
#[path = "ssh_tunnel_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "ssh_tunnel_run_tests.rs"]
mod run_tests;
