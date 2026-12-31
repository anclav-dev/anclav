//! RAM-only session secret delivery (`session.sock`) and `direct-exec` launcher
//! for `DirectHost` VPS profiles (ADR 0032). Zero real secrets ever touch VPS disk.

use std::ffi::{OsStr, OsString};
use std::fmt::Write as _;
use std::fs;
use std::io::{ErrorKind, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use anclav_domain::SecretVar;
use anyhow::{Context, Result, bail};
use zeroize::Zeroizing;

use crate::direct_daemon::DirectConfig;
use crate::direct_tools::{HOST_TOOLS_BIN_REL, LOCAL_BIN_REL};

pub const SESSION_SOCKET: &str = "session.sock";
pub const DIRECT_SESSION_SOCK_VAR: &str = "DIRECT_SESSION_SOCK";
pub const LEGACY_DIRECT_SESSION_SOCK_VAR: &str = "ANCLAV_DIRECT_SESSION_SOCK";
pub const DIRECT_PROXY_TOKEN_VAR: &str = "ANCLAV_DIRECT_PROXY_TOKEN";
pub const PROXY_ANTHROPIC_VAR: &str = "ANCLAV_PROXY_ANTHROPIC";
pub const PROXY_OPENAI_VAR: &str = "ANCLAV_PROXY_OPENAI";

const PRIVATE_SOCKET: u32 = 0o600;
const SERVE_WRITE_TIMEOUT: Duration = Duration::from_millis(500);
const ASK_TIMEOUT: Duration = Duration::from_millis(500);
const MAX_SESSION_BYTES: u64 = 256 * 1024;
const DIRECT_EXEC_USAGE: &str = "usage: anclav-remote direct-exec [--socket <path>] -- <binary> [args...]";

/// RAM-only session secrets held by `direct_daemon` (never written to disk).
#[derive(Debug, Default)]
pub struct DirectSecrets {
    pub proxy_anthropic: bool,
    pub proxy_openai: bool,
    pub vars: Vec<SecretVar>,
}

impl DirectSecrets {
    /// Extracts optional validated hex `ANCLAV_DIRECT_PROXY_TOKEN`, updates
    /// Anthropic/OpenAI proxy markers, and replaces RAM-only `vars` with all remaining secrets.
    /// Returns `(rotated_token, changed)` where `changed` is true when any secret or proxy flag changed.
    pub(crate) fn apply_control(&mut self, secrets: Vec<SecretVar>) -> (Option<String>, bool) {
        let mut rotated_token = None;
        let (mut proxy_anthropic, mut proxy_openai) = (false, false);
        let mut vars = Vec::new();
        for s in secrets {
            match s.name.as_str() {
                DIRECT_PROXY_TOKEN_VAR => {
                    let val = s.value.expose();
                    if !val.is_empty() && val.bytes().all(|b| b.is_ascii_hexdigit()) {
                        rotated_token = Some(val.to_owned());
                    }
                }
                PROXY_ANTHROPIC_VAR => proxy_anthropic = s.value.expose() == "1",
                PROXY_OPENAI_VAR => proxy_openai = s.value.expose() == "1",
                _ => vars.push(s),
            }
        }
        let changed =
            self.proxy_anthropic != proxy_anthropic || self.proxy_openai != proxy_openai || self.vars != vars;
        self.proxy_anthropic = proxy_anthropic;
        self.proxy_openai = proxy_openai;
        self.vars = vars;
        (rotated_token, changed)
    }

    #[cfg(test)]
    pub fn update_from_control(&mut self, secrets: Vec<SecretVar>) -> Option<String> {
        self.apply_control(secrets).0
    }
}

/// Binds `<run_dir>/session.sock` (`0o600`) and serves `NAME=VALUE\n` lines until `stop`.
pub fn spawn_session_socket(
    run_dir: &Path,
    cfg: Arc<Mutex<DirectConfig>>,
    secrets: Arc<Mutex<DirectSecrets>>,
    proxy_port: u16,
    stop: Arc<AtomicBool>,
) -> Result<PathBuf> {
    let path = run_dir.join(SESSION_SOCKET);
    let _ = fs::remove_file(&path);
    let listener = UnixListener::bind(&path).context("bind session.sock")?;
    fs::set_permissions(&path, fs::Permissions::from_mode(PRIVATE_SOCKET))?;
    listener.set_nonblocking(true)?;
    let cleanup = path.clone();
    thread::Builder::new()
        .name("direct-session".into())
        .spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        if stream.set_nonblocking(false).is_err() {
                            continue;
                        }
                        let _ = stream.set_write_timeout(Some(SERVE_WRITE_TIMEOUT));
                        let payload = format_session_lines(&cfg, &secrets, proxy_port);
                        let _ = stream.write_all(payload.as_bytes());
                    }
                    Err(e) if e.kind() == ErrorKind::WouldBlock => thread::sleep(Duration::from_millis(20)),
                    Err(_) => break,
                }
            }
            let _ = fs::remove_file(&cleanup);
        })
        .context("spawn session socket thread")?;
    Ok(path)
}

fn format_session_lines(
    cfg: &Mutex<DirectConfig>,
    secrets: &Mutex<DirectSecrets>,
    proxy_port: u16,
) -> Zeroizing<String> {
    let (proxy_token, env_vars) = {
        let g = cfg.lock().unwrap_or_else(PoisonError::into_inner);
        (g.proxy_token.clone(), g.environment.clone())
    };
    let sec = secrets.lock().unwrap_or_else(PoisonError::into_inner);
    let mut out = Zeroizing::new(String::new());
    if !proxy_token.is_empty() {
        if sec.proxy_anthropic {
            let _ = writeln!(out, "ANTHROPIC_BASE_URL=http://127.0.0.1:{proxy_port}/anthropic");
            let _ = writeln!(out, "ANTHROPIC_API_KEY=sk-local-{proxy_token}");
        }
        if sec.proxy_openai {
            let _ = writeln!(out, "OPENAI_BASE_URL=http://127.0.0.1:{proxy_port}/openai/v1");
            let _ = writeln!(out, "OPENAI_API_KEY=sk-local-{proxy_token}");
            let _ = writeln!(out, "CODEX_API_KEY=sk-local-{proxy_token}");
        }
    }
    for var in &env_vars {
        push_env_line(&mut out, var.name(), var.value());
    }
    for var in &sec.vars {
        push_env_line(&mut out, &var.name, var.value.expose());
    }
    out
}

fn push_env_line(out: &mut String, name: &str, value: &str) {
    if is_valid_env_name(name) && !value.contains(['\n', '\r', '\0']) {
        let _ = writeln!(out, "{name}={value}");
    }
}

fn is_valid_env_name(name: &str) -> bool {
    let b = name.as_bytes();
    !b.is_empty() && !b[0].is_ascii_digit() && b.iter().all(|c| c.is_ascii_alphanumeric() || *c == b'_')
}

/// Runs `anclav-remote direct-exec [--socket <path>] -- <binary> [args...]`.
pub fn run_direct_exec(args: &[String]) -> Result<()> {
    let (socket_arg, binary, cmd_args) = parse_direct_exec_args(args)?;
    let (connected, vars) = socket_arg
        .or_else(|| env_path(DIRECT_SESSION_SOCK_VAR))
        .or_else(|| env_path(LEGACY_DIRECT_SESSION_SOCK_VAR))
        .or_else(discover_session_socket)
        .map_or((false, Vec::new()), |sock| ask_socket(&sock));
    let mut cmd = Command::new(binary);
    cmd.args(cmd_args);
    let home = std::env::var_os("HOME").map(PathBuf::from);
    if let Some(path) = augmented_path(home.as_deref(), std::env::var_os("PATH").as_deref()) {
        cmd.env("PATH", path);
    }
    if connected {
        strip_stale_proxy_env(&mut cmd, &vars, "ANTHROPIC_API_KEY", "ANTHROPIC_BASE_URL");
        strip_stale_proxy_env(&mut cmd, &vars, "OPENAI_API_KEY", "OPENAI_BASE_URL");
        strip_stale_proxy_env(&mut cmd, &vars, "CODEX_API_KEY", "OPENAI_BASE_URL");
    }
    cmd.envs(vars);
    Err(anyhow::Error::new(cmd.exec()).context(format!("exec {binary}")))
}

fn env_path(var: &str) -> Option<PathBuf> {
    std::env::var_os(var)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

pub(crate) fn strip_stale_proxy_env(
    cmd: &mut Command,
    vars: &[(String, String)],
    key_var: &str,
    url_var: &str,
) {
    if vars.iter().any(|(n, _)| n == key_var) {
        return;
    }
    let Ok(current_key) = std::env::var(key_var) else {
        return;
    };
    let current_url = std::env::var(url_var).ok();
    if is_managed_proxy_env(&current_key, current_url.as_deref()) {
        cmd.env_remove(key_var);
        if current_url.as_deref().is_some_and(is_loopback_proxy_url) {
            cmd.env_remove(url_var);
        }
    }
}

pub(crate) fn is_managed_proxy_env(key_val: &str, url_val: Option<&str>) -> bool {
    if key_val.starts_with("anclav-proxy-") {
        return true;
    }
    let Some(suffix) = key_val.strip_prefix("sk-local-") else {
        return false;
    };
    let is_hex_token = suffix.len() >= 32
        && suffix
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'));
    is_hex_token || url_val.is_some_and(is_loopback_proxy_url)
}

fn is_loopback_proxy_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("http://127.0.0.1:") else {
        return false;
    };
    let Some((port_str, path)) = rest.split_once('/') else {
        return false;
    };
    port_str.parse::<u16>().is_ok_and(|p| p > 0) && matches!(path, "anthropic" | "openai/v1")
}

pub(crate) fn parse_direct_exec_args(args: &[String]) -> Result<(Option<PathBuf>, &str, &[String])> {
    let mut socket = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--socket" => {
                let Some(val) = args.get(i + 1) else {
                    bail!("{DIRECT_EXEC_USAGE}");
                };
                socket = Some(PathBuf::from(val));
                i += 2;
            }
            "--" => {
                let Some((bin, bin_args)) = args[i + 1..].split_first() else {
                    bail!("{DIRECT_EXEC_USAGE}");
                };
                return Ok((socket, bin.as_str(), bin_args));
            }
            _ => bail!("{DIRECT_EXEC_USAGE}"),
        }
    }
    bail!("{DIRECT_EXEC_USAGE}")
}

fn discover_session_socket() -> Option<PathBuf> {
    let run_root = crate::system::runtime_dir().ok()?.join("anclav/run");
    for entry in fs::read_dir(run_root).ok()?.flatten() {
        let candidate = entry.path().join(SESSION_SOCKET);
        if candidate.exists() {
            return Some(candidate);
        }
    }
    None
}

pub(crate) fn ask_socket(path: &Path) -> (bool, Vec<(String, String)>) {
    let Ok(stream) = UnixStream::connect(path) else {
        return (false, Vec::new());
    };
    let _ = stream.set_read_timeout(Some(ASK_TIMEOUT));
    let mut text = Zeroizing::new(String::new());
    if stream.take(MAX_SESSION_BYTES).read_to_string(&mut text).is_err() {
        return (false, Vec::new());
    }
    let vars = text
        .lines()
        .filter_map(|l| l.split_once('='))
        .filter(|(n, v)| is_valid_env_name(n) && !v.contains('\0'))
        .map(|(n, v)| (n.to_owned(), v.to_owned()))
        .collect();
    (true, vars)
}

pub(crate) fn augmented_path(home: Option<&Path>, current: Option<&OsStr>) -> Option<OsString> {
    let existing: Vec<PathBuf> = current
        .map(|p| {
            std::env::split_paths(p)
                .filter(|d| !d.as_os_str().is_empty())
                .collect()
        })
        .unwrap_or_default();
    let (mut dirs, mut changed) = (Vec::new(), false);
    let home = home.filter(|p| !p.as_os_str().is_empty());
    if let Some(h) = home {
        let local_bin = h.join(LOCAL_BIN_REL);
        if !existing.contains(&local_bin) {
            dirs.push(local_bin);
            changed = true;
        }
    }
    dirs.extend(existing);
    if let Some(h) = home {
        let host_tools = h.join(HOST_TOOLS_BIN_REL);
        if !dirs.iter().any(|p| p == &host_tools) {
            dirs.push(host_tools);
            changed = true;
        }
    }
    changed.then(|| std::env::join_paths(dirs).ok()).flatten()
}
