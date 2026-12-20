//! Blocking WSL2 inspection, first-run rootfs import + SHA-256 stamp,
//! and atomic in-place `/usr/lib/anclav/*` sync on bundle upgrades.

use std::path::PathBuf;

use anclav_win_host::{
    ENGINE_DISTRO, EngineManager, EngineProbe, SystemWslRunner, WslReadiness, evaluate_readiness,
    file_sha256_hex, probe_needs_bundle_sync, read_wslconfig_nested_disabled,
};
use tauri::{AppHandle, Manager};

use super::engine_error;
use crate::win_app::host_probe;

const ENGINE_TARBALL: &str = "anclav-engine-linux-x86_64.tar.gz";

enum CimFollowUp {
    ReevaluateRemoteOnly(EngineProbe),
    AttachHostToError { stage: String, detail: String },
    Reinspect,
}

pub(super) fn find_bundled_rootfs(app: &AppHandle) -> Option<PathBuf> {
    let candidate = app.path().resource_dir().ok()?.join(ENGINE_TARBALL);
    candidate.is_file().then_some(candidate)
}

pub(super) fn engine_install_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|p| PathBuf::from(p).join("anclav").join("engine"))
}

/// Inspects WSL2 readiness, imports the bundled rootfs on first run (stamping
/// `.bundle_sha256` without double-extracting), or atomically syncs `/usr/lib/anclav/*`
/// when an existing distro's `.bundle_sha256` differs from the bundled tarball.
/// Returns `(readiness, synced)` where `synced == true` signals that a running
/// `anclav-daemon` must be restarted onto the newly synced binary.
pub(super) fn inspect_and_import(
    tarball: Option<PathBuf>,
    install_dir: Option<PathBuf>,
) -> (WslReadiness, bool) {
    let mut host = host_probe::fast_host_context();
    let nested_disabled = host.wslconfig_path.as_deref().is_some_and(read_wslconfig_nested_disabled);
    let mgr = match EngineManager::new(ENGINE_DISTRO, SystemWslRunner) {
        Ok(m) => m,
        Err(err) => return (engine_error("inspect", err.to_string(), Some(host.to_summary(nested_disabled))), false),
    };

    let mut imported_sha: Option<String> = None;
    let mut synced = false;
    let mut inspected = mgr.inspect(&host);
    if matches!(inspected, Ok(WslReadiness::EngineNotImported { .. }))
        && let (Some(tar), Some(dir)) = (tarball.as_deref(), install_dir.as_deref())
    {
        match mgr.ensure_imported(dir, tar) {
            Ok(true) => {
                let sha = match file_sha256_hex(tar) {
                    Ok(s) => s,
                    Err(err) => return (engine_error("sync", err.to_string(), Some(host.to_summary(nested_disabled))), false),
                };
                if let Err(err) = mgr.stamp_bundle_sha256(&sha) {
                    return (engine_error("sync", err.to_string(), Some(host.to_summary(nested_disabled))), false);
                }
                imported_sha = Some(sha);
            }
            Ok(false) => {}
            Err(err) => return (engine_error("import", err.to_string(), Some(host.to_summary(nested_disabled))), false),
        }
        inspected = mgr.inspect(&host);
    }

    let sync_plan = match (&inspected, tarball.as_deref()) {
        (Ok(readiness), Some(tar)) if readiness.can_use_remote() => {
            let sha = match imported_sha {
                Some(s) => s,
                None => match file_sha256_hex(tar) {
                    Ok(s) => s,
                    Err(err) => return (engine_error("sync", err.to_string(), Some(host.to_summary(nested_disabled))), false),
                },
            };
            probe_needs_bundle_sync(readiness, &sha).then_some((tar, sha))
        }
        _ => None,
    };
    if let Some((tar, sha)) = sync_plan {
        if let Err(err) = mgr.sync_engine_binaries(tar, &sha) {
            return (engine_error("sync", err.to_string(), Some(host.to_summary(nested_disabled))), false);
        }
        synced = true;
        inspected = mgr.inspect(&host);
    }

    let follow_up = match inspected {
        Ok(readiness) if !host_probe::needs_cim_enrichment(&readiness) => return (readiness, synced),
        Ok(WslReadiness::RemoteOnly { probe, .. }) => CimFollowUp::ReevaluateRemoteOnly(probe),
        Ok(WslReadiness::EngineError { stage, detail, .. }) => CimFollowUp::AttachHostToError { stage, detail },
        Err(err) => CimFollowUp::AttachHostToError { stage: "inspect".to_owned(), detail: err.to_string() },
        Ok(_) => CimFollowUp::Reinspect,
    };

    // Slow path: disambiguate BIOS/Hypervisor/VMP/VBS telemetry with a 6s-bounded CIM query.
    host_probe::enrich_with_cim(&mut host);
    let readiness = match follow_up {
        CimFollowUp::ReevaluateRemoteOnly(probe) => evaluate_readiness(&host, nested_disabled, probe),
        CimFollowUp::AttachHostToError { stage, detail } => engine_error(&stage, detail, Some(host.to_summary(nested_disabled))),
        CimFollowUp::Reinspect => mgr
            .inspect(&host)
            .unwrap_or_else(|err| engine_error("inspect", err.to_string(), Some(host.to_summary(nested_disabled)))),
    };
    (readiness, synced)
}
