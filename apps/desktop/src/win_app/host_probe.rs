//! Lazy Windows host telemetry probe for WSL2 & nested KVM readiness diagnostics.
//!
//! Fast path reads the Windows build number directly from the registry (`< 0.5ms`,
//! falling back to `cmd.exe /C ver` only if registry fails) and probes `wsl.exe --version`,
//! skipping `PowerShell` completely on healthy Windows 11 hosts. When WSL2 or `/dev/kvm`
//! is unavailable, [`enrich_with_cim`] runs a single timeout-bounded (`6s`) hidden
//! `PowerShell` CIM query for BIOS/Hyper-V/VBS/VMP/CPU vendor diagnostics.

use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use anclav_win_host::{
    CimProbeOutput, HostContext, KvmUnavailableReason, WslReadiness, normalize_cpu_vendor,
    parse_cim_probe_json, parse_wsl_version_output, wsl_version_spec,
};

use crate::win_app::os_ops::system32_exe;
use crate::win_app::win32_ffi;

#[cfg(target_os = "windows")]
use crate::win_app::CREATE_NO_WINDOW;

const CIM_PROBE_TIMEOUT: Duration = Duration::from_secs(6);
const WSL_VERSION_TIMEOUT: Duration = Duration::from_secs(5);
const CMD_VER_TIMEOUT: Duration = Duration::from_secs(3);
const POLL_INTERVAL: Duration = Duration::from_millis(25);

const PS_HOST_CIM_PROBE: &str = concat!(
    "$ErrorActionPreference = 'SilentlyContinue'; ",
    "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; ",
    "$cpu = Get-CimInstance -ClassName Win32_Processor | Select-Object -First 1; ",
    "$cs = Get-CimInstance -ClassName Win32_ComputerSystem | Select-Object -First 1; ",
    "$os = Get-CimInstance -ClassName Win32_OperatingSystem | Select-Object -First 1; ",
    "$dg = Get-CimInstance -Namespace root\\Microsoft\\Windows\\DeviceGuard -ClassName Win32_DeviceGuard | Select-Object -First 1; ",
    "$hv = if ($cs -and $null -ne $cs.HypervisorPresent) { [bool]$cs.HypervisorPresent } else { $null }; ",
    "$vmp = if ($hv -eq $false) { Get-CimInstance -ClassName Win32_OptionalFeature -Filter \"Name='VirtualMachinePlatform'\" | Select-Object -First 1 } else { $null }; ",
    "[PSCustomObject]@{ ",
    "build = if ($os -and $os.BuildNumber) { [int]$os.BuildNumber } else { $null }; ",
    "cpu_vendor = if ($cpu -and $cpu.Manufacturer) { [string]$cpu.Manufacturer } else { $null }; ",
    "virt_fw = if ($cpu -and $null -ne $cpu.VirtualizationFirmwareEnabled) { [bool]$cpu.VirtualizationFirmwareEnabled } else { $null }; ",
    "hypervisor = $hv; ",
    "vbs = if ($dg -and $null -ne $dg.VirtualizationBasedSecurityStatus) { [int]$dg.VirtualizationBasedSecurityStatus -eq 2 } else { $null }; ",
    "vmp = if ($vmp -and $null -ne $vmp.InstallState) { [int]$vmp.InstallState -eq 1 } else { $null } ",
    "} | ConvertTo-Json -Compress"
);

/// Fast-path host context (`< 1ms` registry build + `wsl --version`, zero `PowerShell`).
pub(crate) fn fast_host_context() -> HostContext {
    let wslconfig_path =
        std::env::var_os("USERPROFILE").map(|p| PathBuf::from(p).join(".wslconfig"));
    let host_arch = detect_host_arch();
    let windows_build = win32_ffi::reg_read_current_build()
        .filter(|&b| b > 0)
        .unwrap_or_else(windows_build_number_fallback);
    let wsl_version = probe_wsl_version();

    HostContext {
        windows_build,
        host_arch,
        wslconfig_path,
        virtualization_firmware_enabled: None,
        hypervisor_present: None,
        virtual_machine_platform_enabled: None,
        vbs_running: None,
        cpu_vendor: None,
        wsl_version,
    }
}

/// Returns `true` only when slow `PowerShell` CIM telemetry can disambiguate
/// BIOS virtualization, Hyper-V/VMP, or AMD VBS status; skips CIM cold start for
/// `Ready` and terminal causes (`WindowsTooOld`, `UnsupportedArch`, `.wslconfig`,
/// `/dev/kvm` permissions, `InsecureInterop`, `WslUpdateRequired`, etc.).
pub(crate) fn needs_cim_enrichment(readiness: &WslReadiness) -> bool {
    match readiness {
        WslReadiness::WslNotInstalled { .. }
        | WslReadiness::RebootRequired { .. }
        | WslReadiness::EngineError { .. } => true,
        WslReadiness::RemoteOnly { cause, .. } => matches!(
            cause,
            KvmUnavailableReason::BiosOrHypervisorUnavailable { .. }
                | KvmUnavailableReason::BiosVirtualizationDisabled
                | KvmUnavailableReason::AmdVbsConflict
        ),
        WslReadiness::Checking
        | WslReadiness::Ready { .. }
        | WslReadiness::InsecureInterop { .. }
        | WslReadiness::WslUpdateRequired { .. }
        | WslReadiness::EngineNotImported { .. }
        | WslReadiness::Locked { .. } => false,
    }
}

/// Runs the slow `PowerShell` CIM probe (bounded to `6s`) ONLY when WSL2 or `/dev/kvm`
/// diagnostics need BIOS/Hyper-V/VBS/VMP/CPU vendor telemetry.
pub(crate) fn enrich_with_cim(host: &mut HostContext) {
    let Some(cim) = run_cim_probe() else {
        return;
    };
    if host.windows_build == 0
        && let Some(build) = cim.build.filter(|&b| b > 0)
    {
        host.windows_build = build;
    }
    host.virtualization_firmware_enabled = cim.virt_fw;
    host.hypervisor_present = cim.hypervisor;
    host.virtual_machine_platform_enabled = cim.vmp;
    host.vbs_running = cim.vbs;
    host.cpu_vendor = cim.cpu_vendor.as_deref().and_then(normalize_cpu_vendor);
}

fn powershell_exe() -> PathBuf {
    anclav_win_host::system_windows_root()
        .join(r"System32\WindowsPowerShell\v1.0\powershell.exe")
}

/// Reads `PROCESSOR_ARCHITEW6432` before `PROCESSOR_ARCHITECTURE` so an x64 binary
/// running under Prism emulation on Windows ARM64 reports the real `ARM64` host arch.
fn detect_host_arch() -> String {
    std::env::var("PROCESSOR_ARCHITEW6432")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            std::env::var("PROCESSOR_ARCHITECTURE")
                .ok()
                .filter(|s| !s.trim().is_empty())
        })
        .unwrap_or_else(|| "AMD64".into())
}

fn run_cim_probe() -> Option<CimProbeOutput> {
    let mut cmd = Command::new(powershell_exe());
    cmd.args(["-NoProfile", "-NonInteractive", "-Command", PS_HOST_CIM_PROBE]);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let (success, stdout, _) = run_output_with_timeout(&mut cmd, CIM_PROBE_TIMEOUT)?;
    if !success {
        return None;
    }
    let text = String::from_utf8_lossy(&stdout);
    parse_cim_probe_json(&text)
}

fn probe_wsl_version() -> Option<String> {
    let spec = wsl_version_spec();
    let mut cmd = spec.to_std_command_hidden();
    let (success, stdout, stderr) = run_output_with_timeout(&mut cmd, WSL_VERSION_TIMEOUT)?;
    parse_wsl_version_output(success, &stdout, &stderr)
}

fn windows_build_number_fallback() -> u32 {
    let mut cmd = Command::new(system32_exe("cmd.exe"));
    cmd.args(["/C", "ver"]);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let Some((_, stdout, _)) = run_output_with_timeout(&mut cmd, CMD_VER_TIMEOUT) else {
        return 0;
    };
    let text = String::from_utf8_lossy(&stdout);
    parse_cmd_ver_build(&text)
}

fn run_output_with_timeout(
    cmd: &mut Command,
    timeout: Duration,
) -> Option<(bool, Vec<u8>, Vec<u8>)> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().ok()?;
    let out_pipe = child.stdout.take();
    let err_pipe = child.stderr.take();
    let out_thread = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut r) = out_pipe {
            let _ = r.read_to_end(&mut buf);
        }
        buf
    });
    let err_thread = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut r) = err_pipe {
            let _ = r.read_to_end(&mut buf);
        }
        buf
    });

    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(POLL_INTERVAL),
            Ok(None) | Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                // Detach pipe reader threads so a lingering grandchild holding
                // inherited stdout/stderr handles can never wedge `bootstrap_lock`.
                drop(out_thread);
                drop(err_thread);
                return None;
            }
        }
    };
    let stdout = out_thread.join().unwrap_or_default();
    let stderr = err_thread.join().unwrap_or_default();
    Some((status.success(), stdout, stderr))
}

/// Extracts the 3rd numeric component (`<build>`) from `cmd.exe /C ver` output
/// such as `Microsoft Windows [Version 10.0.22631.4169]` regardless of OS locale
/// or major/minor version numbers.
pub(crate) fn parse_cmd_ver_build(text: &str) -> u32 {
    let inside = text
        .split_once('[')
        .and_then(|(_, rest)| rest.split_once(']').map(|(s, _)| s))
        .unwrap_or(text);
    for token in inside.split_whitespace() {
        let mut parts = token.split('.');
        let (Some(major), Some(minor), Some(build)) = (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        if !major.is_empty()
            && major.bytes().all(|b| b.is_ascii_digit())
            && !minor.is_empty()
            && minor.bytes().all(|b| b.is_ascii_digit())
            && let Ok(num) = build.parse::<u32>()
        {
            return num;
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ver_build_across_locales_and_versions() {
        assert_eq!(
            parse_cmd_ver_build("Microsoft Windows [Version 10.0.22631.4169]\r\n"),
            22631
        );
        assert_eq!(
            parse_cmd_ver_build("Microsoft Windows [Версия 10.0.26100.1742]"),
            26100
        );
        assert_eq!(
            parse_cmd_ver_build("Microsoft Windows [Version 11.0.28000.1]"),
            28000
        );
        assert_eq!(
            parse_cmd_ver_build("Microsoft Windows [Version 10.0.19045]"),
            19045
        );
        assert_eq!(parse_cmd_ver_build("no version here"), 0);
        assert_eq!(parse_cmd_ver_build(""), 0);
    }

    #[test]
    fn cim_probe_gates_optional_feature_on_hypervisor_false() {
        assert!(PS_HOST_CIM_PROBE.contains("$hv -eq $false"));
        assert!(PS_HOST_CIM_PROBE.contains("Win32_OptionalFeature"));
    }

    #[test]
    fn cim_enrichment_skips_terminal_and_ready_states() {
        use anclav_win_host::{CpuVirt, EngineProbe, KvmStatus};
        let probe = EngineProbe {
            arch: "x86_64".into(),
            kernel: "6.6.0-microsoft-standard-WSL2".into(),
            cpu_virt: CpuVirt::None,
            kvm: KvmStatus::Missing,
            fuse_rw: true,
            interop_blocked: true,
            engine_version: "0.3.9".into(),
            bundle_sha256: None,
        };
        let remote = |cause| WslReadiness::RemoteOnly {
            probe: probe.clone(),
            cause,
            host: None,
        };
        assert!(!needs_cim_enrichment(&WslReadiness::Ready {
            probe: probe.clone(),
            host: None,
        }));
        assert!(!needs_cim_enrichment(&remote(KvmUnavailableReason::WindowsTooOld { build: 19045 })));
        assert!(!needs_cim_enrichment(&remote(KvmUnavailableReason::UnsupportedArch { arch: "ARM64".into() })));
        assert!(!needs_cim_enrichment(&remote(KvmUnavailableReason::DisabledInWslConfig)));
        assert!(!needs_cim_enrichment(&remote(KvmUnavailableReason::PermissionDenied)));
        assert!(!needs_cim_enrichment(&WslReadiness::InsecureInterop {
            probe: probe.clone(),
            host: None,
        }));
        assert!(!needs_cim_enrichment(&WslReadiness::WslUpdateRequired {
            current_version: Some("1.0.0".into()),
            host: None,
        }));
        assert!(!needs_cim_enrichment(&WslReadiness::Locked { host: None }));

        assert!(needs_cim_enrichment(&WslReadiness::WslNotInstalled { host: None }));
        assert!(needs_cim_enrichment(&WslReadiness::RebootRequired {
            reason: "hypervisor_not_running".into(),
            host: None,
        }));
        assert!(needs_cim_enrichment(&remote(
            KvmUnavailableReason::BiosOrHypervisorUnavailable { cpu_virt: CpuVirt::None }
        )));
        assert!(needs_cim_enrichment(&remote(KvmUnavailableReason::BiosVirtualizationDisabled)));
        assert!(needs_cim_enrichment(&remote(KvmUnavailableReason::AmdVbsConflict)));
        assert!(needs_cim_enrichment(&WslReadiness::EngineError {
            stage: "inspect".into(),
            detail: String::new(),
            host: None,
        }));
    }
}
