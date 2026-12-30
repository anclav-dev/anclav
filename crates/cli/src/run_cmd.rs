//! `anclav run <dir>`: spin up a throwaway Debian 13 microVM synced to `<dir>`
//! that automatically stops and deletes itself when the session ends, on
//! `SIGINT`/`SIGTERM`, or when `--ttl` expires (unless `--keep` is passed).

use std::io::IsTerminal;
use std::os::unix::process::ExitStatusExt;
use std::path::PathBuf;
use std::process::{ExitCode, ExitStatus};
use std::time::{Duration, Instant};

use anclav_app::{
    MachinePhase, ProjectOptions, ProxyStore, RuntimeStatus, ServerAutoStartStore, now_unix_secs,
};
use anclav_domain::{
    Exit, Fault, ProfileId, ProxyId, SyncReport, TorConfig, format_ttl, parse_ephemeral_ttl,
};
use anclav_ssh::shell_quote;
use anyhow::{Context, Result, bail};
use rand::rng;

#[path = "run_watchdog.rs"]
mod watchdog;

use self::watchdog::SessionWatchdog;
use crate::ctx::Ctx;

// Bound unattended runs even without a session TTL. Ten minutes allows
// a cold scan and transfer, but is a deadline, not a throughput guarantee.
const INITIAL_SYNC_TIMEOUT: Duration = Duration::from_secs(10 * 60);
const SYNC_POLL: Duration = Duration::from_millis(100);

#[derive(clap::Args, Debug)]
pub(crate) struct RunArgs {
    /// Host directory to sync into the disposable VM at ~/work/<name>.
    pub(crate) dir: PathBuf,
    /// Auto-stop and delete after this duration (e.g. 15m, 2h, 1d; bounded 1m..=24h).
    #[arg(long)]
    pub(crate) ttl: Option<String>,
    /// Network exit: none (default, offline), system, tor, or saved:<proxy-id>.
    #[arg(long)]
    pub(crate) exit: Option<String>,
    /// Keep the disposable profile (stopped) after the session ends instead of deleting it.
    #[arg(long)]
    pub(crate) keep: bool,
    /// Optional command to run inside ~/work/<name> (opens an interactive shell if omitted).
    #[arg(last = true)]
    pub(crate) command: Vec<String>,
}

/// Network exit mode accepted by `anclav run --exit`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RunExit {
    None,
    System,
    Tor,
    Saved(ProxyId),
}

impl RunExit {
    fn label(&self) -> String {
        match self {
            Self::None => "offline".to_owned(),
            Self::System => "exit system".to_owned(),
            Self::Tor => "exit tor".to_owned(),
            Self::Saved(id) => format!("exit saved:{id}"),
        }
    }
}

pub(crate) fn parse_run_exit(raw: Option<&str>) -> Result<RunExit> {
    let Some(spec) = raw.map(str::trim) else {
        return Ok(RunExit::None);
    };
    if spec.eq_ignore_ascii_case("none") {
        return Ok(RunExit::None);
    }
    if spec.eq_ignore_ascii_case("system") || spec.eq_ignore_ascii_case("direct") {
        return Ok(RunExit::System);
    }
    if spec.eq_ignore_ascii_case("tor") {
        return Ok(RunExit::Tor);
    }
    if let Some(id_raw) = spec.strip_prefix("saved:") {
        let proxy_id = ProxyId::try_from(id_raw)
            .with_context(|| format!("invalid saved proxy id in --exit {spec:?}"))?;
        return Ok(RunExit::Saved(proxy_id));
    }
    bail!("invalid --exit {spec:?}: expected none, system, tor, or saved:<proxy-id>")
}

/// Formats the concise stderr readiness line for `anclav run`.
pub(crate) fn ready_status_line(id: &ProfileId, exit: &RunExit, ttl: Option<Duration>, keep: bool) -> String {
    let mut parts = vec![exit.label()];
    if let Some(dur) = ttl {
        parts.push(format!("ttl {}", format_ttl(dur)));
    }
    if keep {
        parts.push("--keep".to_owned());
    } else {
        parts.push("auto-delete on exit".to_owned());
    }
    format!("anclav: disposable vm {id} ready ({})", parts.join(", "))
}

fn initial_sync_report(ctx: &Ctx, id: &ProfileId, name: &str) -> Result<Option<SyncReport>> {
    let RuntimeStatus::Running { phase, projects, .. } = ctx.machines().status(id)? else {
        bail!("disposable vm stopped during the initial project sync");
    };
    if matches!(phase, MachinePhase::Failed | MachinePhase::Stopping) {
        bail!("disposable vm failed or is stopping during the initial project sync");
    }
    Ok(projects
        .into_iter()
        .find(|p| p.name == name)
        .and_then(|p| p.report))
}

/// The guest creates the directory during the handshake, before it receives any
/// files. Only a completed sync cycle can tell us when to launch the command.
fn wait_for_sync(
    timeout: Duration,
    mut report: impl FnMut() -> Result<Option<SyncReport>>,
    interrupted: impl Fn() -> Option<ExitCode>,
) -> Result<Option<ExitCode>> {
    let start = Instant::now();
    let mut reason = String::from("no project report yet");
    loop {
        if let Some(code) = interrupted() {
            return Ok(Some(code));
        }
        if start.elapsed() >= timeout {
            break;
        }
        let status = report();
        if let Some(code) = interrupted() {
            return Ok(Some(code));
        }
        // A status request can itself outlast the remaining wait.
        let left = timeout.saturating_sub(start.elapsed());
        if left.is_zero() {
            break;
        }
        if let Some(sync) = status? {
            match sync.failure() {
                Some(f) if matches!(f.fault, Fault::SyncUnreachable | Fault::SyncBroke) => {
                    reason = f.to_string();
                }
                Some(f) => bail!("initial project sync failed: {f}"),
                None if sync.not_synced > sync.external_links => {
                    let count = sync.not_synced - sync.external_links;
                    bail!("initial project sync failed: could not read {count} project paths");
                }
                None if sync.pending == 0 => return Ok(None),
                None => reason = format!("{} pending changes", sync.pending),
            }
        }
        std::thread::sleep(SYNC_POLL.min(left));
    }
    bail!("timed out waiting for the initial project sync: {reason}")
}

/// Builds the guest shell command executed over SSH inside `guest_dir`.
pub(crate) fn build_remote_script(guest_dir: &str, command: &[String]) -> Result<String> {
    let dir = shell_quote(guest_dir)?;
    if command.is_empty() {
        Ok(format!("cd -- {dir} && exec \"${{SHELL:-/bin/bash}}\" -l"))
    } else {
        let quoted = command
            .iter()
            .map(|a| shell_quote(a))
            .collect::<std::result::Result<Vec<_>, _>>()?
            .join(" ");
        Ok(format!("cd -- {dir} && exec -- {quoted}"))
    }
}

/// Drop guard that stops and cleans up (or keeps, when armed with `--keep`) a disposable VM.
pub(crate) struct EphemeralGuard<'a> {
    ctx: &'a Ctx,
    id: ProfileId,
    keep_on_cleanup: bool,
    cleaned: bool,
}

impl<'a> EphemeralGuard<'a> {
    pub(crate) fn new(ctx: &'a Ctx, id: ProfileId) -> Self {
        Self {
            ctx,
            id,
            keep_on_cleanup: false,
            cleaned: false,
        }
    }

    /// Arms `--keep` preservation once profile setup and boot have succeeded.
    pub(crate) fn arm_keep(&mut self, keep: bool) {
        self.keep_on_cleanup = keep;
    }

    pub(crate) fn cleanup(&mut self) {
        if self.cleaned {
            return;
        }
        self.cleaned = true;
        let _ = self.ctx.stop(&self.id);
        if self.keep_on_cleanup {
            if let Err(err) = self.ctx.profile_service().keep_ephemeral(&self.id) {
                eprintln!("anclav: failed to mark kept profile {}: {err}", self.id);
            }
            self.ctx.refresh_ssh_config_if_enabled();
            eprintln!("anclav: kept profile {} (stopped)", self.id);
            return;
        }
        if let Err(err) = self.ctx.delete_profile(&self.id, true) {
            eprintln!("anclav: failed to delete disposable vm {}: {err:#}", self.id);
        }
        let _ = self.ctx.server_autostart.forget_profile(&self.id);
        let _ = crate::host_build::revoke_profile(self.ctx, &self.id);
        self.ctx.refresh_ssh_config_if_enabled();
    }
}

impl Drop for EphemeralGuard<'_> {
    fn drop(&mut self) {
        self.cleanup();
    }
}

fn exit_code_from_status(status: ExitStatus) -> ExitCode {
    if let Some(code) = status.code() {
        return ExitCode::from(u8::try_from(code).unwrap_or(1));
    }
    if let Some(sig) = status.signal() {
        let code = 128_i32.saturating_add(sig);
        return ExitCode::from(u8::try_from(code).unwrap_or(1));
    }
    ExitCode::FAILURE
}

/// Executes `anclav run <dir> [--ttl ...] [--exit ...] [--keep] [-- <cmd...>]`.
pub(crate) fn run(ctx: &Ctx, args: &RunArgs) -> Result<ExitCode> {
    let ttl = args.ttl.as_deref().map(parse_ephemeral_ttl).transpose()?;
    let run_exit = parse_run_exit(args.exit.as_deref())?;
    let host_dir = ctx
        .layout
        .project_folder(&args.dir)
        .with_context(|| format!("use {} in a disposable vm", args.dir.display()))?;
    if let RunExit::Saved(ref proxy_id) = run_exit
        && ctx
            .proxies
            .load(proxy_id)
            .map_err(anyhow::Error::from_boxed)?
            .is_none()
    {
        bail!("saved proxy {proxy_id} not found");
    }

    // Best-effort housekeeping: clean up expired disposable VMs from crashed runs.
    if let Ok(report) = ctx.prune_expired_ephemeral() {
        for (pid, err) in &report.failed {
            eprintln!("anclav: expired disposable vm {pid} not pruned: {err}");
        }
    }

    let expires_at = (!args.keep)
        .then_some(ttl)
        .flatten()
        .map(|d| now_unix_secs().saturating_add(d.as_secs()));

    let svc = ctx.profile_service();
    let mut r = rng();
    // Held until this session is done (dropped after `guard`): housekeeping in
    // another `anclav run`, `anclav doctor` or the app leaves this one alone.
    let (profile, _lease) = svc.create_ephemeral(expires_at, &mut r)?;
    let mut guard = EphemeralGuard::new(ctx, profile.id.clone());
    let watchdog = SessionWatchdog::start(ttl)?;

    match &run_exit {
        RunExit::None => {}
        RunExit::System => {
            ctx.prepare_secrets();
            svc.set_exit(&profile.id, &Exit::System)?;
        }
        RunExit::Tor => {
            ctx.prepare_secrets();
            svc.set_exit(&profile.id, &Exit::Tor(TorConfig::default()))?;
        }
        RunExit::Saved(proxy_id) => {
            ctx.prepare_secrets();
            svc.set_saved_exit(&profile.id, proxy_id, &ctx.proxies)?;
        }
    }

    let folder_guard = ctx.layout.folder_guard()?;
    let profile = svc.add_project(
        &profile.id,
        host_dir,
        ProjectOptions {
            name: None,
            ignore: Vec::new(),
            allow_private_keys: false,
            keep_git_identity: false,
            guard: &folder_guard,
        },
        &mut r,
    )?;

    if let Some(code) = watchdog.exit_code_if_triggered() {
        drop(watchdog);
        guard.cleanup();
        return Ok(code);
    }

    ctx.start(&profile.id)?;
    guard.arm_keep(args.keep);

    let project = profile
        .projects
        .first()
        .context("disposable vm missing synced project")?;
    let report = || initial_sync_report(ctx, &profile.id, project.name.as_str());
    if let Some(code) = wait_for_sync(INITIAL_SYNC_TIMEOUT, report, || watchdog.exit_code_if_triggered())? {
        drop(watchdog);
        guard.cleanup();
        return Ok(code);
    }
    eprintln!("{}", ready_status_line(&profile.id, &run_exit, ttl, args.keep));

    let guest_dir = project.guest_path(profile.device.user.as_str());
    let remote_script = build_remote_script(&guest_dir, &args.command)?;
    let force_tty = args.command.is_empty() && std::io::stdin().is_terminal();

    let mut child = ctx
        .login(&profile)?
        .command_with_tty(&[remote_script], force_tty)
        .map_err(anyhow::Error::from_boxed)?
        .spawn()
        .context("run ssh into disposable vm")?;
    watchdog.set_child_pid(child.id());
    let status = child.wait().context("wait for ssh session")?;
    watchdog.clear_child_pid();

    let code = watchdog
        .exit_code_if_triggered()
        .unwrap_or_else(|| exit_code_from_status(status));
    drop(watchdog);
    guard.cleanup();
    Ok(code)
}

#[cfg(test)]
#[path = "run_cmd_tests.rs"]
mod tests;
