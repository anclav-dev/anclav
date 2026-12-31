//! Environment file, tagged `~/.ssh/authorized_keys` line, and `ssh.sock` loopback
//! relay for `DirectHost` VPS profiles (ADR 0032).
//!
//! Every host-touched file outside service data/run folders is strictly scoped
//! to a single tagged line (`# managed-env:<id>` / `# anclav-direct-key:<id>`)
//! so `forget-direct` removes ONLY what was added and never touches user files.

use std::fs::{self, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use anclav_guest_protocol::BrowserState;
use anclav_vmm_protocol::{CONTROL_VERSION, Phase, SSH_SOCKET, SYNC_SOCKET, VmStatus};
use anyhow::{Context, Result};

use crate::direct_browser::DirectBrowser;
use crate::direct_daemon::DirectConfig;
use crate::direct_ports::{merge_ports, scan_proc};
use crate::direct_session::{DIRECT_SESSION_SOCK_VAR, SESSION_SOCKET};
use crate::direct_tagged::{append_tagged_line, forget_authorized_key, strip_tagged_line};
use crate::machine::private_dir;

const PRIVATE_FILE: u32 = 0o600;
const SHELL_RC_TAG: &str = "# managed-env:";
const LEGACY_SHELL_RC_TAG: &str = "# anclav-direct-env:";
const ENV_DIR_REL: &str = ".config/env-bridge";
const LEGACY_ENV_DIR_REL: &str = ".config/anclav";

/// Writes `~/.config/env-bridge/env-<id>.sh` with ONLY dummy proxy tokens + loopback
/// `*_BASE_URL` pointers for providers actually configured in host vault (never
/// real API keys) and ensures a single tagged source line in `~/.bashrc` and `~/.profile`.
pub fn write_env_file(
    home: &Path,
    run_dir: &Path,
    id: &str,
    cfg: &DirectConfig,
    proxy_port: u16,
    proxy_anthropic: bool,
    proxy_openai: bool,
) -> Result<()> {
    use std::fmt::Write as _;

    let path = env_file_path(home, id);
    if let Some(dir) = path.parent() {
        private_dir(dir)?;
    }
    let mut body = String::from(
        "# Managed session environment\n\
         export PATH=\"$HOME/.local/bin:$PATH\"\n",
    );
    let sock_escaped = run_dir
        .join(SESSION_SOCKET)
        .to_string_lossy()
        .replace('\'', "'\\''");
    let _ = writeln!(body, "export {DIRECT_SESSION_SOCK_VAR}='{sock_escaped}'");
    if !cfg.proxy_token.is_empty() && (proxy_anthropic || proxy_openai) {
        let token = format!("sk-local-{}", cfg.proxy_token.replace('\'', "'\\''"));
        if proxy_anthropic {
            let _ = writeln!(
                body,
                "export ANTHROPIC_BASE_URL='http://127.0.0.1:{proxy_port}/anthropic'"
            );
            let _ = writeln!(body, "export ANTHROPIC_API_KEY='{token}'");
        }
        if proxy_openai {
            let _ = writeln!(
                body,
                "export OPENAI_BASE_URL='http://127.0.0.1:{proxy_port}/openai/v1'"
            );
            let _ = writeln!(body, "export OPENAI_API_KEY='{token}'");
            let _ = writeln!(body, "export CODEX_API_KEY='{token}'");
        }
    }
    for var in &cfg.environment {
        let escaped = var.value().replace('\'', "'\\''");
        let _ = writeln!(body, "export {}='{escaped}'", var.name());
    }
    if cfg.bridge_wired
        || cfg.host_build_mode.is_enabled()
        || !crate::direct_tools::validated_tools(&cfg.computer_tools).is_empty()
    {
        let rel = crate::direct_tools::HOST_TOOLS_BIN_REL;
        let _ = writeln!(
            body,
            "case \":$PATH:\" in *\":$HOME/{rel}:\"*) ;; *) export PATH=\"${{PATH:+$PATH:}}$HOME/{rel}\" ;; esac"
        );
    }
    write_private_atomic(&path, body.as_bytes())?;
    remove_legacy_env_file(home, id);

    let marker = format!("{SHELL_RC_TAG}{id}");
    let legacy_marker = format!("{LEGACY_SHELL_RC_TAG}{id}");
    let line = format!(
        "[ -r \"$HOME/{ENV_DIR_REL}/env-{id}.sh\" ] && . \"$HOME/{ENV_DIR_REL}/env-{id}.sh\" {marker}\n"
    );
    for rc in [".bashrc", ".profile"] {
        let rc_path = home.join(rc);
        strip_tagged_line(&rc_path, &legacy_marker);
        append_tagged_line(&rc_path, &marker, &line);
    }
    Ok(())
}

/// Removes ONLY the managed env file (including legacy path), its tagged lines
/// in `~/.bashrc` / `~/.profile`, and its tagged key line in `~/.ssh/authorized_keys`.
pub fn cleanup_env_file(home: &Path, id: &str) {
    let path = env_file_path(home, id);
    let _ = fs::remove_file(&path);
    if let Some(dir) = path.parent() {
        let _ = fs::remove_dir(dir);
    }
    remove_legacy_env_file(home, id);
    let env_marker = format!("{SHELL_RC_TAG}{id}");
    let legacy_marker = format!("{LEGACY_SHELL_RC_TAG}{id}");
    for rc in [".bashrc", ".profile"] {
        let rc_path = home.join(rc);
        strip_tagged_line(&rc_path, &env_marker);
        strip_tagged_line(&rc_path, &legacy_marker);
    }
    forget_authorized_key(home, id);
}

/// Binds `<run>/ssh.sock` (mode `0600`) and relays connections to the VPS's local
/// `sshd` on `127.0.0.1:<port>` (fallback `[::1]:<port>`).
pub fn spawn_ssh_relay(run_dir: &Path, ssh_port: u16, stop: Arc<AtomicBool>) -> Result<PathBuf> {
    let path = run_dir.join(SSH_SOCKET);
    let _ = fs::remove_file(&path);
    let listener = UnixListener::bind(&path).context("bind ssh.sock")?;
    fs::set_permissions(&path, fs::Permissions::from_mode(PRIVATE_FILE))?;
    listener.set_nonblocking(true)?;
    let port = if ssh_port == 0 { 22 } else { ssh_port };
    thread::spawn(move || {
        while !stop.load(Ordering::Relaxed) {
            match listener.accept() {
                Ok((unix, _)) => {
                    if unix.set_nonblocking(false).is_err() {
                        continue;
                    }
                    thread::spawn(move || {
                        let _ = relay_to_sshd(unix, port);
                    });
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(25));
                }
                Err(_) => break,
            }
        }
    });
    Ok(path)
}

fn relay_to_sshd(unix: UnixStream, port: u16) -> io::Result<()> {
    let tcp = TcpStream::connect(("127.0.0.1", port)).or_else(|_| TcpStream::connect(("::1", port)))?;
    let _ = tcp.set_nodelay(true);
    let mut u_r = unix.try_clone()?;
    let mut u_w = unix;
    let mut t_r = tcp.try_clone()?;
    let mut t_w = tcp;
    let t = thread::spawn(move || {
        let _ = io::copy(&mut u_r, &mut t_w);
        let _ = t_w.shutdown(Shutdown::Write);
    });
    let _ = io::copy(&mut t_r, &mut u_w);
    let _ = u_w.shutdown(Shutdown::Both);
    let _ = t.join();
    Ok(())
}

fn env_file_path(home: &Path, id: &str) -> PathBuf {
    home.join(ENV_DIR_REL).join(format!("env-{id}.sh"))
}

fn remove_legacy_env_file(home: &Path, id: &str) {
    let legacy = home.join(LEGACY_ENV_DIR_REL).join(format!("env-{id}.sh"));
    let _ = fs::remove_file(&legacy);
    if let Some(dir) = legacy.parent() {
        let _ = fs::remove_dir(dir);
    }
}

fn write_private_atomic(path: &Path, data: &[u8]) -> Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(format!(".tmp.{}", std::process::id()));
    let tmp = PathBuf::from(tmp);
    let _ = fs::remove_file(&tmp);
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(PRIVATE_FILE)
        .open(&tmp)?
        .write_all(data)?;
    fs::rename(&tmp, path)?;
    Ok(())
}

/// Active reverse-forwarded host Vault proxy Unix socket path (updated atomically by host).
pub const API_PROXY_PATH_FILE: &str = "api-proxy.path";

/// Bridges `127.0.0.1:<port>` on the VPS to whichever rotated Unix socket path is
/// currently recorded in `<run>/api-proxy.path` (survives host sleep & `StreamLocalBindUnlink no`).
pub(crate) fn spawn_api_proxy_bridge(run_dir: &Path, stop: Arc<AtomicBool>) -> Result<u16> {
    let listener = TcpListener::bind("127.0.0.1:0").context("bind direct API proxy bridge")?;
    let port = listener.local_addr()?.port();
    listener.set_nonblocking(true)?;
    let path_file = run_dir.join(API_PROXY_PATH_FILE);
    thread::spawn(move || {
        while !stop.load(Ordering::Relaxed) {
            match listener.accept() {
                Ok((tcp, _)) => {
                    if tcp.set_nonblocking(false).is_err() {
                        continue;
                    }
                    let pf = path_file.clone();
                    thread::spawn(move || {
                        let _ = relay_to_host_proxy(tcp, &pf);
                    });
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(20));
                }
                Err(_) => break,
            }
        }
    });
    Ok(port)
}

fn relay_to_host_proxy(tcp: TcpStream, path_file: &Path) -> io::Result<()> {
    let target = fs::read_to_string(path_file)?;
    let sock_path = target.trim();
    if sock_path.is_empty() {
        return Err(io::Error::new(
            ErrorKind::NotConnected,
            "host vault proxy disconnected",
        ));
    }
    let unix = UnixStream::connect(sock_path)?;
    let _ = tcp.set_nodelay(true);
    let mut tcp_r = tcp.try_clone()?;
    let mut tcp_w = tcp;
    let mut unix_r = unix.try_clone()?;
    let mut unix_w = unix;
    let t = thread::spawn(move || {
        let _ = io::copy(&mut tcp_r, &mut unix_w);
        let _ = unix_w.shutdown(Shutdown::Write);
    });
    let _ = io::copy(&mut unix_r, &mut tcp_w);
    let _ = tcp_w.shutdown(Shutdown::Both);
    let _ = t.join();
    Ok(())
}

pub(crate) fn spawn_sync_listener(run_dir: &Path, home: PathBuf, stop: Arc<AtomicBool>) -> Result<PathBuf> {
    let path = run_dir.join(SYNC_SOCKET);
    let _ = fs::remove_file(&path);
    let listener = UnixListener::bind(&path).context("bind sync.sock")?;
    fs::set_permissions(&path, fs::Permissions::from_mode(PRIVATE_FILE))?;
    listener.set_nonblocking(true)?;
    thread::spawn(move || serve_sync_loop(&listener, &home, &stop));
    Ok(path)
}

fn serve_sync_loop(listener: &UnixListener, home: &Path, stop: &AtomicBool) {
    while !stop.load(Ordering::Relaxed) {
        match listener.accept() {
            Ok((stream, _)) => {
                if stream.set_nonblocking(false).is_err() {
                    continue;
                }
                let h = home.to_path_buf();
                thread::spawn(move || {
                    if let Ok(writer) = stream.try_clone() {
                        let _ = anclav_sync::serve(stream, writer, &h);
                    }
                });
            }
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(25));
            }
            Err(_) => break,
        }
    }
}

pub(crate) fn build_status(
    started: &Instant,
    cfg_state: &Mutex<DirectConfig>,
    browser: &Mutex<DirectBrowser>,
    proxy_port: u16,
) -> VmStatus {
    let pinned = cfg_state
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .pinned_ports
        .clone();
    let scanned = scan_proc(
        Path::new("/proc"),
        proxy_port,
        rustix::process::getuid().as_raw(),
    );
    let (browser_state, browser_unused_ms) = {
        let mut b = browser.lock().unwrap_or_else(PoisonError::into_inner);
        let state = b.state();
        let unused_ms = if matches!(state, BrowserState::Stopped) {
            b.closed_unused_ms()
        } else {
            None
        };
        (Some(state), unused_ms)
    };
    VmStatus {
        version: CONTROL_VERSION,
        phase: Phase::Ready,
        pid: std::process::id(),
        phase_at_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(0),
        applied_revision: None,
        error: None,
        fault: None,
        network: Some("direct VPS".to_owned()),
        exit_why: None,
        exit_hop: None,
        pin_mismatch: None,
        projects: Vec::new(),
        browser: browser_state,
        stopped_idle: false,
        install: None,
        memory_given_back: 0,
        ports: merge_ports(&scanned, &pinned),
        idle: None,
        browser_tabs: 0,
        browser_unused_ms,
        tool_asks_seq: 0,
        tool_runs_seq: 0,
    }
}

#[cfg(test)]
#[path = "direct_env_tests.rs"]
mod tests;
