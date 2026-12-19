//! `anclav host-build mode|enable|disable`: a mode the running machine takes
//! live is set at once; one it takes only when it starts again is set with a
//! restart the person agreed to (`--restart`, or a «y» at a terminal), never
//! left half done (ADR 0030).

use std::io::{self, BufRead, IsTerminal, Write};

use anclav_app::{AppError, ModeTake, RuntimeStatus};
use anclav_domain::{EventKind, HostBuildMode, MachineEvent, ProfileId};
use anyhow::{Result, bail, ensure};

use crate::ctx::Ctx;

pub(super) fn set_mode(ctx: &Ctx, profile: &str, mode: HostBuildMode, restart: bool) -> Result<()> {
    let pid = ProfileId::try_from(profile)?;
    ctx.prepare_secrets_for_profile_id(&pid);
    let take = ctx.machines().host_build_mode_take(&pid, mode)?;
    if take == ModeTake::Restart {
        let stdin = io::stdin();
        let tty = stdin.is_terminal();
        if !restart_agreed(restart, tty, stdin.lock(), io::stderr().lock())? {
            println!("nothing changed: {pid} keeps its host build bridge mode");
            return Ok(());
        }
    }
    let prev = ctx.profile_service().get(&pid).ok().map(|p| p.host_build_mode);
    let updated = ctx.profile_service().set_host_build_mode(&pid, mode)?;
    let running = matches!(
        ctx.runtime.reported_status_for(&updated),
        Ok(RuntimeStatus::Running { .. })
    );
    if prev != Some(mode) {
        let event = MachineEvent::new(EventKind::HostBuildChanged).fact("mode", mode.as_str());
        let _ = ctx.events.record(&pid, event);
    }
    println!("host build bridge mode set to {mode} for {pid}");
    if take == ModeTake::Restart {
        return restart_with(ctx, &pid, prev, mode);
    }
    if running && prev != Some(mode) {
        match ctx.machines().apply_host_build_mode(&pid) {
            Ok(()) => {}
            // It closed the request unanswered: restart it, as agreed above or now.
            Err(AppError::MachineOutdated(_)) => {
                let stdin = io::stdin();
                let tty = stdin.is_terminal();
                if restart_agreed(restart, tty, stdin.lock(), io::stderr().lock())? {
                    return restart_with(ctx, &pid, prev, mode);
                }
                put_back(ctx, &pid, prev)?;
            }
            // Not taken: the machine keeps the mode it has, and so does the profile.
            Err(e) => {
                put_back(ctx, &pid, prev)?;
                return Err(e.into());
            }
        }
    }
    Ok(())
}

/// Restarts the machine for the saved `mode`: first told (a VMM that knows the
/// request stops its bridge at once), then restarted (projects synced first).
/// When the restart fails, the mode in effect is saved again
/// ([`anclav_app::MachineService::settle_failed_mode_restart`]).
fn restart_with(ctx: &Ctx, pid: &ProfileId, prev: Option<HostBuildMode>, mode: HostBuildMode) -> Result<()> {
    let _ = ctx.machines().tell_host_build_mode(pid);
    println!("restarting {pid} (its projects are synced first)");
    if let Err(e) = ctx.restart(pid) {
        if let Some(prev) = prev
            && let Ok(now) = ctx.machines().settle_failed_mode_restart(pid, prev, mode)
            && now != mode
        {
            println!("{pid} keeps the host build bridge mode {now}: the restart failed");
        }
        return Err(e);
    }
    Ok(())
}

/// Saves `prev` again: nothing changed.
fn put_back(ctx: &Ctx, pid: &ProfileId, prev: Option<HostBuildMode>) -> Result<()> {
    if let Some(prev) = prev {
        ctx.profile_service().set_host_build_mode(pid, prev)?;
    }
    println!("nothing changed: {pid} keeps its host build bridge mode");
    Ok(())
}

/// Whether the person agreed to restart the running machine: `--restart`, or a
/// «y» typed at a terminal. Without either, a terminal's «no» keeps everything
/// as it was (`false`) and no terminal refuses with what to pass.
pub(crate) fn restart_agreed<R: BufRead, W: Write>(
    flag: bool,
    tty: bool,
    mut input: R,
    mut out: W,
) -> Result<bool> {
    if flag {
        return Ok(true);
    }
    ensure!(
        tty,
        "the machine is running and takes this mode only when it starts again: \
         nothing was changed (pass --restart to restart it with the new mode)"
    );
    write!(out, "Restart the machine now? [y/N] ")?;
    out.flush()?;
    let mut answer = String::new();
    if input.read_line(&mut answer)? == 0 {
        bail!("no answer: nothing was changed");
    }
    let answer = answer.trim();
    Ok(answer.eq_ignore_ascii_case("y") || answer.eq_ignore_ascii_case("yes"))
}

#[cfg(test)]
#[path = "host_build_mode_tests.rs"]
mod tests;
