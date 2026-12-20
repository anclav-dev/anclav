//! Per-harness default permission lifecycle: persisting permission modes even
//! when a machine is stopped, relinking installed versions in place without
//! downloading newer catalog versions, and reconciling pending changes on boot.

use anclav_domain::{Harness, PermissionMode, ProfileId};

use crate::error::{AppError, StepExt};
use crate::harnesses::HarnessService;
use crate::harnesses::arch::{target_arch, target_arch_for_image};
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
/// When `state.harness_permissions` is `None` (unknown disk state) and sibling
/// harnesses are installed, leaves `None` so unreconciled siblings still relink
/// on the next boot instead of being prematurely marked as `Ask`.
pub(crate) fn record_applied_permission<S: ProfileStore>(
    store: &S,
    id: &ProfileId,
    harness: Harness,
    mode: PermissionMode,
) -> Result<(), AppError> {
    let locked = Locked::take(store, id)?;
    let mut state = store.state(id).step("load machine state")?;
    if state.harness_permissions.is_none() && locked.load()?.harnesses.keys().any(|h| *h != harness) {
        return Ok(());
    }
    let mut applied = state.harness_permissions.unwrap_or_default();
    applied.set(harness, mode);
    state.harness_permissions = Some(applied);
    store.set_state(id, &state).step("save machine state")
}

/// Reconciles installed harnesses whose stored permission mode changed while
/// the machine was stopped (or after snapshot restore/import/clone), relinking
/// each installed version in place without downloading a newer catalog version.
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
    let unknown_disk_state = booted.harness_permissions.is_none();
    let mut applied = booted.harness_permissions.clone().unwrap_or_default();
    let pending: Vec<_> = profile
        .harnesses
        .iter()
        .filter(|(h, _)| unknown_disk_state || applied.get(**h) != desired.get(**h))
        .map(|(h, ver)| (*h, ver.clone(), desired.get(*h)))
        .collect();
    if pending.is_empty() {
        return Ok(());
    }
    let (env, arch) = if profile.is_direct_host() {
        (
            crate::boot::direct_host_environment(&profile),
            target_arch(store, images, id, &profile),
        )
    } else {
        let Some(image_id) = booted.image.as_deref() else {
            return Ok(());
        };
        let Ok(image) = images.get(image_id) else {
            return Ok(());
        };
        (
            crate::boot::environment(&profile, &image),
            target_arch_for_image(&image),
        )
    };
    let mut updated = false;
    let mut reconciled = 0usize;
    let total_pending = pending.len();
    for (harness, installed_version, mode) in pending {
        let Ok(plan) = harness.install_plan_for_version_and_arch(
            Some(&installed_version),
            harness.credential(&profile.signs_in),
            profile.via(harness),
            mode,
            arch,
        ) else {
            continue;
        };
        if runtime.install(id, &plan, &env).is_ok() {
            applied.set(harness, mode);
            updated = true;
            reconciled += 1;
        }
    }
    if updated && (!unknown_disk_state || reconciled == total_pending) {
        let _locked = Locked::take(store, id)?;
        let mut state = store.state(id).step("load machine state")?;
        state.harness_permissions = Some(applied);
        store.set_state(id, &state).step("save machine state")?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "harness_permissions_tests.rs"]
mod tests;
