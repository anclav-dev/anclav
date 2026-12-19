//! A host build mode change (ADR 0030): saved and told to a running machine at
//! once when it takes it live; otherwise, only with the person's «yes», saved
//! and the machine restarted. A stricter mode never stays only on the page.

use anclav_app::{AppError, ModeTake};
use anclav_domain::{HostBuildMode, Profile, ProfileId};

use crate::core::Core;
use crate::error::CommandResult;
use crate::views::profile_id;

/// What a saved mode change leaves to do: whether it changed anything, whether
/// the running machine restarts to take it, and the mode saved before.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ModeSet {
    pub(super) changed: bool,
    pub(super) restart: bool,
    pub(super) prev: Option<HostBuildMode>,
}

/// Saves `mode`; a running machine that takes it live is told at once, and when
/// it cannot (an error) the mode it has is put back. One that takes it only on a
/// restart: without `restart` nothing is saved ([`AppError::RestartNeeded`]: the
/// page asks the person); with `restart` (their «yes») it is saved, a current VMM
/// stops its bridge at once (a mode it did not start with), and the caller
/// restarts the machine.
pub(super) fn set_mode_in_core(
    core: &Core,
    id: &str,
    mode: HostBuildMode,
    restart: bool,
) -> CommandResult<(Profile, ModeSet)> {
    let pid = profile_id(id)?;
    let take = core.machines().host_build_mode_take(&pid, mode)?;
    if take == ModeTake::Restart && !restart {
        return Err(AppError::RestartNeeded(pid).into());
    }
    let prev = core.profile_service().get(&pid).ok().map(|p| p.host_build_mode);
    let profile = core.profile_service().set_host_build_mode(&pid, mode)?;
    let set = ModeSet {
        changed: prev != Some(mode),
        restart: take == ModeTake::Restart,
        prev,
    };
    if set.restart {
        // Fails closed until the restart: a VMM that knows the request (an older
        // one may) stops its bridge now.
        let _ = core.machines().tell_host_build_mode(&pid);
        if mode.is_enabled() {
            crate::telemetry::note_host_tools_mcp_used(core);
        }
        return Ok((profile, set));
    }
    let applied = restart_to_apply(core.machines().apply_host_build_mode(&pid));
    if !matches!(applied, Ok(false)) {
        // Not taken: the machine keeps the mode it has, and so does the page.
        if let Some(prev) = prev {
            core.profile_service().set_host_build_mode(&pid, prev)?;
        }
        return Err(match applied {
            Ok(_) => AppError::RestartNeeded(pid),
            Err(e) => e,
        }
        .into());
    }
    if mode.is_enabled() {
        crate::telemetry::note_host_tools_mcp_used(core);
    }
    Ok((profile, set))
}

/// Whether telling the running machine its mode needs a restart instead: its
/// VMM cannot take the request ([`AppError::MachineOutdated`]).
pub(super) fn restart_to_apply(applied: Result<(), AppError>) -> Result<bool, AppError> {
    match applied {
        Ok(()) => Ok(false),
        Err(AppError::MachineOutdated(_)) => Ok(true),
        Err(e) => Err(e),
    }
}

/// After a restart for `mode` failed: the mode in effect is saved and shown
/// ([`anclav_app::MachineService::settle_failed_mode_restart`]: a stricter mode
/// stops an older machine still serving `prev`; else `prev` comes back). True
/// when the saved mode changed back.
pub(super) fn after_failed_restart(
    core: &Core,
    pid: &ProfileId,
    prev: Option<HostBuildMode>,
    mode: HostBuildMode,
) -> bool {
    prev.is_some_and(|prev| {
        core.machines()
            .settle_failed_mode_restart(pid, prev, mode)
            .is_ok_and(|now| now != mode)
    })
}
