//! Pre-start host RAM and disk space check for local machines.
//!
//! Protects 8–16 GB computers from unintentional memory overcommitment or
//! low-disk failures while letting users proceed with «Start anyway».
//! Remote server profiles are never checked against local host resources.

use anclav_app::{ProfileStore, RuntimeStatus};
use anclav_store_fs::diagnostics::{host_available_memory_bytes, host_memory_bytes, volume_space};
use serde::Serialize;
use crate::AppHandle;

use crate::core::Core;
use crate::error::CommandResult;
use crate::machines::Machines;
use crate::off_main;
use crate::views::Doing;

const MIB: u64 = 1 << 20;
/// Warn when projected allocated VM RAM exceeds 75% of host physical RAM.
const RAM_WARN_SHARE_PERCENT: u64 = 75;
/// Always leave at least 2 GiB of physical RAM headroom for the host OS.
const MIN_HOST_OS_HEADROOM_MIB: u64 = 2048;
/// Warn when live available RAM cannot cover the new VM plus 1 GiB headroom.
const MIN_LIVE_AVAIL_HEADROOM_MIB: u64 = 1024;
/// Warn when free space on the data volume drops below 4 GB (decimal, matching Finder).
const LOW_DISK_WARN_MIB: u64 = 4_000_000_000_u64.div_ceil(MIB);

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StartResourceCheck {
    pub ok: bool,
    pub warnings: Vec<ResourceWarning>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", tag = "code")]
pub enum ResourceWarning {
    #[serde(rename_all = "camelCase")]
    LowRam {
        profile_mib: u64,
        running_vms_mib: u64,
        projected_vms_mib: u64,
        host_total_mib: u64,
        #[serde(skip_serializing_if = "Option::is_none")]
        host_available_mib: Option<u64>,
    },
    #[serde(rename_all = "camelCase")]
    LowDisk { free_mib: u64, threshold_mib: u64 },
}

/// Pure host-resource evaluation for deterministic testing across 8–32 GB machines.
#[must_use]
pub(crate) fn evaluate_start_resources(
    profile_mib: u64,
    running_vms_mib: u64,
    host_total_mib: Option<u64>,
    host_available_mib: Option<u64>,
    disk_free_mib: Option<u64>,
) -> StartResourceCheck {
    let mut warnings = Vec::new();
    if let Some(total) = host_total_mib
        && total > 0
    {
        let projected = running_vms_mib.saturating_add(profile_mib);
        let over_share = projected.saturating_mul(100) > total.saturating_mul(RAM_WARN_SHARE_PERCENT);
        let low_headroom = total.saturating_sub(projected) < MIN_HOST_OS_HEADROOM_MIB;
        let low_live = host_available_mib
            .is_some_and(|avail| avail < profile_mib.saturating_add(MIN_LIVE_AVAIL_HEADROOM_MIB));
        if over_share || low_headroom || low_live {
            warnings.push(ResourceWarning::LowRam {
                profile_mib,
                running_vms_mib,
                projected_vms_mib: projected,
                host_total_mib: total,
                host_available_mib,
            });
        }
    }
    if let Some(free_mib) = disk_free_mib
        && free_mib < LOW_DISK_WARN_MIB
    {
        warnings.push(ResourceWarning::LowDisk {
            free_mib,
            threshold_mib: LOW_DISK_WARN_MIB,
        });
    }
    StartResourceCheck {
        ok: warnings.is_empty(),
        warnings,
    }
}

fn check_for_profile(core: &Core, machines: &Machines, id: &str) -> CommandResult<StartResourceCheck> {
    let target = core.profile(id)?;
    // Remote server VMs consume the server's RAM/disk, never this computer's.
    if !target.location.is_local() {
        return Ok(StartResourceCheck {
            ok: true,
            warnings: Vec::new(),
        });
    }
    if matches!(
        core.runtime.reported_status_for(&target),
        Ok(RuntimeStatus::Running { .. })
    ) {
        return Ok(StartResourceCheck {
            ok: true,
            warnings: Vec::new(),
        });
    }
    let running_vms_mib = active_local_vm_mib(core, machines, &target.id)?;
    let host_total_mib = host_memory_bytes().map(|b| b / MIB);
    let host_available_mib = host_available_memory_bytes().map(|b| b / MIB);
    let disk_free_mib = volume_space(core.layout.home()).map(|(_, free)| free / MIB);
    Ok(evaluate_start_resources(
        u64::from(target.resources.memory_mib),
        running_vms_mib,
        host_total_mib,
        host_available_mib,
        disk_free_mib,
    ))
}

/// Sums allocated RAM (MiB) of all other local profiles that are currently
/// running or mid-start (`Doing::Starting`), preventing concurrent-start races.
fn active_local_vm_mib(
    core: &Core,
    machines: &Machines,
    exclude: &anclav_domain::ProfileId,
) -> CommandResult<u64> {
    let mut total = 0u64;
    for p in core.profiles.list()? {
        if p.id == *exclude || !p.location.is_local() {
            continue;
        }
        let running = matches!(
            core.runtime.reported_status_for(&p),
            Ok(RuntimeStatus::Running { .. })
        );
        let starting = machines.doing(p.id.as_str()) == Some(Doing::Starting);
        if running || starting {
            total = total.saturating_add(u64::from(p.resources.memory_mib));
        }
    }
    Ok(total)
}

/// Pre-flight check invoked before starting a machine from the UI.
#[tauri::command]
pub async fn check_start_resources(app: AppHandle, id: String) -> CommandResult<StartResourceCheck> {
    off_main::run(app, move |_, shared| {
        check_for_profile(&shared.core, &shared.machines, &id)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warns_on_8gb_machine_when_second_vm_exceeds_headroom() {
        // 8 GiB host, 4 GiB already running, starting another 4 GiB VM -> 8 GiB / 8 GiB.
        let res = evaluate_start_resources(4096, 4096, Some(8192), Some(3072), Some(20_000));
        assert!(!res.ok);
        assert_eq!(
            res.warnings,
            vec![ResourceWarning::LowRam {
                profile_mib: 4096,
                running_vms_mib: 4096,
                projected_vms_mib: 8192,
                host_total_mib: 8192,
                host_available_mib: Some(3072),
            }]
        );
    }

    #[test]
    fn warns_on_16gb_machine_when_exceeding_75_percent_or_live_memory_low() {
        // 16 GiB host, 10 GiB running, starting 4 GiB -> 14 GiB (> 12 GiB = 75%).
        let over = evaluate_start_resources(4096, 10_240, Some(16_384), Some(6144), Some(40_000));
        assert!(!over.ok);
        assert!(matches!(
            over.warnings.as_slice(),
            [ResourceWarning::LowRam { .. }]
        ));

        // 16 GiB host, 0 running, starting 4 GiB, comfortable share (25%) and plenty live avail.
        let fine = evaluate_start_resources(4096, 0, Some(16_384), Some(8192), Some(40_000));
        assert!(fine.ok);
        assert!(fine.warnings.is_empty());

        // 16 GiB host, 0 running, starting 4 GiB, but only 2.5 GiB currently available (< 4+1 GiB).
        let pressure = evaluate_start_resources(4096, 0, Some(16_384), Some(2560), Some(40_000));
        assert!(!pressure.ok);
        assert!(matches!(
            pressure.warnings.as_slice(),
            [ResourceWarning::LowRam { .. }]
        ));
    }

    #[test]
    fn warns_on_low_disk_independently_and_together_with_low_ram() {
        let disk_only = evaluate_start_resources(2048, 0, Some(32_768), Some(20_000), Some(2500));
        assert!(!disk_only.ok);
        assert_eq!(
            disk_only.warnings,
            vec![ResourceWarning::LowDisk {
                free_mib: 2500,
                threshold_mib: LOW_DISK_WARN_MIB,
            }]
        );

        let both = evaluate_start_resources(6144, 2048, Some(8192), Some(2048), Some(1500));
        assert!(!both.ok);
        assert_eq!(both.warnings.len(), 2);
    }

    #[test]
    fn remote_server_profile_never_warns_about_local_resources() {
        use anclav_app::ProfileStore;
        use anclav_domain::{Location, ServerId};
        use anclav_store_fs::{Layout, ProgramDirs, Vault};
        use rand::SeedableRng;
        use rand::rngs::StdRng;
        use std::path::PathBuf;

        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        let vault = Vault::for_tests(&layout, ProgramDirs::only(Vec::new()));
        let core = Core::new(layout, vault, PathBuf::new(), PathBuf::new());
        let mut rng = StdRng::seed_from_u64(7);
        let mut p = core.profile_service().create("RemoteBox", &mut rng).unwrap();
        p.location = Location::Server(ServerId::generate(&mut rng));
        p.resources.memory_mib = 65_536;
        core.profiles.save(&p).unwrap();

        let machines = Machines::default();
        let res = check_for_profile(&core, &machines, p.id.as_str()).unwrap();
        assert!(res.ok);
        assert!(res.warnings.is_empty());
    }

    #[test]
    fn counts_starting_local_vms_in_active_ram_total() {
        use anclav_app::ProfileStore;
        use anclav_store_fs::{Layout, ProgramDirs, Vault};
        use rand::SeedableRng;
        use rand::rngs::StdRng;
        use std::path::PathBuf;

        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        let vault = Vault::for_tests(&layout, ProgramDirs::only(Vec::new()));
        let core = Core::new(layout, vault, PathBuf::new(), PathBuf::new());
        let mut rng = StdRng::seed_from_u64(19);
        let mut a = core.profile_service().create("Alpha", &mut rng).unwrap();
        a.resources.memory_mib = 4096;
        core.profiles.save(&a).unwrap();
        let b = core.profile_service().create("Beta", &mut rng).unwrap();

        let machines = Machines::default();
        assert_eq!(active_local_vm_mib(&core, &machines, &b.id).unwrap(), 0);
        let _starting = machines.begin(a.id.as_str(), Doing::Starting).unwrap();
        assert_eq!(active_local_vm_mib(&core, &machines, &b.id).unwrap(), 4096);
    }
}
