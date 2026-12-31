//! The providers' keys in the user's sessions (ADR 0011). The agent keeps them in
//! memory and hands them out on a socket in `/run` that only the user (and root)
//! can open. sshd invokes this binary via `ForceCommand` (`session-shell`) while
//! `/etc/passwd` keeps standard `/bin/bash`: it asks for the keys, sets them, and
//! execs bash (or `sftp-server` for SFTP), so every ssh session — interactive,
//! command, and SFTP alike — runs cleanly with no key on disk.
//! Asking is also how the agent learns of each session (`activity`).

use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{ErrorKind, IsTerminal, Read, Write};
use std::os::unix::fs::{PermissionsExt, chown, symlink};
use std::os::unix::net::{UnixListener, UnixStream};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, PoisonError, RwLock};
use std::time::Duration;

use anclav_domain::SecretVar;
use anyhow::{Context, Result};

use crate::activity::Activity;
use crate::rules::{
    SESSION_SHELL as SHELL, SSHD_CONFIG_DIR, SSHD_DIR_MODE, SSHD_FILE_MODE, SSHD_LOGIN_FILE,
    SSHD_LOGIN_TEXT,
};
use crate::system::{account, cmd, write_if_changed};

/// The name this binary runs as when invoked via sshd `ForceCommand`.
pub const SHELL_NAME: &str = "session-shell";
const SHELLS: &str = "/etc/shells";
const SOCKET_DIR: &str = "/run/guest-agent";
const SOCKET: &str = "/run/guest-agent/session.sock";
const TRAVERSE_MODE: u32 = 0o711;
const BASH: &str = "/bin/bash";
const SFTP_SERVER_CANDIDATES: &[&str] = &[
    "/usr/lib/openssh/sftp-server",
    "/usr/libexec/openssh/sftp-server",
    "/usr/lib/sftp-server",
    "/usr/libexec/sftp-server",
];
/// Normalized terminal type for guest PTY sessions (avoids host terminal leaks
/// such as `xterm-ghostty`/`xterm-kitty`/`wezterm` and broken guest terminfo).
const GUEST_TERM: &str = "xterm-256color";
/// User-local bin directories prepended to `PATH` when present so non-interactive
/// SSH exec commands find user-installed tools.
const USER_BIN_DIRS: [&str; 3] = [".local/bin", ".cargo/bin", ".npm-global/bin"];
/// A session waits this long for the agent at most, then starts without keys.
const ASK_TIMEOUT: Duration = Duration::from_secs(2);
/// Bound each session socket write so a stalled client cannot block the accept loop.
const SERVE_WRITE_TIMEOUT: Duration = Duration::from_millis(500);

/// The keys of new sessions, in memory only.
#[derive(Debug, Default)]
pub struct Keys(RwLock<Vec<SecretVar>>);

impl Keys {
    pub fn new(keys: Vec<SecretVar>) -> Arc<Self> {
        Arc::new(Self(RwLock::new(keys)))
    }

    pub fn replace(&self, keys: Vec<SecretVar>) {
        *self.0.write().unwrap_or_else(PoisonError::into_inner) = keys;
    }

    fn lines(&self) -> String {
        let keys = self.0.read().unwrap_or_else(PoisonError::into_inner);
        keys.iter().fold(String::new(), |mut s, k| {
            s.push_str(&k.name);
            s.push('=');
            s.push_str(k.value.expose());
            s.push('\n');
            s
        })
    }
}

/// Hands the keys to the user's sessions from a thread, each counted as in use
/// while its shell runs; returns once it listens.
pub fn serve(keys: Arc<Keys>, user: &str, activity: Arc<Activity>) -> Result<()> {
    let (uid, gid, _) = account(user)?;
    fs::create_dir_all(SOCKET_DIR)?;
    fs::set_permissions(SOCKET_DIR, fs::Permissions::from_mode(TRAVERSE_MODE))?;
    match fs::remove_file(SOCKET) {
        Err(e) if e.kind() != ErrorKind::NotFound => return Err(e.into()),
        _ => {}
    }
    let listener = UnixListener::bind(SOCKET).context("listen for sessions")?;
    // Only the user can connect (and root); the kernel checks it.
    chown(SOCKET, Some(uid), Some(gid))?;
    fs::set_permissions(SOCKET, fs::Permissions::from_mode(0o600))?;
    std::thread::Builder::new()
        .name("sessions".into())
        .spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let _ = stream.set_write_timeout(Some(SERVE_WRITE_TIMEOUT));
                // Followed before it is answered: the shell waits for its keys,
                // so it is still the process that asked.
                activity.session(&stream);
                let _ = stream.write_all(keys.lines().as_bytes());
            }
        })?;
    Ok(())
}

/// Wires sshd `ForceCommand` to the session shell while keeping standard
/// `/bin/bash` in `/etc/passwd` and removing any legacy entry from `/etc/shells`.
pub fn make_login_shell(user: &str) -> Result<()> {
    let exe = std::env::current_exe().context("find the agent's binary")?;
    let shell_dir = Path::new(SHELL).parent().unwrap_or(Path::new("/"));
    fs::create_dir_all(shell_dir)?;
    fs::set_permissions(shell_dir, fs::Permissions::from_mode(TRAVERSE_MODE))?;
    if fs::read_link(SHELL).ok().as_deref() != Some(exe.as_path()) {
        let _ = fs::remove_file(SHELL);
        symlink(&exe, SHELL)?;
    }
    if let Ok(shells) = fs::read_to_string(SHELLS)
        && let Some(cleaned) = remove_shell_entry(&shells, SHELL)
    {
        write_if_changed(Path::new(SHELLS), &cleaned)?;
    }
    let passwd = fs::read_to_string("/etc/passwd")?;
    let current = passwd.lines().find_map(|l| {
        let f: Vec<&str> = l.split(':').collect();
        (f.len() >= 7 && f[0] == user).then(|| f[6].to_owned())
    });
    if current.as_deref() != Some(BASH) {
        cmd("usermod", &["-s", BASH, user])?;
    }
    ensure_sshd_login_conf()
}

fn ensure_sshd_login_conf() -> Result<()> {
    let dir = Path::new(SSHD_CONFIG_DIR);
    fs::create_dir_all(dir)?;
    fs::set_permissions(dir, fs::Permissions::from_mode(SSHD_DIR_MODE))?;
    let file = Path::new(SSHD_LOGIN_FILE);
    write_if_changed(file, SSHD_LOGIN_TEXT)?;
    fs::set_permissions(file, fs::Permissions::from_mode(SSHD_FILE_MODE))?;
    Ok(())
}

fn remove_shell_entry(content: &str, entry: &str) -> Option<String> {
    if !content.lines().any(|l| l.trim() == entry) {
        return None;
    }
    let mut out = String::new();
    for line in content.lines() {
        if line.trim() != entry {
            out.push_str(line);
            out.push('\n');
        }
    }
    Some(out)
}

fn normalized_term(is_tty: bool, current: Option<&OsStr>) -> Option<&'static str> {
    if is_tty {
        return Some(GUEST_TERM);
    }
    match current.and_then(OsStr::to_str) {
        Some("" | "dumb") | None => None,
        Some(_) => Some(GUEST_TERM),
    }
}

fn augmented_path(home: Option<&Path>, current: Option<&OsStr>) -> Option<OsString> {
    let tools = crate::host_build_hook::launchers_dir();
    augmented_path_with(home, current, Some(&tools))
}

fn augmented_path_with(
    home: Option<&Path>,
    current: Option<&OsStr>,
    host_tools: Option<&Path>,
) -> Option<OsString> {
    let existing: Vec<PathBuf> = current
        .map(|p| {
            std::env::split_paths(p)
                .filter(|d| !d.as_os_str().is_empty())
                .collect()
        })
        .unwrap_or_default();
    let mut dirs = Vec::new();
    let mut changed = false;
    if let Some(home) = home.filter(|p| !p.as_os_str().is_empty()) {
        for rel in USER_BIN_DIRS {
            let candidate = home.join(rel);
            if candidate.is_dir() && !existing.contains(&candidate) {
                dirs.push(candidate);
                changed = true;
            }
        }
    }
    dirs.extend(existing);
    if let Some(tools) = host_tools
        && tools.is_dir()
        && !dirs.iter().any(|p| p == tools)
    {
        dirs.push(tools.to_path_buf());
        changed = true;
    }
    if !changed {
        return None;
    }
    std::env::join_paths(dirs).ok()
}

#[derive(Debug, PartialEq, Eq)]
struct ShellPlan {
    program: PathBuf,
    arg0: Option<OsString>,
    args: Vec<OsString>,
}

fn plan_shell_exec(
    argv0: Option<&OsStr>,
    rest: &[OsString],
    original_cmd: Option<&OsStr>,
    sftp_candidates: &[&str],
) -> ShellPlan {
    if let Some(raw_cmd) = original_cmd {
        if let Some(sftp) = plan_sftp_exec(raw_cmd, sftp_candidates) {
            return sftp;
        }
        return ShellPlan {
            program: PathBuf::from(BASH),
            arg0: Some(OsString::from("bash")),
            args: vec![OsString::from("-c"), raw_cmd.to_os_string()],
        };
    }
    if rest.is_empty() {
        return ShellPlan {
            program: PathBuf::from(BASH),
            arg0: Some(OsString::from("-bash")),
            args: Vec::new(),
        };
    }
    let login = argv0.is_some_and(|a| a.to_string_lossy().starts_with('-'));
    ShellPlan {
        program: PathBuf::from(BASH),
        arg0: Some(OsString::from(if login { "-bash" } else { "bash" })),
        args: rest.to_vec(),
    }
}

fn plan_sftp_exec(raw_cmd: &OsStr, candidates: &[&str]) -> Option<ShellPlan> {
    let text = raw_cmd.to_str()?.trim();
    if text.is_empty()
        || text.contains([
            ';', '|', '&', '`', '$', '<', '>', '\n', '\r', '\'', '"', '\\', '(', ')', '*', '?', '[',
            '~', '#',
        ])
    {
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
    Some(ShellPlan {
        program: server,
        arg0: None,
        args: parts.map(OsString::from).collect(),
    })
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

fn command_for_plan(
    plan: &ShellPlan,
    is_tty: bool,
    current_term: Option<&OsStr>,
    path: Option<&OsStr>,
    secrets: Vec<(String, String)>,
) -> Command {
    let mut cmd = Command::new(&plan.program);
    if let Some(arg0) = &plan.arg0 {
        cmd.arg0(arg0);
    }
    cmd.args(&plan.args)
        .env_remove("SSH_ORIGINAL_COMMAND")
        .env_remove("SHLVL")
        .env("SHELL", BASH);
    if let Some(term) = normalized_term(is_tty, current_term) {
        cmd.env("TERM", term);
    }
    if let Some(path) = path {
        cmd.env("PATH", path);
    }
    cmd.envs(secrets);
    cmd
}

/// The session shell: the keys from the agent (none when it does not answer),
/// then `sftp-server` or bash according to `SSH_ORIGINAL_COMMAND` / argv.
pub fn shell() -> anyhow::Error {
    let mut args = std::env::args_os();
    let argv0 = args.next();
    let rest: Vec<OsString> = args.collect();
    let original_cmd = std::env::var_os("SSH_ORIGINAL_COMMAND");
    let plan = plan_shell_exec(
        argv0.as_deref(),
        &rest,
        original_cmd.as_deref(),
        SFTP_SERVER_CANDIDATES,
    );
    let current_term = std::env::var_os("TERM");
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let current_path = std::env::var_os("PATH");
    let path = augmented_path(home.as_deref(), current_path.as_deref());
    let mut cmd = command_for_plan(
        &plan,
        std::io::stdin().is_terminal(),
        current_term.as_deref(),
        path.as_deref(),
        ask(),
    );
    let err = cmd.exec();
    anyhow::Error::new(err).context("exec session target")
}

fn ask() -> Vec<(String, String)> {
    let Ok(mut stream) = UnixStream::connect(SOCKET) else {
        return Vec::new();
    };
    let _ = stream.set_read_timeout(Some(ASK_TIMEOUT));
    let mut text = String::new();
    if stream.read_to_string(&mut text).is_err() {
        return Vec::new();
    }
    text.lines()
        .filter_map(|l| l.split_once('='))
        .filter(|(n, _)| {
            !n.is_empty()
                && n.bytes()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
        })
        .map(|(n, v)| (n.to_owned(), v.to_owned()))
        .collect()
}

#[cfg(test)]
#[path = "session_tests.rs"]
mod tests;
