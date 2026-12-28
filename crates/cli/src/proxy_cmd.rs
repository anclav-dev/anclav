//! `anclav proxy`: ssh `ProxyCommand` helper with transparent local wake-on-SSH
//! and server-profile forward recovery.

use std::fs::{DirBuilder, File, OpenOptions};
use std::io;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::Duration;

use anclav_app::{MachinePhase, MachineRuntime, ProfileStore, RuntimeStatus, StartOutcome};
use anclav_domain::{Location, Profile, ProfileId};
use anclav_store_fs::{
    FsProfiles, KeychainInteractionNotAllowed, Layout, START_SOURCE_SSH, clear_start_source,
    write_start_source,
};
use anclav_vmm_protocol::{LOCK_FILE, PID_FILE, Phase, STATUS_FILE, VmStatus, lock, read_json};
use anyhow::Result;

use crate::ctx::Ctx;

const PRIVATE_DIR: u32 = 0o700;
const PRIVATE_FILE: u32 = 0o600;
const WAKE_READY_TIMEOUT: Duration = Duration::from_secs(30);
const WAKE_STOP_TIMEOUT: Duration = Duration::from_secs(15);

pub(crate) fn remove_stale_socket(socket: &Path) {
    use std::os::unix::fs::FileTypeExt;
    if let Ok(meta) = std::fs::symlink_metadata(socket)
        && meta.file_type().is_socket()
    {
        let _ = std::fs::remove_file(socket);
    }
}

fn wake_err(id: &ProfileId, reason: impl std::fmt::Display) -> anclav_app::AdapterError {
    format!("anclav: machine '{id}' could not start: {reason}").into()
}

fn wake_off_err(id: &ProfileId) -> anclav_app::AdapterError {
    format!(
        "anclav: machine '{id}' is off (SSH auto-start is disabled) — start it in anclav or run 'anclav start {id}'"
    )
    .into()
}

fn is_keychain_interaction_error(err: &(dyn std::error::Error + 'static)) -> bool {
    let mut current = Some(err);
    while let Some(cause) = current {
        if cause.is::<KeychainInteractionNotAllowed>() {
            return true;
        }
        current = cause.source();
    }
    false
}

fn wake_err_from_anyhow(id: &ProfileId, err: &anyhow::Error) -> anclav_app::AdapterError {
    if is_keychain_interaction_error(err.as_ref()) {
        return format!(
            "anclav: machine '{id}' is stopped and cannot read its vault in the background — start it in \
             anclav.app or run 'anclav start {id}'"
        )
        .into();
    }
    wake_err(id, format!("{err:#}"))
}

fn acquire_wake_lock(ctx: &Ctx, id: &ProfileId) -> io::Result<File> {
    let dir = ctx.layout.locks();
    DirBuilder::new().recursive(true).mode(PRIVATE_DIR).create(&dir)?;
    let path = dir.join(format!("{}.wake.lock", id.as_str()));
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .mode(PRIVATE_FILE)
        .open(&path)?;
    file.lock()?;
    Ok(file)
}

fn ensure_bootable_image(ctx: &Ctx, id: &ProfileId) -> std::result::Result<(), anclav_app::AdapterError> {
    let protocol = ctx.runtime.guest_protocol();
    match ctx.images.current_info() {
        Ok(Some(info)) if info.fits(protocol) => Ok(()),
        Ok(Some(_)) => Err(wake_err(id, "guest image is outdated for this version of anclav")),
        Ok(None) => Err(wake_err(
            id,
            "no guest image imported (open anclav or run `anclav image-import`)",
        )),
        Err(e) => Err(wake_err(id, e)),
    }
}

fn wait_local_ready(ctx: &Ctx, id: &ProfileId) -> std::result::Result<(), anclav_app::AdapterError> {
    let settled = ctx
        .runtime
        .wait_settled(id, WAKE_READY_TIMEOUT)
        .map_err(|e| wake_err(id, e))?;
    match settled {
        RuntimeStatus::Running {
            phase: MachinePhase::Ready,
            ..
        } => Ok(()),
        RuntimeStatus::Running { error: Some(err), .. } | RuntimeStatus::Stopped { error: Some(err), .. } => {
            Err(wake_err(id, err.detail))
        }
        RuntimeStatus::Running { phase, .. } => Err(wake_err(id, format!("timed out while {phase:?}"))),
        RuntimeStatus::Stopped { .. } => Err(wake_err(id, "machine stopped before becoming ready")),
    }
}

fn wake_local_profile(ctx: &Ctx, prof: &Profile) -> std::result::Result<(), anclav_app::AdapterError> {
    anclav_store_fs::disable_keychain_interaction();
    let _wake_lock =
        acquire_wake_lock(ctx, &prof.id).map_err(|e| wake_err(&prof.id, format!("lock profile: {e}")))?;
    let no_autostart = ctx.settings.load().is_ok_and(|s| s.ssh_no_autostart);

    match ctx.runtime.status_for(prof).map_err(|e| wake_err(&prof.id, e))? {
        RuntimeStatus::Running {
            phase: MachinePhase::Ready,
            ..
        } => return Ok(()),
        RuntimeStatus::Running {
            phase: MachinePhase::Booting | MachinePhase::Applied,
            ..
        } => return wait_local_ready(ctx, &prof.id),
        RuntimeStatus::Running {
            phase: MachinePhase::Stopping,
            ..
        } => {
            if no_autostart {
                return Err(wake_off_err(&prof.id));
            }
            let stopped = ctx
                .runtime
                .wait_stopped(&prof.id, WAKE_STOP_TIMEOUT)
                .map_err(|e| wake_err(&prof.id, e))?;
            if !matches!(stopped, RuntimeStatus::Stopped { .. }) {
                return Err(wake_err(&prof.id, "machine is still stopping"));
            }
        }
        RuntimeStatus::Running {
            phase: MachinePhase::Failed,
            error,
            ..
        } => {
            let detail = error.map_or_else(|| "machine failed".to_owned(), |e| e.detail);
            return Err(wake_err(&prof.id, detail));
        }
        RuntimeStatus::Stopped { .. } => {
            if no_autostart {
                return Err(wake_off_err(&prof.id));
            }
        }
    }

    ensure_bootable_image(ctx, &prof.id)?;

    eprintln!("anclav: starting machine '{}'...", prof.id);
    let _ = write_start_source(&ctx.layout, &prof.id, START_SOURCE_SSH);
    match ctx.start_noninteractive(&prof.id) {
        Ok(outcome) => {
            if matches!(outcome, StartOutcome::Started { .. }) {
                let _ = ctx.events.record_outside_start(&prof.id, START_SOURCE_SSH);
            }
            clear_start_source(&ctx.layout, &prof.id);
            Ok(())
        }
        Err(start_err) => match ctx.runtime.status_for(prof) {
            Ok(RuntimeStatus::Running {
                phase: MachinePhase::Ready,
                ..
            }) => {
                let _ = ctx.events.record_outside_start(&prof.id, START_SOURCE_SSH);
                clear_start_source(&ctx.layout, &prof.id);
                Ok(())
            }
            Ok(RuntimeStatus::Running {
                phase: MachinePhase::Booting | MachinePhase::Applied,
                ..
            }) => {
                let ready = wait_local_ready(ctx, &prof.id);
                if ready.is_ok() {
                    let _ = ctx.events.record_outside_start(&prof.id, START_SOURCE_SSH);
                }
                clear_start_source(&ctx.layout, &prof.id);
                ready
            }
            _ => {
                clear_start_source(&ctx.layout, &prof.id);
                Err(wake_err_from_anyhow(&prof.id, &start_err))
            }
        },
    }
}

fn check_server_status(
    id: &ProfileId,
    status: &RuntimeStatus,
) -> std::result::Result<(), anclav_app::AdapterError> {
    match status {
        RuntimeStatus::Stopped { .. } => Err(format!(
            "anclav: server machine '{id}' is stopped — start it in anclav or run 'anclav start {id}'"
        )
        .into()),
        RuntimeStatus::Running {
            phase: MachinePhase::Failed,
            error,
            ..
        } => {
            let detail = error.as_ref().map_or("machine failed", |e| e.detail.as_str());
            Err(format!("anclav: server machine '{id}' failed: {detail}").into())
        }
        RuntimeStatus::Running { .. } => Ok(()),
    }
}

/// Returns `true` only when a local VMM in `dir` holds its run lock, owns its
/// `pid` file, and has reached `Phase::Ready` (never `Booting`/`Applied`).
pub(crate) fn local_dir_is_ready(dir: &Path) -> bool {
    if !lock::is_held(&dir.join(LOCK_FILE)).unwrap_or(false) {
        return false;
    }
    let Ok(status) = read_json::<VmStatus>(&dir.join(STATUS_FILE)) else {
        return false;
    };
    if status.phase != Phase::Ready {
        return false;
    }
    let pid = std::fs::read_to_string(dir.join(PID_FILE))
        .ok()
        .and_then(|s| s.trim().parse::<u32>().ok());
    pid == Some(status.pid)
}

fn fast_path_allowed(socket: &Path, profile_id: &str) -> bool {
    let Some(dir) = socket.parent() else {
        return false;
    };
    let layout = Layout::from_env();
    let is_local = ProfileId::try_from(profile_id)
        .ok()
        .and_then(|pid| FsProfiles::new(layout).load(&pid).ok().flatten())
        .is_some_and(|p| p.location.is_local());
    if !is_local && !dir.join(LOCK_FILE).exists() && !dir.join(STATUS_FILE).exists() {
        return true;
    }
    local_dir_is_ready(dir)
}

pub(crate) fn recover_proxy(
    ctx: &Ctx,
    socket: &Path,
    profile_id: &str,
    err_kind: io::ErrorKind,
) -> std::result::Result<(), anclav_app::AdapterError> {
    anclav_store_fs::disable_keychain_interaction();
    let pid = ProfileId::try_from(profile_id)?;
    let Some(prof) = ctx.profiles.load(&pid)? else {
        return Err(format!("no profile {pid}").into());
    };
    let expected = ctx.runtime.ssh_socket_for(&prof);
    if socket != expected {
        return Err(format!(
            "proxy socket {} does not match profile {pid} (expected {})",
            socket.display(),
            expected.display()
        )
        .into());
    }
    match prof.location {
        Location::Local => wake_local_profile(ctx, &prof),
        Location::Server(_) => {
            if err_kind == io::ErrorKind::ConnectionRefused {
                // Drop a stale forwarded ssh.sock so fast_status does not short-circuit
                // if control.sock still answers and read() re-establishes all forwards.
                remove_stale_socket(socket);
            }
            ctx.prepare_secrets_noninteractive()
                .map_err(|e| format!("{e:#}"))?;
            let status = ctx.runtime.status_for(&prof).map_err(|e| {
                if is_keychain_interaction_error(e.as_ref()) {
                    format!(
                        "anclav: server machine '{}' cannot read its vault in the background — open \
                         anclav.app or run 'anclav start {}'",
                        prof.id, prof.id
                    )
                    .into()
                } else {
                    e
                }
            })?;
            check_server_status(&prof.id, &status)
        }
    }
}

/// Resolves the canonical `ssh.sock` path for `profile_id` (local or remote server).
pub(crate) fn resolve_profile_socket(ctx: &Ctx, profile_id: &str) -> Result<PathBuf> {
    let pid = ProfileId::try_from(profile_id)?;
    let prof = ctx
        .profiles
        .load(&pid)
        .map_err(anyhow::Error::from_boxed)?
        .ok_or_else(|| anyhow::anyhow!("no profile {pid}"))?;
    Ok(ctx.runtime.ssh_socket_for(&prof))
}

fn run_with_profile(socket: &Path, profile_id: &str, existing_ctx: Option<Ctx>) -> Result<()> {
    anclav_ssh::connect_if_ready_or_run(
        socket,
        || fast_path_allowed(socket, profile_id),
        move |err_kind| {
            anclav_store_fs::disable_keychain_interaction();
            let ctx = match existing_ctx {
                Some(ctx) => ctx,
                None => Ctx::new().map_err(|e| format!("{e:#}"))?,
            };
            recover_proxy(&ctx, socket, profile_id, err_kind)?;
            Ok(ctx)
        },
    )
    .map_err(anyhow::Error::from_boxed)
}

pub(crate) fn run(socket: Option<&Path>, profile: Option<&str>) -> Result<()> {
    match (socket, profile) {
        (Some(sock), None) => anclav_ssh::proxy(sock).map_err(anyhow::Error::from_boxed),
        (Some(sock), Some(profile_id)) => run_with_profile(sock, profile_id, None),
        (None, Some(profile_id)) => {
            anclav_store_fs::disable_keychain_interaction();
            let ctx = Ctx::new()?;
            let sock = resolve_profile_socket(&ctx, profile_id)?;
            run_with_profile(&sock, profile_id, Some(ctx))
        }
        (None, None) => anyhow::bail!("missing socket path or --profile"),
    }
}

#[cfg(test)]
#[path = "proxy_cmd_tests.rs"]
mod tests;
