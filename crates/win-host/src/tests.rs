use std::ffi::OsString;
use std::path::Path;

use crate::diag::{
    CpuVirt, EngineProbe, HostContext, KvmStatus, KvmUnavailableReason, WslReadiness,
    decode_wsl_output, evaluate_readiness, is_hypervisor_probe_error, is_wsl_version_outdated,
    normalize_cpu_vendor, parse_cim_probe_json, parse_probe_output, parse_wsl_list_quiet,
    parse_wsl_version, parse_wsl_version_output, parse_wslconfig_nested_disabled,
};
use crate::diag_summary::CheckStatus;
use crate::paths::{PathMapError, windows_to_wsl, wsl_to_windows};
use crate::wsl::{
    InvalidDistroName, cli_shim_spec, cli_shim_spec_with_env, daemon_stdio_spec,
    daemon_vault_key_spec, import_engine_spec, validate_distro_name,
};
use crate::{ENGINE_CLI_PATH, ENGINE_DAEMON_PATH, ENGINE_DISTRO, ENGINE_USER};

#[test]
fn windows_to_wsl_maps_valid_paths() {
    assert_eq!(
        windows_to_wsl(r"C:\Users\dev\my project").expect("map"),
        "/mnt/c/Users/dev/my project"
    );
    assert_eq!(windows_to_wsl(r"D:\").expect("root"), "/mnt/d");
    assert_eq!(windows_to_wsl("e:/code/app/").expect("slash"), "/mnt/e/code/app");
    assert_eq!(
        windows_to_wsl(r"\\?\C:\long\path").expect("extended"),
        "/mnt/c/long/path"
    );
}

#[test]
fn windows_to_wsl_rejects_unsafe_paths_and_dos_devices() {
    for (path, err) in [
        (r"\\server\share\repo", PathMapError::UncUnsupported),
        (r"\\?\UNC\server\share", PathMapError::UncUnsupported),
        (r"C:\Users\..\secret", PathMapError::TraversalRejected),
        ("relative/path", PathMapError::NotWindowsDrivePath),
        ("C:\\bad\0path", PathMapError::ControlChar),
        ("C:\\bad\npath", PathMapError::ControlChar),
        (r"C:\Users\dev\NUL.txt", PathMapError::InvalidSegment),
        (r"C:\Users\dev\com1", PathMapError::InvalidSegment),
        (r"C:\Users\dev\file:stream", PathMapError::InvalidSegment),
        (r"C:\Users\dev\trailing.", PathMapError::InvalidSegment),
    ] {
        assert_eq!(windows_to_wsl(path), Err(err), "path={path}");
    }
}

#[test]
fn wsl_to_windows_roundtrips_and_rejects_escape() {
    assert_eq!(
        wsl_to_windows("/mnt/c/Users/dev/app").expect("map"),
        r"C:\Users\dev\app"
    );
    assert_eq!(wsl_to_windows("/mnt/d").expect("root"), r"D:\");
    assert_eq!(wsl_to_windows("/mnt/d/").expect("root slash"), r"D:\");
    assert_eq!(wsl_to_windows("/etc/passwd"), Err(PathMapError::OutsideWslMount));
    assert_eq!(wsl_to_windows("/mnt/cc/foo"), Err(PathMapError::OutsideWslMount));
    assert_eq!(wsl_to_windows("/mnt/C/Users"), Err(PathMapError::OutsideWslMount));
    assert_eq!(
        wsl_to_windows("/mnt/c/Users/../Windows"),
        Err(PathMapError::TraversalRejected)
    );
    assert_eq!(
        wsl_to_windows("/mnt/c/Users/dev/CON"),
        Err(PathMapError::InvalidSegment)
    );
}

#[test]
fn parse_wsl_list_handles_utf16le_and_utf8() {
    let utf8 = b"Ubuntu\r\nanclav-engine\r\n";
    assert_eq!(parse_wsl_list_quiet(utf8), vec!["Ubuntu", "anclav-engine"]);

    let mut utf16 = vec![0xFFu8, 0xFE];
    for ch in "Ubuntu\r\nanclav-engine\r\n".encode_utf16() {
        utf16.extend_from_slice(&ch.to_le_bytes());
    }
    assert_eq!(parse_wsl_list_quiet(&utf16), vec!["Ubuntu", "anclav-engine"]);
    assert_eq!(parse_wsl_list_quiet(&utf16[2..]), vec!["Ubuntu", "anclav-engine"]);
}

#[test]
fn parse_wslconfig_detects_nested_virtualization_setting() {
    assert!(!parse_wslconfig_nested_disabled(""));
    assert!(!parse_wslconfig_nested_disabled(
        "[wsl2]\n# nestedVirtualization=false\nnestedVirtualization=true\n"
    ));
    assert!(parse_wslconfig_nested_disabled(
        "[wsl2]\nmemory=4GB\nnestedVirtualization = false ; user override\n"
    ));
    assert!(!parse_wslconfig_nested_disabled(
        "[experimental]\nnestedVirtualization=false\n"
    ));
}

fn win_host(build: u32, arch: &str) -> HostContext {
    HostContext {
        windows_build: build,
        host_arch: arch.into(),
        ..HostContext::default()
    }
}

fn ready_probe() -> EngineProbe {
    parse_probe_output(
        "ARCH=x86_64\nKERNEL=6.6.87-microsoft-standard-WSL2\nCPU_VIRT=intel-vmx\nKVM=rw\nFUSE=rw\nINTEROP=blocked\nVERSION=0.3.9\n",
    )
}

#[test]
fn evaluate_readiness_handles_ready_fuse_interop_and_wsl1() {
    let probe_ready = ready_probe();
    assert_eq!(probe_ready.cpu_virt, CpuVirt::IntelVmx);
    assert_eq!(probe_ready.kvm, KvmStatus::ReadWrite);
    assert!(probe_ready.fuse_rw);
    assert!(probe_ready.interop_blocked);

    let win11 = win_host(26100, "AMD64");
    assert!(matches!(
        evaluate_readiness(&win11, false, probe_ready.clone()),
        WslReadiness::Ready { .. }
    ));

    // Ready without /dev/fuse stays Ready (non-blocking warning surfaced via fuse_rw=false).
    let no_fuse = EngineProbe {
        fuse_rw: false,
        ..probe_ready.clone()
    };
    let ready_no_fuse = evaluate_readiness(&win11, false, no_fuse);
    assert!(matches!(
        ready_no_fuse,
        WslReadiness::Ready {
            probe: EngineProbe { fuse_rw: false, .. },
            ..
        }
    ));
    let fuse_check = ready_no_fuse
        .diagnostic_summary()
        .checks
        .into_iter()
        .find(|c| c.id == "fuse")
        .expect("fuse check");
    assert_eq!(fuse_check.status, CheckStatus::Warn);
    assert_eq!(fuse_check.fix_command.as_deref(), Some("wsl --update"));

    // Exposed interop refuses to run regardless of KVM availability (and suggests safe `wsl --shutdown`).
    let exposed = EngineProbe { interop_blocked: false, ..probe_ready.clone() };
    let insecure = evaluate_readiness(&win11, false, exposed);
    assert!(matches!(insecure, WslReadiness::InsecureInterop { .. }));
    let interop_chk = insecure.diagnostic_summary().checks.into_iter().find(|c| c.id == "interop").expect("interop");
    assert_eq!(interop_chk.fix_command.as_deref(), Some("wsl --shutdown"));
    assert!(interop_chk.detail.contains("/etc/wsl.conf"));

    // WSL1 4.4.0-Microsoft kernel triggers WslUpdateRequired.
    let wsl1_probe = EngineProbe {
        kernel: "4.4.0-19041-Microsoft".into(),
        kvm: KvmStatus::Missing,
        ..probe_ready
    };
    assert!(matches!(
        evaluate_readiness(&win11, false, wsl1_probe),
        WslReadiness::WslUpdateRequired { .. }
    ));
}

#[test]
fn evaluate_readiness_classifies_all_kvm_unavailable_causes() {
    let win11 = win_host(26100, "AMD64");
    let probe_ready = ready_probe();
    let probe_no_kvm = EngineProbe {
        kvm: KvmStatus::Missing,
        cpu_virt: CpuVirt::None,
        ..probe_ready.clone()
    };
    assert!(matches!(
        evaluate_readiness(&win_host(19045, "AMD64"), false, probe_no_kvm.clone()),
        WslReadiness::RemoteOnly {
            cause: KvmUnavailableReason::WindowsTooOld { build: 19045 },
            ..
        }
    ));
    assert!(matches!(
        evaluate_readiness(&win_host(26100, "ARM64"), false, probe_no_kvm.clone()),
        WslReadiness::RemoteOnly {
            cause: KvmUnavailableReason::UnsupportedArch { .. },
            ..
        }
    ));
    assert!(matches!(
        evaluate_readiness(&win11, true, probe_no_kvm.clone()),
        WslReadiness::RemoteOnly {
            cause: KvmUnavailableReason::DisabledInWslConfig,
            ..
        }
    ));

    let probe_perm = EngineProbe {
        kvm: KvmStatus::PermissionDenied,
        ..probe_ready
    };
    assert!(matches!(
        evaluate_readiness(&win11, false, probe_perm),
        WslReadiness::RemoteOnly {
            cause: KvmUnavailableReason::PermissionDenied,
            ..
        }
    ));

    // BIOS VT-x/SVM disabled when hypervisor is not already active.
    let bios_off = HostContext {
        virtualization_firmware_enabled: Some(false),
        hypervisor_present: None,
        ..win11.clone()
    };
    assert!(matches!(
        evaluate_readiness(&bios_off, false, probe_no_kvm.clone()),
        WslReadiness::RemoteOnly {
            cause: KvmUnavailableReason::BiosVirtualizationDisabled,
            ..
        }
    ));

    // When Hyper-V is active, WMI VirtualizationFirmwareEnabled=false must NOT false-positive.
    let amd_vbs = HostContext {
        virtualization_firmware_enabled: Some(false),
        hypervisor_present: Some(true),
        cpu_vendor: Some("AMD".into()),
        vbs_running: Some(true),
        ..win11.clone()
    };
    let amd_res = evaluate_readiness(&amd_vbs, false, probe_no_kvm.clone());
    assert!(matches!(
        amd_res,
        WslReadiness::RemoteOnly {
            cause: KvmUnavailableReason::AmdVbsConflict,
            ..
        }
    ));
    assert!(
        amd_res
            .diagnostic_summary()
            .checks
            .iter()
            .any(|c| c.id == "vbs" && c.status == CheckStatus::Warn)
    );

    // Intel + VBS does not misclassify as AMD VBS conflict.
    let intel_vbs = HostContext {
        hypervisor_present: Some(true),
        cpu_vendor: Some("Intel".into()),
        vbs_running: Some(true),
        ..win11
    };
    assert!(matches!(
        evaluate_readiness(&intel_vbs, false, probe_no_kvm),
        WslReadiness::RemoteOnly {
            cause: KvmUnavailableReason::BiosOrHypervisorUnavailable {
                cpu_virt: CpuVirt::None
            },
            ..
        }
    ));
}

#[test]
fn parses_wsl_version_cim_json_and_cpu_vendor() {
    let utf8 = b"WSL version: 2.3.26.0\r\nKernel version: 5.15.167.4-1\r\n";
    assert_eq!(parse_wsl_version(utf8).as_deref(), Some("2.3.26.0"));

    // Localized Windows UTF-16LE (Russian with & without BOM, and CJK fullwidth colon).
    let ru_text = "Версия WSL: 2.4.11.0\r\nВерсия ядра: 6.6.87\r\n";
    let mut ru_utf16 = vec![0xFFu8, 0xFE];
    for ch in ru_text.encode_utf16() {
        ru_utf16.extend_from_slice(&ch.to_le_bytes());
    }
    assert_eq!(parse_wsl_version(&ru_utf16).as_deref(), Some("2.4.11.0"));
    assert_eq!(decode_wsl_output(&ru_utf16[2..]), ru_text);
    assert_eq!(parse_wsl_version(&ru_utf16[2..]).as_deref(), Some("2.4.11.0"));
    assert_eq!(
        parse_wsl_version("WSL 版本：2.2.4.0\n".as_bytes()).as_deref(),
        Some("2.2.4.0")
    );

    assert_eq!(
        parse_wsl_version_output(false, b"Invalid command line option: --version", b"").as_deref(),
        Some("legacy")
    );
    assert_eq!(
        parse_wsl_version_output(false, b"WSL is not installed", b""),
        None
    );

    assert!(is_wsl_version_outdated("legacy"));
    assert!(is_wsl_version_outdated("1"));
    assert!(is_wsl_version_outdated("0.65.0"));
    assert!(!is_wsl_version_outdated("1.2.5.0"));
    assert!(!is_wsl_version_outdated("2.3.26.0"));

    assert_eq!(normalize_cpu_vendor("AuthenticAMD").as_deref(), Some("AMD"));
    assert_eq!(normalize_cpu_vendor("GenuineIntel").as_deref(), Some("Intel"));
    assert_eq!(normalize_cpu_vendor("  "), None);

    let cim = parse_cim_probe_json(
        "\u{feff}{\"build\":26100,\"cpu_vendor\":\"AuthenticAMD\",\"virt_fw\":true,\"hypervisor\":true,\"vbs\":false,\"vmp\":true}",
    )
    .expect("cim json");
    assert_eq!(cim.build, Some(26100));
    assert_eq!(cim.hypervisor, Some(true));
    assert_eq!(cim.vbs, Some(false));
    assert_eq!(cim.vmp, Some(true));
    assert!(parse_cim_probe_json("not json").is_none());

    for msg in [
        "0x80370102",
        "Error: 0x80370105",
        "Error: 0x80370114",
        "HCS_E_HYPERV_NOT_INSTALLED",
        "HCS_E_SERVICE_NOT_AVAILABLE",
        "Wsl/Service/CreateInstance/CreateVm/HCS/E_FAIL",
    ] {
        assert!(is_hypervisor_probe_error(msg), "expected hypervisor error for {msg}");
    }
    assert!(!is_hypervisor_probe_error("distro not found"));

    let checking = WslReadiness::Checking;
    assert_eq!(serde_json::to_string(&checking).expect("json"), r#"{"state":"checking"}"#);
    assert!(checking.host_summary().is_none() && checking.probe().is_none());
    assert_eq!(checking.diagnostic_summary().checks[0].status, CheckStatus::Warn);

    let locked = WslReadiness::Locked { host: None };
    assert_eq!(serde_json::to_string(&locked).expect("json"), r#"{"state":"locked"}"#);
    assert!(!locked.can_create_local() && !locked.can_use_remote());
    assert!(locked.host_summary().is_none() && locked.probe().is_none());
    assert_eq!(locked.diagnostic_summary().checks[0].status, CheckStatus::Warn);

    let err = WslReadiness::EngineError {
        stage: "import".into(),
        detail: "corrupt tar".into(),
        host: None,
    };
    let err_json = serde_json::to_string(&err).expect("json");
    assert!(err_json.contains(r#""state":"engine_error""#));
    let err_item = &err.diagnostic_summary().checks[0];
    assert_eq!(err_item.status, CheckStatus::Error);
    assert_eq!(err_item.detail, "import: corrupt tar");
}

#[test]
fn wsl_specs_pin_exact_args_user_and_clear_wslenv() {
    assert_eq!(validate_distro_name("-bad"), Err(InvalidDistroName));
    assert_eq!(validate_distro_name("bad name"), Err(InvalidDistroName));
    assert_eq!(validate_distro_name(""), Err(InvalidDistroName));

    let imp = import_engine_spec(
        ENGINE_DISTRO,
        Path::new(r"C:\anclav\engine"),
        Path::new(r"C:\anclav\rootfs.tar.gz"),
    )
    .expect("valid distro");
    assert!(imp.cleared_env.contains(&OsString::from("WSLENV")));
    assert_eq!(
        imp.args,
        ["--import", ENGINE_DISTRO, r"C:\anclav\engine", r"C:\anclav\rootfs.tar.gz", "--version", "2"]
            .map(OsString::from)
    );

    let daemon = daemon_stdio_spec(ENGINE_DISTRO).expect("valid distro");
    assert!(daemon.cleared_env.contains(&OsString::from("WSLENV")));
    assert_eq!(
        daemon.args,
        ["-d", ENGINE_DISTRO, "-u", ENGINE_USER, "--", ENGINE_DAEMON_PATH, "--stdio"]
            .map(OsString::from)
    );

    let cli = cli_shim_spec(ENGINE_DISTRO, ["mcp"]).expect("valid distro");
    assert!(cli.cleared_env.contains(&OsString::from("WSLENV")));
    assert_eq!(
        cli.args,
        ["-d", ENGINE_DISTRO, "-u", ENGINE_USER, "--", ENGINE_CLI_PATH, "mcp"].map(OsString::from)
    );

    let cli_env = cli_shim_spec_with_env(ENGINE_DISTRO, ["mcp"], &[("ANCLAV_VAULT_KEY_SOCK", "/run/s.sock")]).expect("env");
    assert!(cli_env.cleared_env.contains(&OsString::from("WSLENV")));
    assert_eq!(
        cli_env.args,
        ["-d", ENGINE_DISTRO, "-u", ENGINE_USER, "--", "/usr/bin/env", "--", "ANCLAV_VAULT_KEY_SOCK=/run/s.sock", ENGINE_CLI_PATH, "mcp"]
            .map(OsString::from)
    );

    let key_srv = daemon_vault_key_spec(ENGINE_DISTRO).expect("valid distro");
    assert!(key_srv.cleared_env.contains(&OsString::from("WSLENV")));
    assert!(imp.stdin.is_none() && daemon.stdin.is_none() && cli.stdin.is_none() && key_srv.stdin.is_none());
    assert_eq!(
        key_srv.args,
        ["-d", ENGINE_DISTRO, "-u", ENGINE_USER, "--", ENGINE_DAEMON_PATH, "--serve-vault-key"]
            .map(OsString::from)
    );
}
