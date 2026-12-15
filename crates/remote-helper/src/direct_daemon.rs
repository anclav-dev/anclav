//! Non-KVM Direct VPS workspace daemon (`anclav-remote direct-daemon`, ADR 0032).
//!
//! Runs directly as the dedicated non-root VPS user inside `anclav-direct@<id>.service`
//! without `/dev/kvm`, `libkrun`, or a guest image:
//! - Serves `control.sock` (`anclav-vmm-protocol`) for Status (live `/proc` ports +
//!   userspace browser state), Stop, Files, Harnesses, `WatchProcesses`, `Signal`,
//!   and `Browser` / `BrowserData` / `BrowserAddon`.
//! - Serves `sync.sock` (`anclav-sync`) over `$HOME` so host-side `RemoteSync` and
//!   `.git/hooks` quarantine work identically to microVM profiles.
//! - Serves `ssh.sock` relaying to `127.0.0.1:<ssh_port>` so Terminal, Cursor, and
//!   VS Code connect over the server's `ControlMaster` and `ServerRoute`.
//! - Runs a loopback TCP bridge (`127.0.0.1:<ephemeral_port>`) forwarding API requests
//!   to the active reverse-SSH Unix socket named in `<run>/api-proxy.path`.

use std::fs;
use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use anclav_domain::{Endpoint, EnvVar};
use anclav_guest_protocol::BrowserCommand;
use anclav_vmm_protocol::{
    CONTROL_SOCKET, CONTROL_VERSION, ControlRequest, ControlResponse, Phase, STATUS_FILE, SYNC_SOCKET,
    VmStatus, write_json_atomic,
};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::direct_browser::DirectBrowser;
use crate::direct_browser_sleep::{BrowserSleepTracker, spawn_sweeper};
use crate::direct_env::{
    cleanup_env_file, install_authorized_key, serve_sync_loop, spawn_api_proxy_bridge, spawn_ssh_relay,
    write_env_file,
};
use crate::direct_files::DirectFiles;
use crate::direct_harness::{remove_harness_symlinks, run_harness_installs, spawn_signal_watcher};
use crate::direct_ports::{merge_ports, scan_proc};
use crate::direct_proc::{DirectProcSampler, signal_own_process};
use crate::machine::{DIRECT_CONFIG, Places, private_dir};

const PRIVATE_FILE: u32 = 0o600;
const PROC_ROOT: &str = "/proc";
const CONTROL_READ_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_CONTROL_LINE: usize = anclav_guest_protocol::MAX_LINE;
pub(crate) const DIRECT_PROXY_TOKEN_VAR: &str = "ANCLAV_DIRECT_PROXY_TOKEN";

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
    let cfg: DirectConfig = fs::read_to_string(run_dir.join(DIRECT_CONFIG))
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

    let proxy_port = spawn_api_proxy_bridge(&run_dir, Arc::clone(&stop))?;
    write_env_file(&home, id, &cfg, proxy_port)?;
    install_authorized_key(&home, id, &cfg.ssh_public_key)?;

    let ssh_path = spawn_ssh_relay(&run_dir, cfg.ssh_port, Arc::clone(&stop))?;
    let sync_path = run_dir.join(SYNC_SOCKET);
    let _ = fs::remove_file(&sync_path);
    let sync_listener = UnixListener::bind(&sync_path).context("bind sync.sock")?;
    fs::set_permissions(&sync_path, fs::Permissions::from_mode(PRIVATE_FILE))?;
    sync_listener.set_nonblocking(true)?;
    let sync_stop = Arc::clone(&stop);
    let sync_home = home.clone();
    thread::spawn(move || serve_sync_loop(&sync_listener, &sync_home, &sync_stop));

    let browser = Arc::new(Mutex::new(DirectBrowser::new(home.clone(), run_dir.clone())));
    let browser_sleep = Arc::new(Mutex::new(BrowserSleepTracker::default()));
    spawn_sweeper(
        Arc::clone(&browser),
        Arc::clone(&browser_sleep),
        Arc::clone(&stop),
    );
    let files = Arc::new(Mutex::new(DirectFiles::new(home.clone())));
    let cfg_state = Arc::new(Mutex::new(cfg));

    write_json_atomic(
        &run_dir.join(STATUS_FILE),
        &build_status(&started, &cfg_state, &browser, proxy_port),
    )?;
    let ctrl_path = run_dir.join(CONTROL_SOCKET);
    let _ = fs::remove_file(&ctrl_path);
    let ctrl_listener = UnixListener::bind(&ctrl_path).context("bind control.sock")?;
    fs::set_permissions(&ctrl_path, fs::Permissions::from_mode(PRIVATE_FILE))?;
    ctrl_listener.set_nonblocking(true)?;

    while !stop.load(Ordering::Relaxed) {
        match ctrl_listener.accept() {
            Ok((stream, _)) => {
                if stream.set_nonblocking(false).is_err() {
                    continue;
                }
                let ctx = ControlCtx {
                    stop: Arc::clone(&stop),
                    files: Arc::clone(&files),
                    browser: Arc::clone(&browser),
                    browser_sleep: Arc::clone(&browser_sleep),
                    cfg: Arc::clone(&cfg_state),
                    home: home.clone(),
                    run_dir: run_dir.clone(),
                    id: id.to_owned(),
                    started,
                    proxy_port,
                };
                thread::spawn(move || {
                    let _ = handle_control(stream, &ctx);
                });
            }
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(25));
            }
            Err(_) => break,
        }
    }

    lock(&browser).close();
    let _ = fs::remove_file(&ctrl_path);
    let _ = fs::remove_file(&sync_path);
    let _ = fs::remove_file(&ssh_path);
    cleanup_env_file(&home, id);
    Ok(())
}

pub(crate) struct ControlCtx {
    pub(crate) stop: Arc<AtomicBool>,
    pub(crate) files: Arc<Mutex<DirectFiles>>,
    pub(crate) browser: Arc<Mutex<DirectBrowser>>,
    pub(crate) browser_sleep: Arc<Mutex<BrowserSleepTracker>>,
    pub(crate) cfg: Arc<Mutex<DirectConfig>>,
    pub(crate) home: PathBuf,
    pub(crate) run_dir: PathBuf,
    pub(crate) id: String,
    pub(crate) started: Instant,
    pub(crate) proxy_port: u16,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn handle_control(stream: UnixStream, ctx: &ControlCtx) -> Result<()> {
    let _ = stream.set_read_timeout(Some(CONTROL_READ_TIMEOUT));
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut writer = stream;
    let mut line = String::new();
    let n = Read::take(&mut reader, MAX_CONTROL_LINE as u64 + 1).read_line(&mut line)?;
    if n == 0 {
        return Ok(());
    }
    if n > MAX_CONTROL_LINE {
        write_resp(&mut writer, &err("control request exceeds maximum size"))?;
        return Ok(());
    }
    let req: ControlRequest = match serde_json::from_str(line.trim()) {
        Ok(r) => r,
        Err(e) => {
            write_resp(&mut writer, &err(e.to_string()))?;
            return Ok(());
        }
    };
    if matches!(req, ControlRequest::WatchProcesses) {
        stream_processes(&mut writer, &ctx.stop);
        return Ok(());
    }
    let resp = dispatch_control(req, ctx);
    write_resp(&mut writer, &resp)
}

fn stream_processes(writer: &mut UnixStream, stop: &AtomicBool) {
    let mut sampler = DirectProcSampler::new();
    let _ = sampler.next_sample();
    while !stop.load(Ordering::Relaxed) {
        thread::sleep(Duration::from_secs(1));
        if stop.load(Ordering::Relaxed) {
            break;
        }
        if let Some(sample) = sampler.next_sample()
            && write_resp(writer, &ControlResponse::Processes { sample }).is_err()
        {
            break;
        }
    }
}

pub(crate) fn dispatch_control(req: ControlRequest, ctx: &ControlCtx) -> ControlResponse {
    match req {
        ControlRequest::Status
        | ControlRequest::WaitSettled { .. }
        | ControlRequest::CheckExit
        | ControlRequest::Snooze { .. } => ControlResponse::Status {
            status: build_status(&ctx.started, &ctx.cfg, &ctx.browser, ctx.proxy_port),
        },
        ControlRequest::Stop => {
            ctx.stop.store(true, Ordering::Relaxed);
            lock(&ctx.browser).close();
            lock(&ctx.browser_sleep).note_browser_closed();
            let mut st = build_status(&ctx.started, &ctx.cfg, &ctx.browser, ctx.proxy_port);
            st.phase = Phase::Stopping;
            let _ = write_json_atomic(&ctx.run_dir.join(STATUS_FILE), &st);
            ControlResponse::Status { status: st }
        }
        ControlRequest::Files { ask } => ControlResponse::Files {
            result: lock(&ctx.files).handle(ask),
        },
        ControlRequest::Signal { pid, started, signal } => ControlResponse::Signalled {
            result: signal_own_process(pid, started, signal),
        },
        ControlRequest::Browser { command } => {
            let is_open = matches!(command, BrowserCommand::Open { .. });
            lock(&ctx.browser).handle(command);
            if is_open {
                lock(&ctx.browser_sleep).note_browser_open(Instant::now());
            } else {
                lock(&ctx.browser_sleep).note_browser_closed();
            }
            ControlResponse::Status {
                status: build_status(&ctx.started, &ctx.cfg, &ctx.browser, ctx.proxy_port),
            }
        }
        ControlRequest::BrowserData { ask } => ControlResponse::BrowserData {
            result: lock(&ctx.browser).handle_data(ask),
        },
        ControlRequest::BrowserAddon { ask } => ControlResponse::BrowserAddon {
            result: lock(&ctx.browser).handle_addon(ask),
        },
        ControlRequest::Idle { policy } => {
            lock(&ctx.browser_sleep).set_policy(policy.browser_sleep_after_ms, Instant::now());
            ControlResponse::Ok
        }
        ControlRequest::BrowserViewer { active } => {
            lock(&ctx.browser_sleep).set_viewer(active, Instant::now());
            ControlResponse::Ok
        }
        ControlRequest::TouchActivity { .. } => ControlResponse::Ok,
        ControlRequest::SessionSecrets { secrets } => {
            if let Some(tok) = secrets
                .iter()
                .find(|s| s.name == DIRECT_PROXY_TOKEN_VAR)
                .map(|s| s.value.expose())
                .filter(|t| !t.is_empty() && t.bytes().all(|b| b.is_ascii_hexdigit()))
            {
                let mut cfg = lock(&ctx.cfg);
                tok.clone_into(&mut cfg.proxy_token);
                let _ = write_env_file(&ctx.home, &ctx.id, &cfg, ctx.proxy_port);
            }
            ControlResponse::Ok
        }
        ControlRequest::Endpoints { endpoints } => {
            let mut cfg = lock(&ctx.cfg);
            cfg.endpoints = endpoints;
            let _ = write_env_file(&ctx.home, &ctx.id, &cfg, ctx.proxy_port);
            ControlResponse::Ok
        }
        ControlRequest::PinnedPorts { ports } => {
            lock(&ctx.cfg).pinned_ports.clone_from(&ports);
            ControlResponse::Status {
                status: build_status(&ctx.started, &ctx.cfg, &ctx.browser, ctx.proxy_port),
            }
        }
        ControlRequest::Install {
            packages,
            environment,
        } => handle_install(ctx, &packages, environment),
        ControlRequest::Uninstall {
            packages,
            environment,
        } => handle_uninstall(ctx, &packages, environment),
        ControlRequest::ExitAddress { .. } => ControlResponse::ExitAddress { address: None },
        ControlRequest::Journal { .. } => ControlResponse::Journal {
            reading: false,
            rows: Vec::new(),
        },
        _ => err("not available in Direct VPS mode"),
    }
}

fn handle_install(
    ctx: &ControlCtx,
    packages: &[anclav_domain::Install],
    environment: Vec<EnvVar>,
) -> ControlResponse {
    match run_harness_installs(&ctx.home, packages) {
        Ok(()) => {
            let mut cfg = ctx.cfg.lock().unwrap_or_else(PoisonError::into_inner);
            cfg.environment = environment;
            let _ = write_env_file(&ctx.home, &ctx.id, &cfg, ctx.proxy_port);
            ControlResponse::Installed { bytes: 0 }
        }
        Err(e) => err(e.to_string()),
    }
}

fn handle_uninstall(
    ctx: &ControlCtx,
    packages: &[anclav_domain::PlainName],
    environment: Vec<EnvVar>,
) -> ControlResponse {
    for pkg in packages {
        remove_harness_symlinks(&ctx.home, pkg.as_str());
        let _ = fs::remove_dir_all(ctx.home.join(".local/share/anclav/harnesses").join(pkg.as_str()));
    }
    let mut cfg = ctx.cfg.lock().unwrap_or_else(PoisonError::into_inner);
    cfg.environment = environment;
    let _ = write_env_file(&ctx.home, &ctx.id, &cfg, ctx.proxy_port);
    ControlResponse::Installed { bytes: 0 }
}

fn err(message: impl Into<String>) -> ControlResponse {
    ControlResponse::Error {
        message: message.into(),
    }
}

fn write_resp(writer: &mut impl Write, resp: &ControlResponse) -> Result<()> {
    let encoded = serde_json::to_string(resp)?;
    writer.write_all(encoded.as_bytes())?;
    writer.write_all(b"\n")?;
    writer.flush()?;
    Ok(())
}

fn build_status(
    started: &Instant,
    cfg_state: &Mutex<DirectConfig>,
    browser: &Mutex<DirectBrowser>,
    proxy_port: u16,
) -> VmStatus {
    let pinned = lock(cfg_state).pinned_ports.clone();
    let scanned = scan_proc(Path::new(PROC_ROOT), proxy_port);
    let browser_state = Some(lock(browser).state());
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
    }
}
