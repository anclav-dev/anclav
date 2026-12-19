//! Control socket request handling and dispatch for `direct_daemon`.

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anclav_domain::{Endpoint, EndpointKind, EnvVar, HostBuildMode};
use anclav_guest_protocol::BrowserCommand;
use anclav_vmm_protocol::{ControlRequest, ControlResponse, Phase, STATUS_FILE, write_json_atomic};
use anyhow::Result;

use super::{DirectConfig, lock};
use crate::direct_browser::DirectBrowser;
use crate::direct_browser_sleep::BrowserSleepTracker;
use crate::direct_endpoints::{fetch_models, sync_direct_endpoints};
use crate::direct_env::{build_status, write_env_file};
use crate::direct_files::DirectFiles;
use crate::direct_harness::{handle_accounts, run_harness_installs, run_harness_uninstalls};
use crate::direct_mcp_wiring::sync_direct_mcp_wiring;
use crate::direct_proc::signal_own_process;
use crate::direct_session::DirectSecrets;
use crate::direct_ssh_wrap::refresh_stale_opencode_desktop_services;
use crate::direct_tools::{apply_direct_tools, apply_enabled_specs, is_bridge_enabled};

const CONTROL_READ_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_CONTROL_LINE: usize = anclav_guest_protocol::MAX_LINE;

#[derive(Clone)]
pub(crate) struct ControlCtx {
    pub(crate) stop: Arc<AtomicBool>,
    pub(crate) files: Arc<Mutex<DirectFiles>>,
    pub(crate) browser: Arc<Mutex<DirectBrowser>>,
    pub(crate) browser_sleep: Arc<Mutex<BrowserSleepTracker>>,
    pub(crate) cfg: Arc<Mutex<DirectConfig>>,
    pub(crate) secrets: Arc<Mutex<DirectSecrets>>,
    pub(crate) home: PathBuf,
    pub(crate) run_dir: PathBuf,
    pub(crate) id: String,
    pub(crate) started: Instant,
    pub(crate) proxy_port: u16,
    pub(crate) processes: Arc<crate::direct_watch::Watchers>,
}

pub(super) fn handle_control(stream: UnixStream, ctx: &ControlCtx) -> Result<()> {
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
    if let ControlRequest::WatchProcesses { details } = &req {
        crate::direct_watch::stream(&mut writer, &ctx.stop, details, &ctx.processes);
        return Ok(());
    }
    let resp = dispatch_control(req, ctx);
    write_resp(&mut writer, &resp)
}

pub(crate) fn dispatch_control(req: ControlRequest, ctx: &ControlCtx) -> ControlResponse {
    match req {
        ControlRequest::Status
        | ControlRequest::WaitSettled { .. }
        | ControlRequest::CheckExit
        | ControlRequest::Snooze { .. } => {
            ensure_bridge_wired(ctx);
            status_resp(ctx)
        }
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
            status_resp(ctx)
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
            let (rotated, mut changed) = lock(&ctx.secrets).apply_control(secrets);
            if let Some(tok) = rotated {
                let mut cfg = lock(&ctx.cfg);
                if cfg.proxy_token != tok {
                    cfg.proxy_token = tok;
                    changed = true;
                }
            }
            rewrite_env(ctx);
            if changed {
                let _ = refresh_stale_opencode_desktop_services(&ctx.home);
            }
            ControlResponse::Ok
        }
        ControlRequest::Endpoints { endpoints } => handle_endpoints(ctx, endpoints),
        ControlRequest::Models { ask } => match fetch_models(&ask) {
            Ok(models) => ControlResponse::Models { models },
            Err(message) => err(message),
        },
        ControlRequest::PinnedPorts { ports } => {
            lock(&ctx.cfg).pinned_ports.clone_from(&ports);
            status_resp(ctx)
        }
        ControlRequest::HostBuildMode { mode } => handle_host_build_mode(ctx, mode),
        ControlRequest::ComputerTools { enabled_tools, .. } => handle_computer_tools(ctx, &enabled_tools),
        ControlRequest::Install {
            packages,
            environment,
        } => handle_install(ctx, &packages, environment),
        ControlRequest::Uninstall {
            packages,
            environment,
        } => handle_uninstall(ctx, &packages, environment),
        ControlRequest::Accounts { ask } => handle_accounts(&ctx.home, ask),
        ControlRequest::ExitAddress { .. } => ControlResponse::ExitAddress { address: None },
        ControlRequest::Journal { .. } => ControlResponse::Journal {
            reading: false,
            rows: Vec::new(),
        },
        _ => err("not available in Direct VPS mode"),
    }
}

fn handle_endpoints(ctx: &ControlCtx, endpoints: Vec<Endpoint>) -> ControlResponse {
    if let Err(e) = sync_direct_endpoints(&ctx.home, &endpoints) {
        return err(e.to_string());
    }
    let mut cfg = lock(&ctx.cfg);
    cfg.environment.retain(|v| v.name() != "GOOGLE_GEMINI_BASE_URL");
    if let Some(g) = endpoints.iter().find(|e| e.kind == EndpointKind::Gemini)
        && let Ok(var) = EnvVar::new("GOOGLE_GEMINI_BASE_URL", &g.guest_url())
    {
        cfg.environment.push(var);
    }
    cfg.endpoints = endpoints;
    drop(cfg);
    rewrite_env(ctx);
    ControlResponse::Ok
}

fn handle_host_build_mode(ctx: &ControlCtx, mode: HostBuildMode) -> ControlResponse {
    let enabled = mode.is_enabled();
    let tools = if enabled {
        lock(&ctx.cfg).computer_tools.clone()
    } else {
        Vec::new()
    };
    let applied = apply_direct_tools(&ctx.home, &ctx.run_dir, &tools, enabled);
    let mut cfg = lock(&ctx.cfg);
    (cfg.host_build_mode, cfg.bridge_wired, cfg.computer_tools) = (mode, enabled, applied);
    drop(cfg);
    rewrite_env(ctx);
    status_resp(ctx)
}

fn handle_computer_tools(
    ctx: &ControlCtx,
    enabled_tools: &[anclav_vmm_protocol::EnabledToolSpec],
) -> ControlResponse {
    let active = !enabled_tools.is_empty()
        || lock(&ctx.cfg).host_build_mode.is_enabled()
        || is_bridge_enabled(&ctx.run_dir);
    let applied = apply_enabled_specs(&ctx.home, &ctx.run_dir, enabled_tools, active);
    let mut cfg = lock(&ctx.cfg);
    (cfg.computer_tools, cfg.bridge_wired) = (applied, active);
    drop(cfg);
    rewrite_env(ctx);
    ControlResponse::Ok
}

fn status_resp(ctx: &ControlCtx) -> ControlResponse {
    ControlResponse::Status {
        status: build_status(&ctx.started, &ctx.cfg, &ctx.browser, ctx.proxy_port),
    }
}

fn ensure_bridge_wired(ctx: &ControlCtx) {
    let tools = {
        let cfg = lock(&ctx.cfg);
        if cfg.bridge_wired || !is_bridge_enabled(&ctx.run_dir) {
            return;
        }
        cfg.computer_tools.clone()
    };
    let applied = apply_direct_tools(&ctx.home, &ctx.run_dir, &tools, true);
    let mut cfg = lock(&ctx.cfg);
    (cfg.computer_tools, cfg.bridge_wired) = (applied, true);
}

fn rewrite_env(ctx: &ControlCtx) {
    let (pa, po) = {
        let sec = lock(&ctx.secrets);
        (sec.proxy_anthropic, sec.proxy_openai)
    };
    let cfg = lock(&ctx.cfg);
    let _ = write_env_file(&ctx.home, &ctx.run_dir, &ctx.id, &cfg, ctx.proxy_port, pa, po);
}

fn handle_install(
    ctx: &ControlCtx,
    packages: &[anclav_domain::Install],
    environment: Vec<EnvVar>,
) -> ControlResponse {
    if let Err(e) = run_harness_installs(&ctx.home, &ctx.run_dir, packages) {
        return err(e.to_string());
    }
    let active = {
        let mut cfg = lock(&ctx.cfg);
        cfg.environment = environment;
        !cfg.computer_tools.is_empty() || cfg.host_build_mode.is_enabled() || is_bridge_enabled(&ctx.run_dir)
    };
    rewrite_env(ctx);
    if active {
        let _ = sync_direct_mcp_wiring(&ctx.home, true);
    }
    ControlResponse::Installed { bytes: 0 }
}

fn handle_uninstall(
    ctx: &ControlCtx,
    packages: &[anclav_domain::PlainName],
    environment: Vec<EnvVar>,
) -> ControlResponse {
    run_harness_uninstalls(&ctx.home, packages);
    lock(&ctx.cfg).environment = environment;
    rewrite_env(ctx);
    ControlResponse::Installed { bytes: 0 }
}

fn err(message: impl Into<String>) -> ControlResponse {
    ControlResponse::Error {
        message: message.into(),
    }
}

pub(crate) fn write_resp(writer: &mut impl Write, resp: &ControlResponse) -> Result<()> {
    let mut encoded = serde_json::to_string(resp)?;
    encoded.push('\n');
    writer.write_all(encoded.as_bytes())?;
    writer.flush()?;
    Ok(())
}
