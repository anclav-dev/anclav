//! WSL2 host & nested KVM readiness diagnostics (Win11 x64 vs Win10 / ARM64 / BIOS / VBS / reboot).

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::WIN11_MIN_BUILD;

pub(crate) use crate::diag_parse::decode_wsl_output;
pub use crate::diag_parse::{
    CimProbeOutput, is_wsl_version_outdated, normalize_cpu_vendor, parse_cim_probe_json,
    parse_probe_output, parse_wsl_list_quiet, parse_wsl_version, parse_wsl_version_output,
    parse_wslconfig_nested_disabled,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CpuVirt {
    IntelVmx,
    AmdSvm,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KvmStatus {
    ReadWrite,
    PermissionDenied,
    Missing,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineProbe {
    pub arch: String,
    pub kernel: String,
    pub cpu_virt: CpuVirt,
    pub kvm: KvmStatus,
    pub fuse_rw: bool,
    pub interop_blocked: bool,
    pub engine_version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bundle_sha256: Option<String>,
}

/// Host telemetry needed to classify Windows / WSL2 / nested KVM readiness accurately.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostContext {
    #[serde(default)]
    pub windows_build: u32,
    #[serde(default)]
    pub host_arch: String,
    #[serde(default)]
    pub wslconfig_path: Option<PathBuf>,
    /// `Win32_Processor.VirtualizationFirmwareEnabled` (VT-x / AMD-V in BIOS).
    #[serde(default)]
    pub virtualization_firmware_enabled: Option<bool>,
    /// `Win32_ComputerSystem.HypervisorPresent` (false when reboot pending or hypervisor off).
    #[serde(default)]
    pub hypervisor_present: Option<bool>,
    /// Windows optional feature `VirtualMachinePlatform` enabled state.
    #[serde(default)]
    pub virtual_machine_platform_enabled: Option<bool>,
    /// Windows VBS / Core Isolation Memory Integrity (`Win32_DeviceGuard` status == 2).
    #[serde(default)]
    pub vbs_running: Option<bool>,
    /// Normalized CPU vendor (e.g. `"AMD"`, `"Intel"` from `Win32_Processor.Manufacturer`).
    #[serde(default)]
    pub cpu_vendor: Option<String>,
    /// Parsed version from `wsl --version` (or `"legacy"` when inbox WSL lacks `--version`).
    #[serde(default)]
    pub wsl_version: Option<String>,
}

impl HostContext {
    /// Returns `true` when the detected CPU vendor is AMD (`AuthenticAMD` / `AMD`).
    pub fn is_amd_cpu(&self) -> bool {
        self.cpu_vendor
            .as_deref()
            .is_some_and(|v| v.to_ascii_lowercase().contains("amd"))
    }

    /// Builds a serializable [`HostSummary`] suitable for IPC and UI diagnostics.
    pub fn to_summary(&self, wslconfig_nested_disabled: bool) -> HostSummary {
        HostSummary {
            windows_build: self.windows_build,
            host_arch: self.host_arch.clone(),
            cpu_vendor: self.cpu_vendor.clone(),
            wsl_version: self.wsl_version.clone(),
            virtualization_firmware_enabled: self.virtualization_firmware_enabled,
            hypervisor_present: self.hypervisor_present,
            virtual_machine_platform_enabled: self.virtual_machine_platform_enabled,
            vbs_running: self.vbs_running,
            wslconfig_nested_disabled,
        }
    }
}

/// Serializable host telemetry attached to [`WslReadiness`] for the UI diagnostics drawer.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostSummary {
    pub windows_build: u32,
    pub host_arch: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cpu_vendor: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wsl_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub virtualization_firmware_enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hypervisor_present: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub virtual_machine_platform_enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vbs_running: Option<bool>,
    #[serde(default)]
    pub wslconfig_nested_disabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "reason", rename_all = "snake_case")]
pub enum KvmUnavailableReason {
    WindowsTooOld { build: u32 },
    UnsupportedArch { arch: String },
    BiosVirtualizationDisabled,
    DisabledInWslConfig,
    AmdVbsConflict,
    PermissionDenied,
    BiosOrHypervisorUnavailable { cpu_virt: CpuVirt },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum WslReadiness {
    /// Initial startup state while the Windows shell probes WSL2 and host telemetry.
    #[serde(rename = "checking")]
    Checking,
    /// WSL2 engine is hardened (`interop_blocked`) and `/dev/kvm` is writable.
    Ready {
        probe: EngineProbe,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        host: Option<HostSummary>,
    },
    /// WSL2 engine is hardened without `/dev/kvm`: remote VPS work, local microVMs unavailable.
    RemoteOnly {
        probe: EngineProbe,
        cause: KvmUnavailableReason,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        host: Option<HostSummary>,
    },
    /// WSL2 Linux -> Windows interop is still enabled: refuse to run until hardened.
    InsecureInterop {
        probe: EngineProbe,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        host: Option<HostSummary>,
    },
    /// Virtual Machine Platform / WSL2 is enabled, but the Windows hypervisor is not running yet.
    RebootRequired {
        reason: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        host: Option<HostSummary>,
    },
    /// WSL1 or outdated WSL without nested KVM support.
    WslUpdateRequired {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        current_version: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        host: Option<HostSummary>,
    },
    /// WSL2 is installed, but `anclav-engine` has not been imported yet.
    EngineNotImported {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        host: Option<HostSummary>,
    },
    /// `wsl.exe` is missing or WSL2 is not enabled on Windows.
    WslNotInstalled {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        host: Option<HostSummary>,
    },
    /// Panic-locked by the user: all machines stopped and vault key wiped from WSL2 RAM.
    Locked {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        host: Option<HostSummary>,
    },
    /// An engine setup, probe, or daemon startup stage failed with a concrete error.
    EngineError {
        stage: String,
        detail: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        host: Option<HostSummary>,
    },
}

impl WslReadiness {
    /// Returns `true` only when the WSL2 engine is hardened and `/dev/kvm` is read/write.
    #[must_use]
    pub const fn can_create_local(&self) -> bool {
        matches!(self, Self::Ready { .. })
    }

    /// Returns `true` whenever the WSL2 engine is hardened (local KVM or remote-only VPS mode).
    #[must_use]
    pub const fn can_use_remote(&self) -> bool {
        matches!(self, Self::Ready { .. } | Self::RemoteOnly { .. })
    }
}

/// Evaluates overall readiness from [`HostContext`], `.wslconfig`, and the inside-WSL probe.
pub fn evaluate_readiness(
    host: &HostContext,
    wslconfig_nested_disabled: bool,
    probe: EngineProbe,
) -> WslReadiness {
    let summary = Some(host.to_summary(wslconfig_nested_disabled));
    if !probe.interop_blocked {
        return WslReadiness::InsecureInterop {
            probe,
            host: summary,
        };
    }
    if probe.kernel.starts_with("4.4.") && probe.kernel.contains("Microsoft") {
        return WslReadiness::WslUpdateRequired {
            current_version: host.wsl_version.clone(),
            host: summary,
        };
    }
    if probe.kvm == KvmStatus::ReadWrite {
        return WslReadiness::Ready {
            probe,
            host: summary,
        };
    }
    let cause = classify_kvm_unavailable(host, wslconfig_nested_disabled, &probe);
    WslReadiness::RemoteOnly {
        probe,
        cause,
        host: summary,
    }
}

fn classify_kvm_unavailable(
    host: &HostContext,
    wslconfig_nested_disabled: bool,
    probe: &EngineProbe,
) -> KvmUnavailableReason {
    if !host.host_arch.is_empty()
        && !host.host_arch.eq_ignore_ascii_case("amd64")
        && !host.host_arch.eq_ignore_ascii_case("x86_64")
    {
        return KvmUnavailableReason::UnsupportedArch {
            arch: host.host_arch.clone(),
        };
    }
    if host.windows_build > 0 && host.windows_build < WIN11_MIN_BUILD {
        return KvmUnavailableReason::WindowsTooOld {
            build: host.windows_build,
        };
    }
    if wslconfig_nested_disabled {
        return KvmUnavailableReason::DisabledInWslConfig;
    }
    if probe.kvm == KvmStatus::PermissionDenied {
        return KvmUnavailableReason::PermissionDenied;
    }
    // WMI's `VirtualizationFirmwareEnabled` can read false when Hyper-V already owns the host;
    // only trust `Some(false)` when `hypervisor_present` is not `Some(true)`.
    if host.virtualization_firmware_enabled == Some(false) && host.hypervisor_present != Some(true)
    {
        return KvmUnavailableReason::BiosVirtualizationDisabled;
    }
    if host.is_amd_cpu()
        && host.vbs_running == Some(true)
        && (probe.cpu_virt == CpuVirt::None || probe.kvm == KvmStatus::Missing)
    {
        return KvmUnavailableReason::AmdVbsConflict;
    }
    KvmUnavailableReason::BiosOrHypervisorUnavailable {
        cpu_virt: probe.cpu_virt,
    }
}

/// Returns a structured reason code for [`WslReadiness::RebootRequired`].
pub fn reboot_reason(host: &HostContext) -> String {
    if host.virtualization_firmware_enabled == Some(false) && host.hypervisor_present != Some(true)
    {
        "bios_virtualization_disabled".to_owned()
    } else if host.virtual_machine_platform_enabled == Some(true) {
        "virtual_machine_platform_pending_reboot".to_owned()
    } else {
        "hypervisor_not_running".to_owned()
    }
}

/// Detects WSL2 hypervisor-unavailable error messages returned by `wsl.exe`
/// (including locale-independent Windows HRESULT and HCS error codes).
pub fn is_hypervisor_probe_error(stderr: &str) -> bool {
    let lower = stderr.to_ascii_lowercase();
    lower.contains("0x80370102")
        || lower.contains("0x80370105")
        || lower.contains("0x80370114")
        || lower.contains("hcs_e_hyperv")
        || lower.contains("hcs_e_service_not_available")
        || lower.contains("wsl/service/createinstance")
        || lower.contains("virtual machine platform")
        || lower.contains("hypervisor")
}
