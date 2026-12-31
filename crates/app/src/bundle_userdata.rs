//! Cross-OS portable user-data (`$HOME`) staging, arch checks, and first-boot restore helpers
//! for [`crate::bundle::ProfileBundleService`].

use anclav_domain::{
    BUNDLE_FORMAT_VERSION, BUNDLE_SPARSE_VERSION, BUNDLE_USER_DATA_VERSION, BundleDiskMode, BundleError,
    ExitSecrets, PROFILE_NAME_MAX, PortableProfile, Profile, ProfileSecrets, profile_name,
};

use crate::browser::BrowserStatus;
use super::bundle_ports::{DiskFileInfo, GuestUserData, ProfileBundlePort, StagedUserData};
use crate::error::{AppError, StepExt};
use crate::ports::{MachineRuntime, RuntimeStatus};

/// Host CPU architecture identifier embedded in full-disk manifests (`"aarch64"` or `"x86_64"`).
pub(crate) fn host_arch() -> &'static str {
    std::env::consts::ARCH
}

/// Whether the runtime status reports a currently running browser inside the VM.
pub(crate) fn is_browser_running(status: &RuntimeStatus) -> bool {
    matches!(
        status,
        RuntimeStatus::Running {
            browser: Some(BrowserStatus::Running { .. }),
            ..
        }
    )
}

/// Whether portable user-data export is currently available for `profile`.
pub(crate) fn user_data_available(
    profile: &Profile,
    status: &RuntimeStatus,
    disk_exists: bool,
    has_pending_data: bool,
) -> bool {
    match status {
        RuntimeStatus::Running { .. } => !is_browser_running(status),
        RuntimeStatus::Stopped { .. } => {
            has_pending_data || (profile.location.is_local() && !profile.encrypted && disk_exists)
        }
    }
}

/// Rejects full-disk bundles built for a different CPU architecture before committing or unpacking.
pub(crate) fn check_disk_arch(includes_disk: bool, disk_arch: Option<&str>) -> Result<(), AppError> {
    if !includes_disk {
        return Ok(());
    }
    let Some(source) = disk_arch else {
        return Ok(());
    };
    let target = host_arch();
    if source != target {
        return Err(AppError::Bundle(BundleError::DiskArchMismatch {
            source_arch: source.to_owned(),
            target_arch: target.to_owned(),
        }));
    }
    Ok(())
}

/// Selects the bundle format version for the chosen export mode and disk layout.
pub(crate) fn export_version(
    disk_mode: BundleDiskMode,
    disk: Option<DiskFileInfo>,
    legacy_format: bool,
) -> u16 {
    match disk_mode {
        BundleDiskMode::UserData => BUNDLE_USER_DATA_VERSION,
        BundleDiskMode::FullDisk
            if !legacy_format && disk.is_some_and(|d| d.allocated_bytes < d.logical_bytes) =>
        {
            BUNDLE_SPARSE_VERSION
        }
        BundleDiskMode::None | BundleDiskMode::FullDisk => BUNDLE_FORMAT_VERSION,
    }
}

/// Validates and inspects a stopped local unencrypted profile's disk for `BundleDiskMode::FullDisk`.
pub(crate) fn collect_full_disk<B: ProfileBundlePort, R: MachineRuntime>(
    bundles: &B,
    runtime: &R,
    profile: &Profile,
) -> Result<DiskFileInfo, AppError> {
    if !profile.location.is_local() {
        return Err(AppError::Bundle(BundleError::ServerDiskUnsupported));
    }
    if profile.encrypted {
        return Err(AppError::Bundle(BundleError::EncryptedDiskUnsupported));
    }
    if let RuntimeStatus::Running { .. } = runtime.status(&profile.id).step("machine status")? {
        return Err(AppError::Running(profile.id.clone()));
    }
    let info = bundles
        .disk_info(&profile.id)
        .step("inspect the profile's disk")?
        .ok_or(AppError::Bundle(BundleError::NoUserData))?;
    if info.logical_bytes > anclav_domain::BUNDLE_MAX_DISK_BYTES {
        return Err(AppError::Bundle(BundleError::TooLarge));
    }
    Ok(info)
}

/// Stages portable `$HOME` user data either live over SSH (when running) or offline from `disk.raw`.
pub(crate) fn collect_user_data<B: ProfileBundlePort>(
    bundles: &B,
    profile: &Profile,
    status: &RuntimeStatus,
    guest_data: Option<&dyn GuestUserData>,
) -> Result<StagedUserData, AppError> {
    match status {
        RuntimeStatus::Running { .. } => {
            if is_browser_running(status) {
                return Err(AppError::Bundle(BundleError::BrowserRunning));
            }
            let Some(guest) = guest_data else {
                return Err(AppError::Bundle(BundleError::StartMachineForUserData));
            };
            guest
                .export_home(profile, &mut |reader| bundles.stage_live_user_data(reader))
                .step("export the profile's user data")
        }
        RuntimeStatus::Stopped { .. } => {
            if bundles.has_pending_user_data(&profile.id) {
                return bundles
                    .export_offline_user_data(&profile.id, profile.device.user.as_str())
                    .step("read pending user data");
            }
            if !profile.location.is_local() || profile.encrypted {
                return Err(AppError::Bundle(BundleError::StartMachineForUserData));
            }
            if bundles.disk_info(&profile.id).step("inspect the profile's disk")?.is_none() {
                return Err(AppError::Bundle(BundleError::NoUserData));
            }
            bundles
                .export_offline_user_data(&profile.id, profile.device.user.as_str())
                .step("read user data from the profile's disk")
        }
    }
}

/// Normalizes a Direct VPS `root` login user to a valid non-root guest username on export
/// so the resulting portable bundle imports cleanly on macOS, Linux, and Windows.
pub(crate) fn normalize_portable_user(portable: &mut PortableProfile, host_user: &str) {
    if portable.device.user.is_root() {
        portable.device.user = anclav_domain::Device::generate(&mut rand::rng(), host_user).user;
    }
}

pub(crate) fn prune_export_secrets(secrets: &mut ProfileSecrets, portable: &PortableProfile) {
    secrets.disk_key = None;
    if !portable.exit.has_secrets() {
        secrets.exit = ExitSecrets::default();
    }
    if !portable.entry.has_secrets() {
        secrets.entry = ExitSecrets::default();
    }
    secrets.providers.retain(|p, _| portable.providers.contains(p));
    secrets
        .endpoints
        .retain(|n, _| portable.endpoint_keys.contains(n));
    secrets.variables.retain(|n, _| portable.variables.contains(n));
}

pub(crate) fn name_taken(name: &str, profiles: &[Profile]) -> bool {
    let low = name.to_lowercase();
    profiles.iter().any(|p| p.name.to_lowercase() == low)
}

pub(crate) fn non_colliding_name(raw: &str, profiles: &[Profile]) -> String {
    let base = profile_name(raw).unwrap_or_else(|_| "Imported profile".to_owned());
    if !name_taken(&base, profiles) {
        return base;
    }
    for n in 2u32.. {
        let suffix = format!(" ({n})");
        let max_base = PROFILE_NAME_MAX.saturating_sub(suffix.len());
        let trimmed: String = base.chars().take(max_base).collect();
        let candidate = format!("{}{suffix}", trimmed.trim_end());
        if !name_taken(&candidate, profiles) {
            return candidate;
        }
    }
    unreachable!("unbounded counter always finds a free display name")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sparse_disks_of_any_capacity_use_v2_and_user_data_uses_v3() {
        assert_eq!(export_version(BundleDiskMode::None, None, false), 1);
        assert_eq!(export_version(BundleDiskMode::UserData, None, false), 3);
        for gib in [16_u64, 32, 64, 128, 256] {
            let logical_bytes = gib << 30;
            let disk = |allocated_bytes| {
                Some(DiskFileInfo {
                    logical_bytes,
                    allocated_bytes,
                })
            };
            assert_eq!(export_version(BundleDiskMode::FullDisk, disk(4096), false), 2);
            assert_eq!(export_version(BundleDiskMode::FullDisk, disk(0), false), 2);
            assert_eq!(
                export_version(BundleDiskMode::FullDisk, disk(logical_bytes), false),
                1
            );
            assert_eq!(export_version(BundleDiskMode::FullDisk, disk(4096), true), 1);
        }
    }

    #[test]
    fn check_disk_arch_rejects_mismatched_full_disk_and_allows_user_data() {
        let foreign = if host_arch() == "aarch64" { "x86_64" } else { "aarch64" };
        assert!(matches!(
            check_disk_arch(true, Some(foreign)),
            Err(AppError::Bundle(BundleError::DiskArchMismatch { .. }))
        ));
        assert!(check_disk_arch(true, Some(host_arch())).is_ok());
        assert!(check_disk_arch(true, None).is_ok());
        assert!(check_disk_arch(false, Some(foreign)).is_ok());
    }
}
