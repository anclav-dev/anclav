//! Shared status and image checks for `MachineService`.

use anclav_domain::{EntryRoute, HostBuildMode, Profile, ProfileId};

use crate::boot::{BootPlan, DEFAULT_LOG_FILE_MIB, DEFAULT_LOG_KEEP_DAYS, HostBuildPlan};
use crate::entry::{EntryTunnel, NoEntryTunnel};
use crate::error::{AppError, StepExt};
use crate::machines::{MachineService, StartOutcome};
use crate::ports::{
    BaseImage, ImageCatalog, MachineDisks, MachinePhase, MachineRuntime, ProfileStore, ProxyStore,
    ProxyVault, RuntimeStatus, SecretVault, SshKeys,
};
use crate::stored::{load, update};

use super::BOOT_TIMEOUT;

/// How often a machine that keeps an older, wider mode is tried to stop.
const STOP_TRIES: usize = 3;
const STOP_PAUSE: std::time::Duration = std::time::Duration::from_secs(2);

/// What a host build mode change needs of the profile's machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModeTake {
    /// Saved and told at once: the machine is stopped, or takes it live.
    Now,
    /// The running machine takes it only when it starts again.
    Restart,
}

/// Connection log retention and per-file rotation limit applied to booted VMMs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LogPolicy {
    pub keep_days: u32,
    pub file_mib: u32,
}

impl Default for LogPolicy {
    fn default() -> Self {
        Self {
            keep_days: DEFAULT_LOG_KEEP_DAYS,
            file_mib: DEFAULT_LOG_FILE_MIB,
        }
    }
}

/// Optional hook that builds a [`HostBuildPlan`] for an opted-in local profile (ADR 0030).
pub type HostBuildPlanProvider = dyn Fn(&Profile) -> Result<Option<HostBuildPlan>, AppError> + Send + Sync;

impl<S, I, D, K, R, V, P> MachineService<'_, S, I, D, K, R, V, P>
where
    S: ProfileStore,
    I: ImageCatalog,
    D: MachineDisks,
    K: SshKeys,
    R: MachineRuntime,
    V: SecretVault + ProxyVault,
    P: ProxyStore,
{
    /// What changing profile `id`'s host build mode to `mode` needs of its
    /// machine (ADR 0030): nothing more when it is stopped; on a running one,
    /// a mode it can take live (off: its runs end; the mode it started with:
    /// its bridge resumes) or a restart (any other mode, or a VMM started by an
    /// older version of the app, which takes none live).
    pub fn host_build_mode_take(&self, id: &ProfileId, mode: HostBuildMode) -> Result<ModeTake, AppError> {
        let profile = load(self.store, id)?;
        Ok(match self.status(id)? {
            RuntimeStatus::Stopped { .. } => ModeTake::Now,
            RuntimeStatus::Running { outdated: true, .. } => ModeTake::Restart,
            RuntimeStatus::Running { .. } => {
                if profile.is_direct_host() {
                    ModeTake::Now
                } else {
                    let booted = self.store.state(id).step("load machine state")?;
                    let started_with = booted.host_build_mode.unwrap_or(HostBuildMode::Off);
                    if mode == HostBuildMode::Off || mode == started_with {
                        ModeTake::Now
                    } else {
                        ModeTake::Restart
                    }
                }
            }
        })
    }

    /// Tells a running machine the profile's host build mode whatever
    /// version its VMM is (one of an older version may still know the request):
    /// before a restart, so a mode it takes stops its bridge at once.
    pub fn tell_host_build_mode(&self, id: &ProfileId) -> Result<(), AppError> {
        let profile = load(self.store, id)?;
        if matches!(self.status(id)?, RuntimeStatus::Running { .. }) {
            self.runtime
                .set_host_build_mode(id, profile.host_build_mode)
                .step("tell the machine the host build mode")?;
        }
        Ok(())
    }

    /// After a restart for `mode` failed while the machine still runs an older
    /// VMM serving `prev` (a current one stopped its bridge when told): a
    /// stricter `mode` stops the machine (tried [`STOP_TRIES`] times), never
    /// leaving the wider mode running; a wider one, or a stop that keeps failing,
    /// puts `prev` back, the mode in effect. Answers the mode saved now.
    pub fn settle_failed_mode_restart(
        &self,
        id: &ProfileId,
        prev: HostBuildMode,
        mode: HostBuildMode,
    ) -> Result<HostBuildMode, AppError> {
        let still_old = || matches!(self.status(id), Ok(RuntimeStatus::Running { outdated: true, .. }));
        if !still_old() {
            return Ok(mode);
        }
        if mode.is_stricter_than(prev) {
            for _ in 0..STOP_TRIES {
                if self.stop(id).is_ok() && !still_old() {
                    return Ok(mode);
                }
                std::thread::sleep(STOP_PAUSE);
            }
        }
        update(self.store, id, |p| {
            p.host_build_mode = prev;
            Ok(())
        })?;
        Ok(prev)
    }

    /// Gives a running machine the profile's host build mode (ADR 0030, ADR 0038).
    /// [`AppError::MachineOutdated`] when its VMM cannot take it (started by an
    /// older version of the app, or closing the request unanswered): the caller
    /// restarts the machine, which then boots with the saved mode.
    pub fn apply_host_build_mode(&self, id: &ProfileId) -> Result<(), AppError> {
        let profile = load(self.store, id)?;
        match self.status(id)? {
            RuntimeStatus::Running { outdated: true, .. } => Err(AppError::MachineOutdated(id.clone())),
            RuntimeStatus::Running { .. } => self
                .runtime
                .set_host_build_mode(id, profile.host_build_mode)
                .step("tell the machine the host build mode"),
            RuntimeStatus::Stopped { .. } => Ok(()),
        }
    }

    pub fn start_with_host_build(
        &self,
        id: &ProfileId,
        default_entry: &EntryRoute,
        tunnel: &dyn EntryTunnel,
        host_build: Option<&HostBuildPlanProvider>,
    ) -> Result<StartOutcome, AppError> {
        self.start_with_log(id, default_entry, tunnel, host_build, LogPolicy::default())
    }

    pub fn restart_with_host_build(
        &self,
        id: &ProfileId,
        default_entry: &EntryRoute,
        tunnel: &dyn EntryTunnel,
        host_build: Option<&HostBuildPlanProvider>,
    ) -> Result<StartOutcome, AppError> {
        self.restart_with_log(id, default_entry, tunnel, host_build, LogPolicy::default())
    }

    pub fn start(&self, id: &ProfileId) -> Result<StartOutcome, AppError> {
        self.start_with_host_build(id, &EntryRoute::Off, &NoEntryTunnel, None)
    }

    pub fn start_with_entry(
        &self,
        id: &ProfileId,
        default_entry: &EntryRoute,
        tunnel: &dyn EntryTunnel,
    ) -> Result<StartOutcome, AppError> {
        self.start_with_host_build(id, default_entry, tunnel, None)
    }

    /// Stops the machine and starts it again. What the start would refuse (no
    /// image this version of Anclav starts, an exit's secret missing) is
    /// refused before the stop, so a running machine is never left down.
    pub fn restart(&self, id: &ProfileId) -> Result<StartOutcome, AppError> {
        self.restart_with_host_build(id, &EntryRoute::Off, &NoEntryTunnel, None)
    }

    pub fn restart_with_entry(
        &self,
        id: &ProfileId,
        default_entry: &EntryRoute,
        tunnel: &dyn EntryTunnel,
    ) -> Result<StartOutcome, AppError> {
        self.restart_with_host_build(id, default_entry, tunnel, None)
    }

    /// `Some` when the machine is up already. With the machine's lock held no
    /// other start of ours runs, so a machine still on its way up or down is one
    /// begun before (an app that quit mid-start): it is waited for, not refused.
    pub(super) fn up_already(&self, id: &ProfileId) -> Result<Option<StartOutcome>, AppError> {
        let mut status = self.status(id)?;
        let phase = match &status {
            RuntimeStatus::Running { phase, .. } => Some(*phase),
            RuntimeStatus::Stopped { .. } => None,
        };
        status = match phase {
            Some(MachinePhase::Booting) => self
                .runtime
                .wait_settled(id, BOOT_TIMEOUT)
                .step("wait for the machine's boot")?,
            Some(MachinePhase::Applied | MachinePhase::Stopping) => self
                .runtime
                .wait_stopped(id, BOOT_TIMEOUT)
                .step("wait for the machine to stop")?,
            Some(MachinePhase::Ready | MachinePhase::Failed) | None => status,
        };
        match status {
            RuntimeStatus::Running {
                phase: MachinePhase::Ready,
                ..
            } => {
                let changed = self.since_boot(&load(self.store, id)?, &status)?;
                Ok(Some(StartOutcome::AlreadyRunning { changed }))
            }
            RuntimeStatus::Running { phase, .. } => {
                Err(failed(id, "start", format!("it is already running ({phase:?})")))
            }
            RuntimeStatus::Stopped { .. } => Ok(None),
        }
    }
}

/// Attaches the opt-in host build plan for any profile with an active host build mode (ADR 0038).
pub(super) fn attach_host_build(
    plan: BootPlan,
    profile: &Profile,
    provider: Option<&HostBuildPlanProvider>,
) -> Result<BootPlan, AppError> {
    if profile.host_build_mode.is_enabled()
        && let Some(build) = provider
        && let Some(hb_plan) = build(profile)?
    {
        return Ok(plan.with_host_build(hb_plan));
    }
    Ok(plan)
}

pub(super) fn failed(id: &ProfileId, goal: &'static str, reason: impl Into<String>) -> AppError {
    AppError::Machine {
        id: id.clone(),
        goal,
        reason: reason.into(),
        fault: None,
    }
}

/// The machine ended up as `status` instead: why, as it said.
pub(super) fn ended_as(id: &ProfileId, goal: &'static str, status: &RuntimeStatus) -> AppError {
    let (RuntimeStatus::Running { error, .. } | RuntimeStatus::Stopped { error, .. }) = status;
    AppError::Machine {
        id: id.clone(),
        goal,
        reason: describe(status),
        fault: error.as_ref().map(|e| e.fault.clone()),
    }
}

/// The image every boot runs, whatever image the disk was made from: what
/// Anclav runs in the machine is never the disk's (ADR 0012). One this version
/// of Anclav does not speak to is refused.
pub(crate) fn bootable_image(
    images: &impl ImageCatalog,
    runtime: &impl MachineRuntime,
) -> Result<BaseImage, AppError> {
    let image = images
        .current()
        .step("find the guest image")?
        .ok_or(AppError::NoImage)?;
    if image.fits(runtime.guest_protocol()) {
        Ok(image)
    } else {
        Err(AppError::ImageOutdated)
    }
}

fn describe(status: &RuntimeStatus) -> String {
    match status {
        RuntimeStatus::Running {
            phase,
            error: Some(e),
            ..
        } => format!("{phase:?}: {e}"),
        RuntimeStatus::Running { phase, .. } => format!("still {phase:?} after the timeout"),
        RuntimeStatus::Stopped { error: Some(e), .. } => format!("stopped: {e}"),
        RuntimeStatus::Stopped { last, .. } => format!("stopped (last phase {last:?})"),
    }
}

/// A start of a profile not made whole (a clone cut short, see
/// `ProfileStore::set_unfinished`) is refused: it would boot a fresh empty
/// disk in place of the copy. The app's start-up check removes such a profile.
pub(super) fn refuse_unfinished(store: &impl ProfileStore, id: &ProfileId) -> Result<(), AppError> {
    if store
        .unfinished()
        .step("read the profiles being made")?
        .contains(id)
    {
        let why: crate::AdapterError =
            format!("profile {id} was not made whole (its clone was cut short): `anclav doctor` removes it")
                .into();
        return Err(why).step("start the machine");
    }
    Ok(())
}
