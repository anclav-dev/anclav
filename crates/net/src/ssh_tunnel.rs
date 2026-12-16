//! Managed host-side `OpenSSH` dynamic `SOCKS5` tunnel (`Exit::Ssh`, ADR 0034).
//!
//! Spawns a hardened `ssh -F none -N -T -D 127.0.0.1:<port>` process inside a
//! private `0o700` runtime directory, stages `0o600` + `O_NOFOLLOW` key files
//! that are unlinked immediately after the local listener becomes ready, and
//! stops the child with zero `unsafe` (`SIGTERM` -> grace -> `SIGKILL` -> `wait`).

#[path = "ssh_tunnel_ops.rs"]
mod ops;
#[path = "ssh_tunnel_reap.rs"]
mod reap;

use std::ffi::{OsStr, OsString};
use std::fmt;
use std::fs;
use std::io;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::time::{Duration, Instant};

use zeroize::Zeroizing;

pub use ops::probe_ssh_host_key;
pub use reap::reap_orphan_ssh_tunnel;

/// PID file name written for running VM `SSH` exit tunnels so orphans can be reaped.
pub const SSH_EXIT_PID_FILE: &str = "ssh-exit.pid";

/// Budget for one attempt and for all port-collision retries together; the
/// runtime waits 25 s for an `Exit::Ssh` VMM's control socket.
const STARTUP_TIMEOUT: Duration = Duration::from_secs(15);
const TOTAL_STARTUP_BUDGET: Duration = Duration::from_secs(20);
const MAX_START_ATTEMPTS: usize = 3;

#[derive(Debug, thiserror::Error)]
pub enum SshTunnelError {
    #[error("invalid SSH tunnel configuration: {0}")]
    InvalidConfig(String),
    #[error("SSH tunnel I/O error: {0}")]
    Io(#[from] io::Error),
    #[error("failed to bind local ephemeral port: {0}")]
    BindPort(io::Error),
    #[error("failed to spawn ssh process: {0}")]
    SpawnFailed(io::Error),
    #[error("ssh tunnel failed to start: {0}")]
    StartupFailed(String),
    #[error("ssh tunnel timed out waiting for local SOCKS5 listener")]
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
    child: Option<Child>,
    local_port: u16,
    work_dir: PathBuf,
    pid_file: Option<PathBuf>,
}

impl fmt::Debug for SshTunnel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SshTunnel")
            .field("local_port", &self.local_port)
            .field("pid", &self.child.as_ref().map(Child::id))
            .field("work_dir", &self.work_dir)
            .field("pid_file", &self.pid_file)
            .finish()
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

/// Builds the hardened `OpenSSH` argv for a dynamic `SOCKS5` tunnel.
///
/// Uses `-F none` to ignore `~/.ssh/config` and `/etc/ssh/ssh_config` instead of
/// `ClearAllForwardings=yes`, because `OpenSSH` clears CLI `-D` forwards when
/// `ClearAllForwardings=yes` is set.
pub fn build_ssh_args(
    cfg: &SshTunnelConfig,
    local_port: u16,
    key_path: &Path,
    known_hosts_path: &Path,
) -> Vec<OsString> {
    let mut args = vec![
        OsString::from("-F"),
        OsString::from("none"),
        OsString::from("-N"),
        OsString::from("-T"),
        OsString::from("-D"),
        OsString::from(format!("127.0.0.1:{local_port}")),
        OsString::from("-p"),
        OsString::from(cfg.port.to_string()),
        OsString::from("-i"),
        // `-i` expands `%` tokens; a standalone argv element needs no quotes.
        OsString::from(key_path.to_string_lossy().replace('%', "%%")),
    ];
    push_opt(&mut args, "ExitOnForwardFailure", "yes");
    push_opt(&mut args, "IdentitiesOnly", "yes");
    push_opt(&mut args, "IdentityAgent", "none");
    if cfg.passphrase.is_none() {
        push_opt(&mut args, "BatchMode", "yes");
    }
    for (key, value) in [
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
    push_opt(&mut args, "UserKnownHostsFile", ssh_option_path(known_hosts_path));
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
    /// Starts a managed `ssh -N -T -D 127.0.0.1:<port>` tunnel and waits until the
    /// local `SOCKS5` listener accepts connections.
    pub fn start(
        base_dir: &Path,
        cfg: &SshTunnelConfig,
        pid_file: Option<&Path>,
    ) -> Result<Self, SshTunnelError> {
        Self::start_inner(base_dir, cfg, pid_file, OsStr::new("ssh"), STARTUP_TIMEOUT, None)
    }

    pub(crate) fn start_inner(
        base_dir: &Path,
        cfg: &SshTunnelConfig,
        pid_file: Option<&Path>,
        ssh_bin: &OsStr,
        timeout: Duration,
        fixed_port: Option<u16>,
    ) -> Result<Self, SshTunnelError> {
        validate_config(cfg)?;
        if !fs::metadata(base_dir)?.is_dir() {
            return Err(SshTunnelError::InvalidConfig(
                "base runtime directory does not exist or is not a directory".to_owned(),
            ));
        }
        let work_dir = ops::create_private_work_dir(base_dir)?;
        let mut guard = WorkDirGuard(Some(work_dir.clone()));
        let known_hosts_path = work_dir.join("known_hosts");
        let _ = path_utf8(&known_hosts_path)?;
        ops::stage_secrets(&work_dir, cfg)?;

        let attempts = if fixed_port.is_some() {
            1
        } else {
            MAX_START_ATTEMPTS
        };
        let deadline = Instant::now() + TOTAL_STARTUP_BUDGET;
        for attempt in 0..attempts {
            let local_port = match fixed_port {
                Some(p) => p,
                None => ops::reserve_ephemeral_port()?,
            };
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(SshTunnelError::StartupTimeout);
            }
            let stderr_path = work_dir.join(format!("ssh-{attempt}.err"));
            let mut child = ops::spawn_ssh(ssh_bin, cfg, local_port, &work_dir, &stderr_path)?;
            match ops::wait_for_ready(&mut child, local_port, &stderr_path, timeout.min(left)) {
                Ok(()) => {
                    ops::unlink_secrets(&work_dir);
                    if let Some(pf) = pid_file
                        && let Err(e) = ops::write_pid_file(pf, child.id())
                    {
                        ops::stop_child(&mut child);
                        return Err(SshTunnelError::Io(e));
                    }
                    guard.0 = None;
                    return Ok(Self {
                        child: Some(child),
                        local_port,
                        work_dir,
                        pid_file: pid_file.map(Path::to_path_buf),
                    });
                }
                Err(ops::AttemptErr::Exited(detail))
                    if attempt + 1 < attempts && ops::is_port_bind_race(&detail) => {}
                Err(ops::AttemptErr::Exited(detail)) => return Err(SshTunnelError::StartupFailed(detail)),
                Err(ops::AttemptErr::TimedOut) => return Err(SshTunnelError::StartupTimeout),
                Err(ops::AttemptErr::Io(e)) => {
                    ops::stop_child(&mut child);
                    return Err(SshTunnelError::Io(e));
                }
            }
        }
        Err(SshTunnelError::StartupFailed(
            "failed to bind local forwarding port after retries".to_owned(),
        ))
    }

    pub fn local_port(&self) -> u16 {
        self.local_port
    }

    pub fn pid(&self) -> Option<u32> {
        self.child.as_ref().map(Child::id)
    }

    pub fn is_alive(&mut self) -> bool {
        let Some(child) = self.child.as_mut() else {
            return false;
        };
        if let Ok(None) = child.try_wait() {
            true
        } else {
            self.child = None;
            false
        }
    }

    pub fn stop(&mut self) {
        if let Some(mut child) = self.child.take() {
            ops::stop_child(&mut child);
        }
        if let Some(pf) = &self.pid_file {
            let _ = fs::remove_file(pf);
        }
        let _ = fs::remove_dir_all(&self.work_dir);
    }
}

#[cfg(test)]
#[path = "ssh_tunnel_tests.rs"]
mod tests;
