//! The provisioning boot of [`MachineService`]: the device applied, then off.

use std::cell::Cell;
use std::time::Duration;

use anclav_domain::ProfileId;

use crate::boot::BootPlan;
use crate::error::{AppError, StepExt};
use crate::machines::{MachineService, ended_as};
use crate::ports::{
    ImageCatalog, MachineDisks, MachinePhase, MachineRuntime, ProfileStore, ProxyStore, ProxyVault,
    RuntimeStatus, SecretVault, SshKeys,
};
use crate::stored::Locked;

/// Provisioning grows the disk and writes a few files; it takes 2–4 s.
const PROVISION_TIMEOUT: Duration = Duration::from_secs(90);
/// After reporting the device applied, the guest powers itself off.
const POWER_OFF_TIMEOUT: Duration = Duration::from_secs(30);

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
    /// Boots `plan` to apply the device; returns once the guest applied it and powered
    /// off. The agent's report decides: a failure stops the machine at once instead
    /// of waiting out the timeout. When `keep_lock` is true (local encrypted profiles),
    /// the profile lock stays held across provisioning so the mounted container is
    /// never left unlocked and unguarded between Provision and Run boots.
    pub(super) fn provision<'a>(
        &self,
        id: &ProfileId,
        locked: Locked<'a, S>,
        keep_lock: bool,
        plan: &BootPlan,
        launched: &Cell<bool>,
    ) -> Result<Option<Locked<'a, S>>, AppError> {
        self.runtime.start(id, plan).step("start the provisioning boot")?;
        launched.set(true);
        let kept_lock = if keep_lock {
            Some(locked)
        } else {
            drop(locked);
            None
        };
        let applied = |r: Option<u32>| r == Some(plan.guest.revision);
        let settled = self
            .runtime
            .wait_settled(id, PROVISION_TIMEOUT)
            .step("wait for provisioning")?;
        let outcome = match settled {
            RuntimeStatus::Running {
                phase: MachinePhase::Applied,
                applied_revision,
                ..
            } if applied(applied_revision) => self
                .runtime
                .wait_stopped(id, POWER_OFF_TIMEOUT)
                .step("wait for the power-off")?,
            other => other,
        };
        match outcome {
            RuntimeStatus::Stopped {
                last: Some(MachinePhase::Applied),
                applied_revision,
                ..
            } if applied(applied_revision) => Ok(kept_lock),
            other => Err(ended_as(id, "apply its device", &other)),
        }
    }
}
