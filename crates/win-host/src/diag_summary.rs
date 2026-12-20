//! Structured per-check diagnostic summary built from [`WslReadiness`].

use serde::{Deserialize, Serialize};

use crate::WIN11_MIN_BUILD;
use crate::diag::{CpuVirt, EngineProbe, HostSummary, KvmStatus, KvmUnavailableReason, WslReadiness};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckStatus {
    Ok,
    Warn,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckItem {
    pub id: String,
    pub label: String,
    pub status: CheckStatus,
    pub detail: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fix_command: Option<String>,
}

fn item(
    id: &str,
    label: &str,
    status: CheckStatus,
    detail: impl Into<String>,
    fix_command: Option<&str>,
) -> CheckItem {
    CheckItem {
        id: id.to_owned(),
        label: label.to_owned(),
        status,
        detail: detail.into(),
        fix_command: fix_command.map(ToOwned::to_owned),
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WinDiagnosticSummary {
    pub checks: Vec<CheckItem>,
}

impl WslReadiness {
    /// Returns the attached Windows host summary if available.
    pub fn host_summary(&self) -> Option<&HostSummary> {
        match self {
            Self::Checking => None,
            Self::Ready { host, .. }
            | Self::RemoteOnly { host, .. }
            | Self::InsecureInterop { host, .. }
            | Self::RebootRequired { host, .. }
            | Self::WslUpdateRequired { host, .. }
            | Self::EngineNotImported { host }
            | Self::WslNotInstalled { host }
            | Self::Locked { host }
            | Self::EngineError { host, .. } => host.as_ref(),
        }
    }

    /// Returns the inside-WSL engine probe if the engine was reachable.
    pub fn probe(&self) -> Option<&EngineProbe> {
        match self {
            Self::Ready { probe, .. }
            | Self::RemoteOnly { probe, .. }
            | Self::InsecureInterop { probe, .. } => Some(probe),
            Self::Checking
            | Self::RebootRequired { .. }
            | Self::WslUpdateRequired { .. }
            | Self::EngineNotImported { .. }
            | Self::WslNotInstalled { .. }
            | Self::Locked { .. }
            | Self::EngineError { .. } => None,
        }
    }

    /// Produces a deterministic list of host & WSL2 check items with actionable fix commands.
    pub fn diagnostic_summary(&self) -> WinDiagnosticSummary {
        let mut checks = Vec::new();
        if let Some(host) = self.host_summary() {
            push_host_checks(&mut checks, host, self);
        }
        push_wsl_check(&mut checks, self);
        if let Some(probe) = self.probe() {
            push_probe_checks(&mut checks, probe, self);
        }
        WinDiagnosticSummary { checks }
    }
}

fn push_host_checks(checks: &mut Vec<CheckItem>, host: &HostSummary, readiness: &WslReadiness) {
    let arch_ok = host.host_arch.is_empty()
        || host.host_arch.eq_ignore_ascii_case("amd64")
        || host.host_arch.eq_ignore_ascii_case("x86_64");
    let build_ok = host.windows_build == 0 || host.windows_build >= WIN11_MIN_BUILD;
    let os_status = if arch_ok && build_ok {
        CheckStatus::Ok
    } else {
        CheckStatus::Warn
    };
    let os_detail = if host.windows_build > 0 {
        format!("Build {} ({})", host.windows_build, host.host_arch)
    } else {
        host.host_arch.clone()
    };
    checks.push(item("windows_os", "Windows OS", os_status, os_detail, None));

    if let Some(present) = host.hypervisor_present {
        checks.push(item(
            "hypervisor",
            "Windows hypervisor",
            if present {
                CheckStatus::Ok
            } else {
                CheckStatus::Error
            },
            if present { "Active" } else { "Not running" },
            (!present).then_some("bcdedit /set hypervisorlaunchtype auto"),
        ));
    }

    if host.virtualization_firmware_enabled == Some(false) && host.hypervisor_present != Some(true)
    {
        checks.push(item(
            "bios_virt",
            "BIOS virtualization",
            CheckStatus::Error,
            "Disabled (VT-x / AMD-V)",
            None,
        ));
    }

    if host.wslconfig_nested_disabled {
        checks.push(item(
            "wslconfig",
            ".wslconfig nestedVirtualization",
            CheckStatus::Error,
            "Disabled",
            Some(r"notepad %USERPROFILE%\.wslconfig"),
        ));
    }

    if host.vbs_running == Some(true) {
        let amd_conflict = matches!(
            readiness,
            WslReadiness::RemoteOnly {
                cause: KvmUnavailableReason::AmdVbsConflict,
                ..
            }
        );
        checks.push(item(
            "vbs",
            "Core Isolation (VBS)",
            if amd_conflict {
                CheckStatus::Warn
            } else {
                CheckStatus::Ok
            },
            if amd_conflict {
                "Running (conflicts with AMD nested SVM)"
            } else {
                "Running"
            },
            None,
        ));
    }
}

fn push_wsl_check(checks: &mut Vec<CheckItem>, readiness: &WslReadiness) {
    let host_wsl = readiness
        .host_summary()
        .and_then(|h| h.wsl_version.as_deref());
    let entry = match readiness {
        WslReadiness::Checking => item(
            "wsl2",
            "WSL2 engine",
            CheckStatus::Warn,
            "Checking environment…",
            None,
        ),
        WslReadiness::WslNotInstalled { .. } => item(
            "wsl2",
            "WSL2",
            CheckStatus::Error,
            "Not installed",
            Some("wsl --install --no-distribution"),
        ),
        WslReadiness::WslUpdateRequired {
            current_version, ..
        } => item(
            "wsl2",
            "WSL2",
            CheckStatus::Error,
            current_version
                .as_deref()
                .map_or_else(|| "Legacy WSL".to_owned(), |v| format!("Outdated ({v})")),
            Some("wsl --update"),
        ),
        WslReadiness::RebootRequired { reason, .. } => item(
            "wsl2",
            "WSL2",
            CheckStatus::Error,
            format!("Restart required ({reason})"),
            Some("bcdedit /set hypervisorlaunchtype auto"),
        ),
        WslReadiness::EngineNotImported { .. } => item(
            "wsl2",
            "WSL2 engine",
            CheckStatus::Warn,
            "Not imported",
            None,
        ),
        WslReadiness::Locked { .. } => item(
            "wsl2",
            "WSL2 engine",
            CheckStatus::Warn,
            "Locked (vault key wiped from WSL2 memory)",
            None,
        ),
        WslReadiness::EngineError { stage, detail, .. } => {
            let msg = if stage.is_empty() {
                detail.clone()
            } else {
                format!("{stage}: {detail}")
            };
            item("wsl2", "WSL2 engine", CheckStatus::Error, msg, None)
        }
        WslReadiness::Ready { probe, .. }
        | WslReadiness::RemoteOnly { probe, .. }
        | WslReadiness::InsecureInterop { probe, .. } => item(
            "wsl2",
            "WSL2 kernel",
            CheckStatus::Ok,
            match host_wsl {
                Some(v) => format!("{v} ({})", probe.kernel),
                None => probe.kernel.clone(),
            },
            None,
        ),
    };
    checks.push(entry);
}

fn push_probe_checks(checks: &mut Vec<CheckItem>, probe: &EngineProbe, readiness: &WslReadiness) {
    let cpu_detail = match probe.cpu_virt {
        CpuVirt::IntelVmx => "Intel VT-x (vmx)",
        CpuVirt::AmdSvm => "AMD-V (svm)",
        CpuVirt::None if probe.kvm == KvmStatus::ReadWrite => "Available via /dev/kvm",
        CpuVirt::None => "None exposed",
    };
    checks.push(item(
        "cpu_virt",
        "Nested CPU virtualization",
        if probe.cpu_virt == CpuVirt::None && probe.kvm != KvmStatus::ReadWrite {
            CheckStatus::Warn
        } else {
            CheckStatus::Ok
        },
        cpu_detail,
        None,
    ));

    let (kvm_status, kvm_detail, kvm_fix) = match probe.kvm {
        KvmStatus::ReadWrite => (CheckStatus::Ok, "Read/write", None),
        KvmStatus::PermissionDenied => (
            CheckStatus::Error,
            "Permission denied",
            Some("wsl --shutdown"),
        ),
        KvmStatus::Missing => {
            let fix = match readiness {
                WslReadiness::RemoteOnly {
                    cause: KvmUnavailableReason::DisabledInWslConfig,
                    ..
                } => Some(r"notepad %USERPROFILE%\.wslconfig"),
                _ => None,
            };
            (CheckStatus::Warn, "Unavailable", fix)
        }
    };
    checks.push(item("kvm", "/dev/kvm", kvm_status, kvm_detail, kvm_fix));

    checks.push(item(
        "fuse",
        "/dev/fuse",
        if probe.fuse_rw {
            CheckStatus::Ok
        } else {
            CheckStatus::Warn
        },
        if probe.fuse_rw {
            "Read/write"
        } else {
            "Missing"
        },
        (!probe.fuse_rw).then_some("wsl --update"),
    ));

    checks.push(item(
        "interop",
        "Windows interop isolation",
        if probe.interop_blocked {
            CheckStatus::Ok
        } else {
            CheckStatus::Error
        },
        if probe.interop_blocked {
            "Blocked"
        } else {
            "Exposed (ensure /etc/wsl.conf sets [interop] enabled=false, then restart WSL)"
        },
        (!probe.interop_blocked).then_some("wsl --shutdown"),
    ));
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn cpu_virt_none_with_rw_kvm_reports_available_via_dev_kvm() {
        let probe = EngineProbe {
            arch: "x86_64".into(),
            kernel: "6.6.87-microsoft-standard-WSL2".into(),
            cpu_virt: CpuVirt::None,
            kvm: KvmStatus::ReadWrite,
            fuse_rw: true,
            interop_blocked: true,
            engine_version: "0.4.0".into(),
            bundle_sha256: None,
        };
        let ready = WslReadiness::Ready { probe: probe.clone(), host: None };
        let cpu_ok = ready
            .diagnostic_summary()
            .checks
            .into_iter()
            .find(|c| c.id == "cpu_virt")
            .expect("cpu_virt check");
        assert_eq!(cpu_ok.status, CheckStatus::Ok);
        assert_eq!(cpu_ok.detail, "Available via /dev/kvm");

        let no_kvm = WslReadiness::RemoteOnly {
            cause: KvmUnavailableReason::BiosOrHypervisorUnavailable { cpu_virt: CpuVirt::None },
            probe: EngineProbe { kvm: KvmStatus::Missing, ..probe },
            host: None,
        };
        let cpu_warn = no_kvm
            .diagnostic_summary()
            .checks
            .into_iter()
            .find(|c| c.id == "cpu_virt")
            .expect("cpu_virt check");
        assert_eq!(cpu_warn.status, CheckStatus::Warn);
        assert_eq!(cpu_warn.detail, "None exposed");
    }
}
