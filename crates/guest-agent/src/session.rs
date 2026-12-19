//! The providers' keys in the user's sessions (ADR 0011). The agent keeps them in
//! memory and hands them out on a socket in `/run` that only the user (and root)
//! can open. The user's login shell is this binary as the session shell: it asks
//! for the keys, sets them and runs bash with its own arguments, so every ssh
//! session — terminals and commands alike — has them. No file holds a key.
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
use crate::system::{account, cmd};

/// The name this binary runs as when it is a login shell.
pub const SHELL_NAME: &str = "session-shell";
const SHELL: &str = "/usr/lib/guest-agent/session-shell";
const SHELLS: &str = "/etc/shells";
const SOCKET_DIR: &str = "/run/guest-agent";
const SOCKET: &str = "/run/guest-agent/session.sock";
const BASH: &str = "/bin/bash";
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
    fs::set_permissions(SOCKET_DIR, fs::Permissions::from_mode(0o755))?;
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

/// Makes the session shell the user's login shell; nothing changes when it is.
pub fn make_login_shell(user: &str) -> Result<()> {
    let exe = std::env::current_exe().context("find the agent's binary")?;
    if fs::read_link(SHELL).ok().as_deref() != Some(exe.as_path()) {
        fs::create_dir_all(Path::new(SHELL).parent().unwrap_or(Path::new("/")))?;
        let _ = fs::remove_file(SHELL);
        symlink(&exe, SHELL)?;
    }
    let shells = fs::read_to_string(SHELLS).unwrap_or_default();
    if !shells.lines().any(|l| l.trim() == SHELL) {
        let mut f = fs::OpenOptions::new().append(true).create(true).open(SHELLS)?;
        writeln!(f, "{SHELL}")?;
    }
    let passwd = fs::read_to_string("/etc/passwd")?;
    let current = passwd.lines().find_map(|l| {
        let f: Vec<&str> = l.split(':').collect();
        (f.len() >= 7 && f[0] == user).then(|| f[6].to_owned())
    });
    if current.as_deref() != Some(SHELL) {
        cmd("usermod", &["-s", SHELL, user])?;
    }
    Ok(())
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

/// The session shell: the keys from the agent (none when it does not answer),
/// then bash with this shell's arguments, a login shell when this is one.
pub fn shell() -> anyhow::Error {
    let mut args = std::env::args_os();
    let login = args.next().is_some_and(|a| a.to_string_lossy().starts_with('-'));
    let rest: Vec<OsString> = args.collect();
    let mut cmd = Command::new(BASH);
    cmd.arg0(if login { "-bash" } else { "bash" })
        .args(rest)
        .env("SHELL", BASH);
    let current_term = std::env::var_os("TERM");
    if let Some(term) = normalized_term(std::io::stdin().is_terminal(), current_term.as_deref()) {
        cmd.env("TERM", term);
    }
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let current_path = std::env::var_os("PATH");
    if let Some(path) = augmented_path(home.as_deref(), current_path.as_deref()) {
        cmd.env("PATH", path);
    }
    let err = cmd.envs(ask()).exec();
    anyhow::Error::new(err).context("run bash")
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
#[allow(clippy::unwrap_used, reason = "tests fail by panicking")]
mod tests {
    use super::*;

    #[test]
    fn host_tools_dir_is_appended_last_when_present_and_omitted_when_absent() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        let local_bin = home.join(".local/bin");
        let host_tools = tmp.path().join("host-tools/bin");
        fs::create_dir_all(&local_bin).unwrap();

        let base = OsStr::new("/usr/bin:/bin");
        // Absent host_tools: only user bin prepended.
        let without = augmented_path_with(Some(&home), Some(base), Some(&host_tools)).unwrap();
        let parts: Vec<PathBuf> = std::env::split_paths(&without).collect();
        assert_eq!(
            parts,
            vec![
                local_bin.clone(),
                PathBuf::from("/usr/bin"),
                PathBuf::from("/bin")
            ]
        );
        assert!(augmented_path_with(None, Some(base), Some(&host_tools)).is_none());

        // Present host_tools: appended at the very end, preserving native Linux precedence.
        fs::create_dir_all(&host_tools).unwrap();
        let with = augmented_path_with(Some(&home), Some(base), Some(&host_tools)).unwrap();
        let parts: Vec<PathBuf> = std::env::split_paths(&with).collect();
        assert_eq!(
            parts,
            vec![
                local_bin,
                PathBuf::from("/usr/bin"),
                PathBuf::from("/bin"),
                host_tools.clone()
            ]
        );

        // Already present in PATH: not duplicated.
        let already = std::env::join_paths([Path::new("/usr/bin"), host_tools.as_path()]).unwrap();
        assert!(augmented_path_with(None, Some(&already), Some(&host_tools)).is_none());
    }
}
