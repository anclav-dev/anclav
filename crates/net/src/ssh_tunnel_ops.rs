//! Low-level `SSH` tunnel filesystem staging, process teardown, orphan reaping,
//! and `ssh-keyscan` host key probing helpers for [`super::SshTunnel`].

use std::ffi::{OsStr, OsString};
use std::fs::{self, DirBuilder, OpenOptions, Permissions};
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD};
use rustix::process::{Pid, Signal, kill_process};
use sha2::{Digest as _, Sha256};
use zeroize::Zeroizing;

use super::{ProbedHostKey, SshTunnelConfig, SshTunnelError, build_ssh_args, path_utf8, validate_host_port};

const STARTUP_POLL: Duration = Duration::from_millis(40);
const CONNECT_PROBE_TIMEOUT: Duration = Duration::from_millis(100);
const SOCKS_GREET_TIMEOUT: Duration = Duration::from_millis(250);
const STOP_GRACE: Duration = Duration::from_millis(500);
const STOP_POLL: Duration = Duration::from_millis(25);
const MAX_STDERR_BYTES: u64 = 4096;
const PRIVATE_DIR: u32 = 0o700;
const PRIVATE_FILE: u32 = 0o600;
const FALLBACK_PATH: &str = "/usr/bin:/bin:/usr/sbin:/sbin";

static SEQ: AtomicU64 = AtomicU64::new(0);

pub(super) enum AttemptErr {
    Exited(String),
    TimedOut,
    Io(io::Error),
}

fn sh_single_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

pub(super) fn create_private_work_dir(base_dir: &Path) -> io::Result<PathBuf> {
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let dir = base_dir.join(format!("ssh-exit-{}-{seq}-{nanos}", std::process::id()));
    DirBuilder::new().mode(PRIVATE_DIR).create(&dir)?;
    fs::set_permissions(&dir, Permissions::from_mode(PRIVATE_DIR))?;
    Ok(dir)
}

fn write_new_file(path: &Path, data: &[u8], mode: u32) -> io::Result<()> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)?;
    if let Err(e) = file
        .write_all(data)
        .and_then(|()| file.set_permissions(Permissions::from_mode(mode)))
    {
        drop(file);
        let _ = fs::remove_file(path);
        return Err(e);
    }
    Ok(())
}

pub(super) fn stage_secrets(work_dir: &Path, cfg: &SshTunnelConfig) -> Result<(), SshTunnelError> {
    let mut key = Zeroizing::new(cfg.private_key.as_str().to_owned());
    if !key.ends_with('\n') {
        key.push('\n');
    }
    write_new_file(&work_dir.join("id_key"), key.as_bytes(), PRIVATE_FILE)?;
    let kh_data = format!("{}\n", cfg.known_hosts_line.trim());
    write_new_file(&work_dir.join("known_hosts"), kh_data.as_bytes(), PRIVATE_FILE)?;
    if let Some(pass) = &cfg.passphrase {
        let pass_path = work_dir.join("pass");
        let pass_utf8 = path_utf8(&pass_path)?;
        write_new_file(&pass_path, pass.as_bytes(), PRIVATE_FILE)?;
        let script = format!("#!/bin/sh\nexec cat {}\n", sh_single_quote(pass_utf8));
        write_new_file(&work_dir.join("askpass"), script.as_bytes(), PRIVATE_DIR)?;
    }
    Ok(())
}

pub(super) fn unlink_secrets(work_dir: &Path) {
    for name in ["id_key", "pass", "askpass"] {
        let _ = fs::remove_file(work_dir.join(name));
    }
}

pub(super) fn write_pid_file(path: &Path, pid: u32) -> io::Result<()> {
    if let Ok(meta) = fs::symlink_metadata(path)
        && meta.file_type().is_symlink()
    {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "refusing to write symlink pid file",
        ));
    }
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(format!(".tmp.{}.{seq}", std::process::id()));
    let tmp_path = PathBuf::from(tmp);
    write_new_file(&tmp_path, format!("{pid}\n").as_bytes(), PRIVATE_FILE)?;
    if let Err(e) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(e);
    }
    Ok(())
}

pub(super) fn reserve_ephemeral_port() -> Result<u16, SshTunnelError> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(SshTunnelError::BindPort)?;
    let port = listener.local_addr().map_err(SshTunnelError::BindPort)?.port();
    drop(listener);
    Ok(port)
}

pub(super) fn clean_command(bin: &OsStr) -> Command {
    let mut cmd = Command::new(bin);
    cmd.env_clear();
    let path = std::env::var_os("PATH").unwrap_or_else(|| OsString::from(FALLBACK_PATH));
    cmd.env("PATH", path);
    cmd
}

pub(super) fn spawn_ssh(
    ssh_bin: &OsStr,
    cfg: &SshTunnelConfig,
    local_port: u16,
    work_dir: &Path,
    stderr_path: &Path,
) -> Result<Child, SshTunnelError> {
    let stderr_file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(PRIVATE_FILE)
        .custom_flags(libc::O_NOFOLLOW)
        .open(stderr_path)?;
    stderr_file.set_permissions(Permissions::from_mode(PRIVATE_FILE))?;
    let mut cmd = clean_command(ssh_bin);
    if cfg.passphrase.is_some() {
        cmd.env("SSH_ASKPASS", work_dir.join("askpass"))
            .env("SSH_ASKPASS_REQUIRE", "force")
            .env("DISPLAY", "none");
    }
    cmd.args(build_ssh_args(
        cfg,
        local_port,
        &work_dir.join("id_key"),
        &work_dir.join("known_hosts"),
    ))
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(Stdio::from(stderr_file))
    .spawn()
    .map_err(SshTunnelError::SpawnFailed)
}

pub(super) fn wait_for_ready(
    child: &mut Child,
    local_port: u16,
    stderr_path: &Path,
    timeout: Duration,
) -> Result<(), AttemptErr> {
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, local_port));
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(status) = child.try_wait().map_err(AttemptErr::Io)? {
            return Err(AttemptErr::Exited(read_stderr_summary(stderr_path, status)));
        }
        if TcpStream::connect_timeout(&addr, CONNECT_PROBE_TIMEOUT).is_ok_and(socks5_greets) {
            if let Some(status) = child.try_wait().map_err(AttemptErr::Io)? {
                return Err(AttemptErr::Exited(read_stderr_summary(stderr_path, status)));
            }
            return Ok(());
        }
        if Instant::now() >= deadline {
            stop_child(child);
            return Err(AttemptErr::TimedOut);
        }
        std::thread::sleep(STARTUP_POLL);
    }
}

/// Whether the listener speaks `SOCKS5` with no authentication (what `ssh -D`
/// answers), so a stranger that grabbed the port is never taken for the tunnel.
fn socks5_greets(mut stream: TcpStream) -> bool {
    let _ = stream.set_read_timeout(Some(SOCKS_GREET_TIMEOUT));
    let _ = stream.set_write_timeout(Some(SOCKS_GREET_TIMEOUT));
    let mut reply = [0_u8; 2];
    stream.write_all(&[0x05, 0x01, 0x00]).is_ok()
        && stream.read_exact(&mut reply).is_ok()
        && reply == [0x05, 0x00]
}

pub(super) fn stop_child(child: &mut Child) {
    if matches!(child.try_wait(), Ok(Some(_))) {
        return;
    }
    if let Ok(raw) = i32::try_from(child.id())
        && let Some(pid) = Pid::from_raw(raw)
    {
        let _ = kill_process(pid, Signal::TERM);
    }
    let deadline = Instant::now() + STOP_GRACE;
    while Instant::now() < deadline {
        if matches!(child.try_wait(), Ok(Some(_))) {
            return;
        }
        std::thread::sleep(STOP_POLL);
    }
    let _ = child.kill();
    let _ = child.wait();
}

fn sanitize_diagnostic(raw: &str) -> String {
    raw.lines()
        .filter_map(|line| {
            let clean: String = line.chars().filter(|c| !c.is_control() || *c == '\t').collect();
            let trimmed = clean.trim();
            (!trimmed.is_empty() && !trimmed.contains("PRIVATE KEY")).then(|| trimmed.to_owned())
        })
        .collect::<Vec<_>>()
        .join("; ")
}

fn read_stderr_summary(path: &Path, status: ExitStatus) -> String {
    let mut buf = Vec::new();
    if let Ok(file) = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)
    {
        let _ = file.take(MAX_STDERR_BYTES).read_to_end(&mut buf);
    }
    let text = sanitize_diagnostic(&String::from_utf8_lossy(&buf));
    if text.is_empty() {
        format!("ssh exited with status {status}")
    } else {
        text
    }
}

pub(super) fn is_port_bind_race(detail: &str) -> bool {
    let lower = detail.to_ascii_lowercase();
    lower.contains("address already in use")
        || lower.contains("could not request local forwarding")
        || lower.contains("cannot listen to port")
        || lower.contains("port forwarding failed")
}

fn key_type_rank(key_type: &str) -> Option<u8> {
    match key_type {
        "ssh-ed25519" => Some(0),
        "ecdsa-sha2-nistp256" => Some(1),
        "ecdsa-sha2-nistp384" => Some(2),
        "ecdsa-sha2-nistp521" => Some(3),
        "ssh-rsa" => Some(4),
        _ => None,
    }
}

pub(super) fn parse_keyscan_output(stdout: &str) -> Result<ProbedHostKey, SshTunnelError> {
    let mut best: Option<(u8, ProbedHostKey)> = None;
    for raw_line in stdout.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split_whitespace();
        let (Some(_host), Some(key_type), Some(blob_b64)) = (parts.next(), parts.next(), parts.next()) else {
            continue;
        };
        let Some(rank) = key_type_rank(key_type) else {
            continue;
        };
        let Ok(decoded) = STANDARD.decode(blob_b64) else {
            continue;
        };
        if decoded.is_empty() || best.as_ref().is_some_and(|(best_rank, _)| rank >= *best_rank) {
            continue;
        }
        let digest = Sha256::digest(&decoded);
        let fingerprint = format!("SHA256:{}", STANDARD_NO_PAD.encode(digest));
        best = Some((
            rank,
            ProbedHostKey {
                key_type: key_type.to_owned(),
                host_key: format!("{key_type} {blob_b64}"),
                fingerprint,
            },
        ));
    }
    best.map(|(_, key)| key).ok_or_else(|| {
        SshTunnelError::InvalidHostKey("no valid supported host key in ssh-keyscan output".to_owned())
    })
}

/// Probes an `SSH` server's public host key via `ssh-keyscan` and computes its
/// `OpenSSH` `SHA256:<base64>` fingerprint for explicit TOFU confirmation.
pub fn probe_ssh_host_key(host: &str, port: u16) -> Result<ProbedHostKey, SshTunnelError> {
    validate_host_port(host, port)?;
    let out = clean_command(OsStr::new("ssh-keyscan"))
        .args([
            "-T",
            "10",
            "-p",
            &port.to_string(),
            "-t",
            "ed25519,ecdsa,rsa",
            "--",
            host,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| SshTunnelError::KeyscanFailed(format!("failed to run ssh-keyscan: {e}")))?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let has_key_lines = stdout
        .lines()
        .map(str::trim)
        .any(|l| !l.is_empty() && !l.starts_with('#'));
    if has_key_lines {
        return parse_keyscan_output(&stdout);
    }
    let stderr = sanitize_diagnostic(&String::from_utf8_lossy(&out.stderr));
    let detail = if stderr.is_empty() {
        "no host keys returned by ssh-keyscan".to_owned()
    } else {
        stderr
    };
    Err(SshTunnelError::KeyscanFailed(detail))
}
