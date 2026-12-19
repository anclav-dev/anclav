//! Non-KVM Direct VPS workspace daemon (`anclav-remote direct-daemon`, ADR 0032).
//!
//! Runs as the VPS user inside `anclav-direct@<id>.service` without KVM/guest image:
//! serves `control.sock` (Status, Stop, Files, Accounts, Harnesses, Browser, `ComputerTools`),
//! `sync.sock` (`anclav-sync`), `ssh.sock` relay, and the loopback `api-proxy.path` bridge.

#[path = "direct_daemon_control.rs"]
mod control;

use std::fs;
use std::io::ErrorKind;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use anclav_domain::{Endpoint, EnvVar, HostBuildMode};
use anclav_vmm_protocol::{CONTROL_SOCKET, STATUS_FILE, write_json_atomic};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::direct_browser::DirectBrowser;
use crate::direct_browser_sleep::{BrowserSleepTracker, spawn_sweeper};
use crate::direct_endpoints::sync_direct_endpoints;
use crate::direct_env::{
    build_status, cleanup_env_file, spawn_api_proxy_bridge, spawn_ssh_relay, spawn_sync_listener,
    write_env_file,
};
use crate::direct_files::DirectFiles;
use crate::direct_harness::{ensure_harness_wrappers, spawn_signal_watcher};
#[cfg(test)]
pub(crate) use crate::direct_session::DIRECT_PROXY_TOKEN_VAR;
use crate::direct_session::{DirectSecrets, SESSION_SOCKET, spawn_session_socket};
use crate::direct_ssh_wrap::refresh_stale_opencode_desktop_services;
use crate::direct_tagged::install_authorized_key_wrapped;
use crate::direct_tools::{DirectToolsGuard, apply_direct_tools, is_bridge_enabled};
use crate::machine::{DIRECT_CONFIG, Places, private_dir};
#[cfg(test)]
pub(crate) use control::dispatch_control;
use control::handle_control;
pub(crate) use control::{ControlCtx, write_resp};

const PRIVATE_FILE: u32 = 0o600;

/// Non-secret configuration handed to `start-direct` (no real API keys).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DirectConfig {
    pub profile_id: String,
    /// Per-session dummy token passed to CLI tools so host `vault_proxy` verifies the caller.
    pub proxy_token: String,
    /// Profile's own SSH public key added under `# anclav-direct-key:<id>`.
    #[serde(default)]
    pub ssh_public_key: String,
    /// VPS sshd port to relay `<run>/ssh.sock` to (defaults to 22).
    #[serde(default = "default_ssh_port")]
    pub ssh_port: u16,
    #[serde(default)]
    pub environment: Vec<EnvVar>,
    #[serde(default)]
    pub endpoints: Vec<Endpoint>,
    #[serde(default)]
    pub pinned_ports: Vec<u16>,
    /// Enabled computer tool names for this profile (plain program names only, ADR 0038).
    #[serde(default)]
    pub computer_tools: Vec<String>,
    /// Active computer-tools bridge mode when explicitly set via config or control socket.
    #[serde(default)]
    pub host_build_mode: HostBuildMode,
    #[serde(skip)]
    pub(crate) bridge_wired: bool,
}

fn default_ssh_port() -> u16 {
    22
}

/// Runs the `DirectHost` daemon until `ControlRequest::Stop` or termination signal.
pub fn run(places: &Places, id: &str) -> Result<()> {
    let run_dir = places.run(id);
    private_dir(&run_dir)?;
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .context("HOME is not set")?;
    let mut cfg: DirectConfig = fs::read_to_string(run_dir.join(DIRECT_CONFIG))
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_else(|| DirectConfig {
            profile_id: id.to_owned(),
            ssh_port: 22,
            ..DirectConfig::default()
        });

    let stop = Arc::new(AtomicBool::new(false));
    spawn_signal_watcher(Arc::clone(&stop))?;
    let started = Instant::now();
    let _tools_guard = DirectToolsGuard::new(home.clone(), run_dir.clone());

    let proxy_port = spawn_api_proxy_bridge(&run_dir, Arc::clone(&stop))?;
    if !cfg.computer_tools.is_empty() || cfg.host_build_mode.is_enabled() || is_bridge_enabled(&run_dir) {
        cfg.computer_tools = apply_direct_tools(&home, &run_dir, &cfg.computer_tools, true);
        cfg.bridge_wired = true;
    }
    ensure_harness_wrappers(&home, &run_dir);
    if let Err(err) = sync_direct_endpoints(&home, &cfg.endpoints) {
        eprintln!("anclav-remote: sync endpoints: {err:#}");
    }
    write_env_file(&home, &run_dir, id, &cfg, proxy_port, false, false)?;
    let self_exe = std::env::current_exe().context("find current anclav-remote binary")?;
    install_authorized_key_wrapped(
        &home,
        id,
        &cfg.ssh_public_key,
        &self_exe,
        &run_dir.join(SESSION_SOCKET),
    )?;

    let ssh_path = spawn_ssh_relay(&run_dir, cfg.ssh_port, Arc::clone(&stop))?;
    let egress_path = crate::direct_egress::spawn(&run_dir, Arc::clone(&stop))?;
    let sync_path = spawn_sync_listener(&run_dir, home.clone(), Arc::clone(&stop))?;

    let browser = Arc::new(Mutex::new(DirectBrowser::new(home.clone(), run_dir.clone())));
    let browser_sleep = Arc::new(Mutex::new(BrowserSleepTracker::default()));
    spawn_sweeper(
        Arc::clone(&browser),
        Arc::clone(&browser_sleep),
        Arc::clone(&stop),
    );
    let (files, cfg_state, secrets_state) = (
        Arc::new(Mutex::new(DirectFiles::new(home.clone()))),
        Arc::new(Mutex::new(cfg)),
        Arc::new(Mutex::new(DirectSecrets::default())),
    );
    let session_path = spawn_session_socket(
        &run_dir,
        Arc::clone(&cfg_state),
        Arc::clone(&secrets_state),
        proxy_port,
        Arc::clone(&stop),
    )?;
    let _ = refresh_stale_opencode_desktop_services(&home);

    let status = build_status(&started, &cfg_state, &browser, proxy_port);
    write_json_atomic(&run_dir.join(STATUS_FILE), &status)?;
    let ctrl_path = run_dir.join(CONTROL_SOCKET);
    let _ = fs::remove_file(&ctrl_path);
    let ctrl_listener = UnixListener::bind(&ctrl_path).context("bind control.sock")?;
    fs::set_permissions(&ctrl_path, fs::Permissions::from_mode(PRIVATE_FILE))?;
    ctrl_listener.set_nonblocking(true)?;
    let base_ctx = ControlCtx {
        stop: Arc::clone(&stop),
        files,
        browser: Arc::clone(&browser),
        browser_sleep,
        cfg: cfg_state,
        secrets: secrets_state,
        home: home.clone(),
        run_dir: run_dir.clone(),
        id: id.to_owned(),
        started,
        proxy_port,
        processes: Arc::new(crate::direct_watch::Watchers::default()),
    };

    while !stop.load(Ordering::Relaxed) {
        match ctrl_listener.accept() {
            Ok((stream, _)) if stream.set_nonblocking(false).is_ok() => {
                let ctx = base_ctx.clone();
                thread::spawn(move || {
                    let _ = handle_control(stream, &ctx);
                });
            }
            Ok(_) => {}
            Err(e) if e.kind() == ErrorKind::WouldBlock => thread::sleep(Duration::from_millis(25)),
            Err(_) => break,
        }
    }

    lock(&browser).close();
    for sock in [&ctrl_path, &sync_path, &ssh_path, &egress_path, &session_path] {
        let _ = fs::remove_file(sock);
    }
    cleanup_env_file(&home, id);
    Ok(())
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}
