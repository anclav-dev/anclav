//! Per-harness default permission lifecycle: persisting permission modes even
//! when a machine is stopped, relinking installed versions in place without
//! downloading newer catalog versions, and reconciling pending changes on boot.

use anclav_domain::{Harness, PermissionMode, ProfileId, install_plan_for_version};

use crate::error::{AppError, StepExt};
use crate::harnesses::HarnessService;
use crate::ports::{ImageCatalog, MachineRuntime, MachineState, ProfileStore, RuntimeStatus};
use crate::stored::{Locked, load};

impl<S: ProfileStore, I: ImageCatalog, R: MachineRuntime> HarnessService<'_, S, I, R> {
    /// Sets the default permission mode for `harness` inside this profile's VM.
    /// Always persists; if the machine is running and `harness` is installed, relinks
    /// the installed version in place without downloading a newer catalog version.
    /// If stopped, the change is reconciled automatically on the next start.
    pub fn set_permission_mode(
        &self,
        id: &ProfileId,
        harness: Harness,
        mode: PermissionMode,
    ) -> Result<(), AppError> {
        let profile = load(self.store, id)?;
        let running = match self.runtime.status(id).step("read the machine's status")? {
            RuntimeStatus::Running { outdated: true, .. } => {
                return Err(AppError::MachineOutdated(id.clone()));
            }
            RuntimeStatus::Running { .. } => true,
            RuntimeStatus::Stopped { .. } => false,
        };
        if running && let Some(installed) = profile.harnesses.get(&harness) {
            self.apply_for_version(id, &profile, harness, Some(installed), mode)?;
            record_applied_permission(self.store, id, harness, mode)?;
        }
        let _locked = Locked::take(self.store, id)?;
        let mut perms = self
            .store
            .harness_permissions(id)
            .step("load harness permissions")?;
        perms.set(harness, mode);
        self.store
            .set_harness_permissions(id, &perms)
            .step("save harness permissions")
    }
}

/// Records `mode` as the currently linked permission mode in `MachineState`.
pub(crate) fn record_applied_permission<S: ProfileStore>(
    store: &S,
    id: &ProfileId,
    harness: Harness,
    mode: PermissionMode,
) -> Result<(), AppError> {
    let _locked = Locked::take(store, id)?;
    let mut state = store.state(id).step("load machine state")?;
    let mut applied = state.harness_permissions.unwrap_or_default();
    applied.set(harness, mode);
    state.harness_permissions = Some(applied);
    store.set_state(id, &state).step("save machine state")
}

/// Reconciles installed harnesses whose stored permission mode changed while
/// the machine was stopped (or after import/clone), relinking each installed
/// version in place without downloading a newer catalog version.
pub(crate) fn reconcile_on_boot<S: ProfileStore, I: ImageCatalog, R: MachineRuntime>(
    store: &S,
    images: &I,
    runtime: &R,
    id: &ProfileId,
    booted: &MachineState,
) -> Result<(), AppError> {
    let Some(profile) = store.load(id).step("load profile")? else {
        return Ok(());
    };
    if profile.harnesses.is_empty() {
        return Ok(());
    }
    let desired = store.harness_permissions(id).step("load harness permissions")?;
    let mut applied = booted.harness_permissions.clone().unwrap_or_default();
    let pending: Vec<_> = profile
        .harnesses
        .iter()
        .filter(|(h, _)| applied.get(**h) != desired.get(**h))
        .map(|(h, ver)| (*h, ver.clone(), desired.get(*h)))
        .collect();
    if pending.is_empty() {
        return Ok(());
    }
    let env = if profile.is_direct_host() {
        crate::boot::direct_host_environment(&profile)
    } else {
        let Some(image_id) = booted.image.as_deref() else {
            return Ok(());
        };
        let Ok(image) = images.get(image_id) else {
            return Ok(());
        };
        crate::boot::environment(&profile, &image)
    };
    let mut updated = false;
    for (harness, installed_version, mode) in pending {
        let Ok(plan) = install_plan_for_version(
            harness,
            Some(&installed_version),
            harness.credential(&profile.signs_in),
            profile.via(harness),
            mode,
        ) else {
            continue;
        };
        if runtime.install(id, &plan, &env).is_ok() {
            applied.set(harness, mode);
            updated = true;
        }
    }
    if updated {
        let _locked = Locked::take(store, id)?;
        let mut state = store.state(id).step("load machine state")?;
        state.harness_permissions = Some(applied);
        store.set_state(id, &state).step("save machine state")?;
    }
    Ok(())
}
