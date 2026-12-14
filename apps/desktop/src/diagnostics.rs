//! Desktop commands for running structured system health checks (`run_doctor`)
//! and generating/copying a strictly sanitized diagnostic bundle
//! (`Settings → General → Copy sanitized diagnostics`), calling the exact same
//! builders as `anclav doctor` and `anclav bug-report`.

use anclav_app::{MachineRuntime, SecretStore, StoreState};
use anclav_store_fs::Store;
use anclav_store_fs::diagnostics::{
    BugReportInput, CheckStatus, DoctorCheck, DoctorInput, DoctorReport, SecretStoreProbe, build_bug_report,
    run_checks, sanitize,
};
use serde::Serialize;
use tauri::AppHandle;

use crate::agent_ssh;
use crate::clipboard;
use crate::core::Core;
use crate::error::CommandResult;
use crate::off_main;

/// Actionable 1-click UI fix associated with a non-Ok doctor check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DoctorFixAction {
    DownloadImage,
    EnableSsh,
    OpenIntegrations,
    OpenSecrets,
    ClearCaches,
}

/// One structured, sanitized system health check returned to the UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DoctorCheckView {
    pub id: String,
    pub title: String,
    pub status: CheckStatus,
    pub summary: String,
    pub detail: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fix_action: Option<DoctorFixAction>,
}

/// Structured output of `run_doctor`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DoctorReportView {
    pub ok: bool,
    pub checks: Vec<DoctorCheckView>,
}

const fn fix_action_for(id: &str, status: CheckStatus) -> Option<DoctorFixAction> {
    if matches!(status, CheckStatus::Ok) {
        return None;
    }
    match id.as_bytes() {
        b"guest_image" => Some(DoctorFixAction::DownloadImage),
        b"ssh_config" => Some(DoctorFixAction::EnableSsh),
        b"browser_extension" => Some(DoctorFixAction::OpenIntegrations),
        b"secret_store" => Some(DoctorFixAction::OpenSecrets),
        b"disk_space" => Some(DoctorFixAction::ClearCaches),
        _ => None,
    }
}

fn map_check(check: DoctorCheck) -> DoctorCheckView {
    let summary = sanitize(&check.summary);
    let detail = match check.detail.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(extra) => format!("{summary} ({})", sanitize(extra)),
        None => summary.clone(),
    };
    DoctorCheckView {
        fix_action: fix_action_for(check.id, check.status),
        id: check.id.to_owned(),
        title: check.label.to_owned(),
        status: check.status,
        summary,
        detail,
    }
}

pub(crate) fn map_report(report: DoctorReport) -> DoctorReportView {
    let ok = !report.has_failures();
    let checks = report.checks.into_iter().map(map_check).collect();
    DoctorReportView { ok, checks }
}

/// Builds the sanitized diagnostic bundle for `core` (offline so it never blocks).
pub(crate) fn build_report(core: &Core) -> String {
    let secret_store = probe_secret_store(core, None);
    let ssh_include_installed = agent_ssh::include(core).ok().and_then(|inc| inc.installed().ok());
    let build_profile = if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    };
    build_bug_report(&BugReportInput {
        app_version: env!("CARGO_PKG_VERSION"),
        build_profile,
        doctor: DoctorInput {
            layout: &core.layout,
            vmm_path: &core.vmm,
            user_home: None,
            expected_guest_protocol: Some(core.runtime.guest_protocol()),
            ssh_include_installed,
            secret_store,
            offline: true,
        },
    })
}

/// Runs all structured system health checks (including read-only orphan secret
/// detection) and returns strictly sanitized check views with optional fix hints.
pub(crate) fn run_doctor_report(core: &Core) -> DoctorReportView {
    core.prepare_secrets();
    let (orphan_count, orphan_err) = match core.profile_service().orphan_secrets(false) {
        Ok(list) => (Some(list.len()), None),
        Err(err) => (None, Some(err.to_string())),
    };
    let mut secret_store = probe_secret_store(core, orphan_count);
    if let Some(err) = orphan_err {
        secret_store.accessible = false;
        if secret_store.detail.is_none() {
            secret_store.detail = Some(err);
        }
    }
    let ssh_include_installed = agent_ssh::include(core).ok().and_then(|inc| inc.installed().ok());
    let report = run_checks(&DoctorInput {
        layout: &core.layout,
        vmm_path: &core.vmm,
        user_home: None,
        expected_guest_protocol: Some(core.runtime.guest_protocol()),
        ssh_include_installed,
        secret_store,
        offline: true,
    });
    map_report(report)
}

fn probe_secret_store(core: &Core, orphan_count: Option<usize>) -> SecretStoreProbe {
    match core.vault.current() {
        Ok(store) => {
            let backend = match &*store {
                Store::Keychain(_) => anclav_store_fs::local_vault_backend_label(),
                Store::Files(_) => "file vault (test)",
                Store::OnePassword(_) => "1Password",
                Store::Bitwarden(_) => "Bitwarden",
            }
            .to_owned();
            let status = store.status();
            let (accessible, detail) = match status.state {
                StoreState::Ready => (true, None),
                StoreState::Locked => (false, Some("secret store is locked".into())),
                StoreState::NoProgram => (false, Some("secret manager CLI not installed".into())),
                StoreState::SignedOut => (false, Some("not signed in to secret manager".into())),
            };
            SecretStoreProbe {
                backend,
                accessible,
                detail,
                orphan_count,
                removed_orphans: false,
            }
        }
        Err(err) => SecretStoreProbe {
            backend: "secret store".into(),
            accessible: false,
            detail: Some(err.to_string()),
            orphan_count,
            removed_orphans: false,
        },
    }
}

/// Runs structured system health checks and returns sanitized views + fix hints.
#[tauri::command]
pub async fn run_doctor(app: AppHandle) -> CommandResult<DoctorReportView> {
    off_main::run(app, |_, shared| Ok(run_doctor_report(&shared.core))).await
}

/// Builds a sanitized diagnostic report, copies it to the clipboard, and
/// returns the sanitized text.
#[tauri::command]
pub async fn copy_diagnostics(app: AppHandle) -> CommandResult<String> {
    off_main::run(app, |_, shared| {
        let report = build_report(&shared.core);
        clipboard::write(&report)?;
        Ok(report)
    })
    .await
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use anclav_store_fs::{Layout, ProgramDirs, Vault};

    use super::*;

    #[test]
    fn desktop_diagnostics_report_redacts_secrets_ips_and_usernames() {
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        let vault = Vault::for_tests(&layout, ProgramDirs::only(Vec::new()));
        let core = Core::new(layout.clone(), vault, PathBuf::new(), PathBuf::new());

        fs::write(
            layout.app_log(),
            "999 err: Authorization: Bearer sk-ant-secretvalue12345 /Users/alice/x 203.0.113.88\n",
        )
        .unwrap();

        let report = build_report(&core);
        assert!(report.contains("=== anclav diagnostic report ==="), "{report}");
        assert!(report.contains("=== doctor checks ==="), "{report}");
        assert!(!report.contains("sk-ant-secretvalue12345"), "{report}");
        assert!(!report.contains("alice"), "{report}");
        assert!(!report.contains("203.0.113.88"), "{report}");
    }

    #[test]
    fn doctor_report_view_maps_fix_actions_and_sanitizes_sensitive_fields() {
        let raw = DoctorReport {
            checks: vec![
                DoctorCheck {
                    id: "guest_image",
                    label: "Guest image",
                    status: CheckStatus::Fail,
                    summary: "missing image in /Users/alice/data".into(),
                    detail: Some("token sk-ant-supersecret12345 from 203.0.113.42".into()),
                },
                DoctorCheck {
                    id: "ssh_config",
                    label: "SSH config integration",
                    status: CheckStatus::Warn,
                    summary: "Include missing".into(),
                    detail: None,
                },
                DoctorCheck {
                    id: "browser_extension",
                    label: "Browser extension",
                    status: CheckStatus::Warn,
                    summary: "stale manifest".into(),
                    detail: None,
                },
                DoctorCheck {
                    id: "secret_store",
                    label: "Secret store",
                    status: CheckStatus::Fail,
                    summary: "locked".into(),
                    detail: None,
                },
                DoctorCheck {
                    id: "disk_space",
                    label: "Cache & disk space",
                    status: CheckStatus::Warn,
                    summary: "low space".into(),
                    detail: None,
                },
                DoctorCheck {
                    id: "guest_image",
                    label: "Guest image",
                    status: CheckStatus::Ok,
                    summary: "installed".into(),
                    detail: None,
                },
                DoctorCheck {
                    id: "runtime",
                    label: "Runtime (libkrun)",
                    status: CheckStatus::Fail,
                    summary: "missing".into(),
                    detail: None,
                },
            ],
        };

        let view = map_report(raw);
        assert!(!view.ok);
        assert_eq!(view.checks[0].title, "Guest image");
        assert_eq!(view.checks[0].fix_action, Some(DoctorFixAction::DownloadImage));
        assert!(!view.checks[0].summary.contains("alice"));
        assert!(!view.checks[0].detail.contains("alice"));
        assert!(!view.checks[0].detail.contains("sk-ant-supersecret12345"));
        assert!(!view.checks[0].detail.contains("203.0.113.42"));
        assert_eq!(view.checks[1].fix_action, Some(DoctorFixAction::EnableSsh));
        assert_eq!(view.checks[2].fix_action, Some(DoctorFixAction::OpenIntegrations));
        assert_eq!(view.checks[3].fix_action, Some(DoctorFixAction::OpenSecrets));
        assert_eq!(view.checks[4].fix_action, Some(DoctorFixAction::ClearCaches));
        assert_eq!(view.checks[5].fix_action, None);
        assert_eq!(view.checks[6].fix_action, None);

        // Verify snake_case JSON serialization of fixAction and status.
        let json = serde_json::to_value(&view).unwrap();
        assert_eq!(json["checks"][0]["status"], "fail");
        assert_eq!(json["checks"][0]["fixAction"], "download_image");
        assert!(json["checks"][5].get("fixAction").is_none());
    }

    #[test]
    fn run_doctor_report_executes_all_checks_on_temp_core() {
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        let vault = Vault::for_tests(&layout, ProgramDirs::only(Vec::new()));
        let core = Core::new(layout, vault, PathBuf::new(), PathBuf::new());

        let report = run_doctor_report(&core);
        assert_eq!(report.checks.len(), 8);
        assert!(!report.ok);
        let guest = report.checks.iter().find(|c| c.id == "guest_image").unwrap();
        assert_eq!(guest.status, CheckStatus::Fail);
        assert_eq!(guest.fix_action, Some(DoctorFixAction::DownloadImage));
    }
}
