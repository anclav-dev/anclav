//! Shared status and image checks for `MachineService`.

use anclav_domain::{EntryRoute, Profile, ProfileId};

use crate::boot::{BootPlan, HostBuildPlan};
use crate::entry::{EntryTunnel, NoEntryTunnel};
use crate::error::{AppError, StepExt};
use crate::machines::{MachineService, StartOutcome};
use crate::ports::{
    BaseImage, ImageCatalog, MachineDisks, MachineRuntime, ProfileStore, ProxyStore, ProxyVault,
    RuntimeStatus, SecretVault, SshKeys,
};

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
}

/// Attaches the opt-in host build plan only for local profiles with an active host build mode.
pub(super) fn attach_host_build(
    plan: BootPlan,
    profile: &Profile,
    provider: Option<&HostBuildPlanProvider>,
) -> Result<BootPlan, AppError> {
    if profile.location.is_local()
        && profile.host_build_mode.is_enabled()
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
