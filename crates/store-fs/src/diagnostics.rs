//! Shared system health checks (`anclav doctor`) and sanitized bug-report
//! generation (`anclav bug-report` + desktop «Copy sanitized diagnostics»).

#[path = "diagnostics_checks.rs"]
mod checks;
#[path = "diagnostics_host.rs"]
mod host;
#[path = "diagnostics_redact.rs"]
mod redact;
#[path = "diagnostics_runtime.rs"]
mod runtime;

use std::fmt::Write as _;
use std::path::Path;

use serde::Serialize;

use crate::images::FsImages;
use crate::layout::Layout;
use crate::settings::{FsSettings, Settings};

pub use host::{
    HostSnapshot, dir_size_bytes, format_bytes, host_available_memory_bytes, host_memory_bytes,
    host_snapshot, latest_vmm_log, tail_lines_bounded, volume_space,
};
pub use redact::{redact_proxy_url, sanitize};

const GIB: u64 = 1 << 30;
/// Warn when free space on the data volume drops below 4 GiB.
pub const LOW_DISK_WARN_BYTES: u64 = 4 * GIB;
/// Lines included from each log file in a bug report.
pub const LOG_TAIL_LINES: usize = 50;
/// Upper bound on bytes read from the tail of a log file (64 KiB).
pub const LOG_TAIL_MAX_BYTES: u64 = 64 * 1024;

/// Health status for one diagnostic check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum CheckStatus {
    Ok,
    Warn,
    Fail,
}

impl CheckStatus {
    #[must_use]
    pub const fn tag(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Warn => "warn",
            Self::Fail => "fail",
        }
    }
}

/// One structured check in [`DoctorReport`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DoctorCheck {
    pub id: &'static str,
    pub label: &'static str,
    pub status: CheckStatus,
    pub summary: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// Complete structured output of [`run_checks`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DoctorReport {
    pub checks: Vec<DoctorCheck>,
}

impl DoctorReport {
    #[must_use]
    pub fn has_failures(&self) -> bool {
        self.checks.iter().any(|c| c.status == CheckStatus::Fail)
    }
}

/// Secret store health details supplied by the composition root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecretStoreProbe {
    pub backend: String,
    pub accessible: bool,
    pub detail: Option<String>,
    pub orphan_count: Option<usize>,
    pub removed_orphans: bool,
}

/// Inputs required to run the full set of system health checks.
#[derive(Debug, Clone)]
pub struct DoctorInput<'a> {
    pub layout: &'a Layout,
    pub vmm_path: &'a Path,
    pub user_home: Option<&'a Path>,
    pub expected_guest_protocol: Option<u32>,
    pub ssh_include_installed: Option<bool>,
    pub secret_store: SecretStoreProbe,
    pub offline: bool,
}

/// Inputs for generating a sanitized diagnostic bundle.
#[derive(Debug, Clone)]
pub struct BugReportInput<'a> {
    pub app_version: &'a str,
    pub build_profile: &'a str,
    pub doctor: DoctorInput<'a>,
}

/// Runs all 8 structured system health checks and sanitizes their text fields.
#[must_use]
pub fn run_checks(input: &DoctorInput<'_>) -> DoctorReport {
    checks_with(input, input.offline.then_some(checks::SKIPPED_OFFLINE))
}

fn checks_with(input: &DoctorInput<'_>, network_not_probed: Option<&str>) -> DoctorReport {
    let loaded = FsSettings::new(input.layout.clone()).load();
    // Unreadable settings are reported as such, never as "no entry hop".
    let settings = loaded.as_ref().map_or_else(|_| Settings::default(), Clone::clone);
    DoctorReport {
        checks: vec![
            runtime::check_hypervisor(input.vmm_path),
            runtime::check_runtime(input.vmm_path),
            checks::check_guest_image(input.layout, input.expected_guest_protocol),
            checks::check_disk_space(input.layout),
            checks::check_network(loaded.as_ref().ok(), network_not_probed),
            checks::check_secret_store(input.layout, &input.secret_store),
            checks::check_browser_extension(input.layout, input.user_home),
            checks::check_ssh_config(input.layout, settings.ssh_config, input.ssh_include_installed),
        ],
    }
}

/// Builds a strictly sanitized diagnostic bundle for `anclav bug-report` and
/// the desktop «Copy sanitized diagnostics» button.
#[must_use]
pub fn build_bug_report(input: &BugReportInput<'_>) -> String {
    // A bug report never probes the network (it is made to be shared).
    let report = checks_with(&input.doctor, Some(checks::NOT_IN_BUG_REPORTS));
    let snap = host_snapshot(input.doctor.layout.home());
    let image = FsImages::new(input.doctor.layout.clone())
        .current_info()
        .ok()
        .flatten();

    let mut out = String::with_capacity(4096);
    let _ = writeln!(out, "=== anclav diagnostic report ===");
    let _ = writeln!(out, "version: {} ({})", input.app_version, input.build_profile);
    let _ = writeln!(out);
    let _ = writeln!(out, "=== system ===");
    let _ = writeln!(out, "os: {}", snap.os);
    let _ = writeln!(out, "arch: {}", snap.arch);
    let _ = writeln!(out, "cpu: {}", snap.cpu);
    let ram_total = snap
        .ram_total_bytes
        .map_or_else(|| "unknown".into(), format_bytes);
    let ram_avail = snap
        .ram_available_bytes
        .map_or_else(|| "unknown".into(), format_bytes);
    let _ = writeln!(out, "ram: total {ram_total}, available {ram_avail}");
    let disk_total = snap
        .disk_total_bytes
        .map_or_else(|| "unknown".into(), format_bytes);
    let disk_free = snap
        .disk_free_bytes
        .map_or_else(|| "unknown".into(), format_bytes);
    let _ = writeln!(out, "disk: total {disk_total}, free {disk_free}");
    let _ = writeln!(out);
    let _ = writeln!(out, "=== guest image ===");
    match image {
        Some(info) => {
            let _ = writeln!(out, "id: {}", info.id);
            let _ = writeln!(out, "kernel: {}", info.manifest.kernel_release);
            let _ = writeln!(out, "built_at: {}", info.manifest.built_at);
            let _ = writeln!(
                out,
                "guest_protocol: {}",
                info.manifest
                    .guest_protocol
                    .map_or_else(|| "unknown".into(), |p| p.to_string())
            );
            let _ = writeln!(out, "browser_layer: {}", info.has_browser_layer);
        }
        None => {
            let _ = writeln!(out, "installed: none");
        }
    }
    let _ = writeln!(out);
    let _ = writeln!(out, "=== doctor checks ===");
    for c in &report.checks {
        let _ = writeln!(out, "[{}] {}: {}", c.status.tag(), c.label, c.summary);
        if let Some(detail) = &c.detail {
            let _ = writeln!(out, "    {detail}");
        }
    }
    let _ = writeln!(out);
    append_log_section(&mut out, "app.log", Some(&input.doctor.layout.app_log()));
    let _ = writeln!(out);
    let latest_vmm = latest_vmm_log(&input.doctor.layout.runs());
    append_log_section(&mut out, "latest vmm.log", latest_vmm.as_deref());

    sanitize(&out)
}

fn append_log_section(out: &mut String, title: &str, path: Option<&Path>) {
    let _ = writeln!(out, "=== {title} (last {LOG_TAIL_LINES} lines) ===");
    let Some(path) = path else {
        let _ = writeln!(out, "(not found)");
        return;
    };
    match tail_lines_bounded(path, LOG_TAIL_LINES, LOG_TAIL_MAX_BYTES) {
        Some(lines) if !lines.is_empty() => {
            for line in lines {
                let _ = writeln!(out, "{line}");
            }
        }
        Some(_) => {
            let _ = writeln!(out, "(empty)");
        }
        None => {
            let _ = writeln!(out, "(not found)");
        }
    }
}

#[cfg(test)]
#[path = "diagnostics_tests.rs"]
mod tests;
