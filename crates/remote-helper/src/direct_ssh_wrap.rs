//! `OpenSSH` `authorized_keys` forced-command wrapper (`direct-ssh-wrap`) and
//! stale `OpenCode` Desktop service refresher for `DirectHost` VPS profiles.
//!
//! Ensures every SSH session authenticated with the profile's key — including
//! `OpenCode` Desktop's `opencode serve --service`, interactive shells, and SFTP
//! — receives RAM-only session secrets from `session.sock` without touching disk.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Result, bail};

use crate::direct_session::{DIRECT_SESSION_SOCK_VAR, ask_socket, augmented_path, strip_stale_proxy_env};

const DIRECT_SSH_WRAP_USAGE: &str = "usage: anclav-remote direct-ssh-wrap --socket <path>";
const PROC_ROOT: &str = "/proc";
const SFTP_SERVER_CANDIDATES: &[&str] = &[
    "/usr/lib/openssh/sftp-server",
    "/usr/libexec/openssh/sftp-server",
    "/usr/lib/sftp-server",
    "/usr/libexec/sftp-server",
];

/// Runs `anclav-remote direct-ssh-wrap --socket <path>`, injecting RAM-only
/// secrets from `<path>` before execing `SSH_ORIGINAL_COMMAND`, an SFTP server,
/// or the user's login shell.
pub fn run_direct_ssh_wrap(args: &[String]) -> Result<()> {
    let sock = parse_direct_ssh_wrap_args(args)?;
    let original_cmd = std::env::var_os("SSH_ORIGINAL_COMMAND");
    let shell = std::env::var_os("SHELL");
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let current_path = std::env::var_os("PATH");
    let mut cmd = build_direct_ssh_wrap_command(
        &sock,
        original_cmd.as_deref(),
        shell.as_deref(),
        home.as_deref(),
        current_path.as_deref(),
        SFTP_SERVER_CANDIDATES,
    );
    Err(anyhow::Error::new(cmd.exec()).context("exec direct-ssh-wrap target"))
}

pub(crate) fn parse_direct_ssh_wrap_args(args: &[String]) -> Result<PathBuf> {
    match args {
        [flag, path] if flag == "--socket" && !path.is_empty() => Ok(PathBuf::from(path)),
        _ => bail!("{DIRECT_SSH_WRAP_USAGE}"),
    }
}

fn build_direct_ssh_wrap_command(
    sock: &Path,
    original_cmd: Option<&OsStr>,
    shell: Option<&OsStr>,
    home: Option<&Path>,
    current_path: Option<&OsStr>,
    sftp_candidates: &[&str],
) -> Command {
    let (connected, vars) = ask_socket(sock);
    let mut cmd = match original_cmd.filter(|c| !c.is_empty()) {
        None => build_login_shell_command(shell),
        Some(raw_cmd) => build_sftp_command(raw_cmd, sftp_candidates).unwrap_or_else(|| {
            let shell_path = shell
                .filter(|s| !s.is_empty() && is_executable(Path::new(s)))
                .unwrap_or_else(|| OsStr::new("/bin/sh"));
            let mut sh = Command::new(shell_path);
            sh.arg("-c").arg(raw_cmd);
            sh
        }),
    };
    if let Some(path) = augmented_path(home, current_path) {
        cmd.env("PATH", path);
    }
    if connected {
        strip_stale_proxy_env(&mut cmd, &vars, "ANTHROPIC_API_KEY", "ANTHROPIC_BASE_URL");
        strip_stale_proxy_env(&mut cmd, &vars, "OPENAI_API_KEY", "OPENAI_BASE_URL");
        strip_stale_proxy_env(&mut cmd, &vars, "CODEX_API_KEY", "OPENAI_BASE_URL");
    }
    cmd.envs(vars);
    cmd.env(DIRECT_SESSION_SOCK_VAR, sock);
    cmd
}

fn build_login_shell_command(shell: Option<&OsStr>) -> Command {
    let shell_path = shell
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| OsStr::new("/bin/sh"));
    let base = Path::new(shell_path)
        .file_name()
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| OsStr::new("sh"));
    let mut arg0 = OsString::from("-");
    arg0.push(base);
    let mut cmd = Command::new(shell_path);
    cmd.arg0(arg0);
    cmd
}

fn build_sftp_command(raw_cmd: &OsStr, candidates: &[&str]) -> Option<Command> {
    let text = raw_cmd.to_str()?.trim();
    if text.is_empty() || text.contains([';', '|', '&', '`', '$', '<', '>', '\n', '\r']) {
        return None;
    }
    let mut parts = text.split_whitespace();
    let first = parts.next()?;
    let is_internal = first == "internal-sftp";
    let is_sftp_bin = Path::new(first).file_name().and_then(OsStr::to_str) == Some("sftp-server");
    if !is_internal && !is_sftp_bin {
        return None;
    }
    let server = if is_sftp_bin && is_executable(Path::new(first)) {
        PathBuf::from(first)
    } else {
        find_sftp_server(candidates)?
    };
    let mut cmd = Command::new(server);
    cmd.args(parts);
    Some(cmd)
}

fn find_sftp_server(candidates: &[&str]) -> Option<PathBuf> {
    candidates
        .iter()
        .map(Path::new)
        .find(|p| is_executable(p))
        .map(Path::to_path_buf)
}

fn is_executable(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|m| m.is_file() && (m.permissions().mode() & 0o111) != 0)
}

/// Sends `SIGTERM` to any own-UID `~/.opencode/desktop-ssh/*/opencode serve`
/// processes so `OpenCode` Desktop reconnects and inherits fresh RAM-only secrets.
pub(crate) fn refresh_stale_opencode_desktop_services(home: &Path) -> usize {
    let caller_uid = rustix::process::getuid().as_raw();
    let self_pid = std::process::id();
    let mut signalled = 0;
    for pid in find_stale_opencode_desktop_pids(Path::new(PROC_ROOT), home, caller_uid, self_pid) {
        if let Ok(raw_pid) = i32::try_from(pid)
            && let Some(rpid) = rustix::process::Pid::from_raw(raw_pid)
            && rustix::process::kill_process(rpid, rustix::process::Signal::TERM).is_ok()
        {
            signalled += 1;
        }
    }
    signalled
}

fn find_stale_opencode_desktop_pids(
    proc_root: &Path,
    home: &Path,
    caller_uid: u32,
    self_pid: u32,
) -> Vec<u32> {
    let Ok(entries) = fs::read_dir(proc_root) else {
        return Vec::new();
    };
    let mut pids = Vec::new();
    for entry in entries.flatten() {
        let Some(pid) = entry.file_name().to_str().and_then(|s| s.parse::<u32>().ok()) else {
            continue;
        };
        if pid <= 1 || pid == self_pid {
            continue;
        }
        let dir = entry.path();
        if !fs::metadata(&dir).is_ok_and(|m| m.uid() == caller_uid) {
            continue;
        }
        let Ok(cmdline) = fs::read(dir.join("cmdline")) else {
            continue;
        };
        if is_opencode_desktop_service_cmdline(&cmdline, home) {
            pids.push(pid);
        }
    }
    pids
}

fn is_opencode_desktop_service_cmdline(cmdline: &[u8], home: &Path) -> bool {
    let mut parts = cmdline.split(|&b| b == 0).filter(|s| !s.is_empty());
    let Some(first) = parts.next() else {
        return false;
    };
    let mut prefix = home.join(".opencode/desktop-ssh").into_os_string();
    prefix.push("/");
    let prefix_bytes = prefix.as_bytes();
    let Some(tail) = first.strip_prefix(prefix_bytes) else {
        return false;
    };
    let has_opencode = tail.windows(b"opencode".len()).any(|w| w == b"opencode");
    let has_serve = parts.any(|arg| arg == b"serve");
    has_opencode && has_serve
}

#[cfg(test)]
#[path = "direct_ssh_wrap_tests.rs"]
mod tests;
