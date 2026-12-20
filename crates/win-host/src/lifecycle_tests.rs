use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;
use crate::diag::{CpuVirt, EngineProbe, KvmStatus, KvmUnavailableReason};

#[test]
fn timeout_is_extended_for_import_and_short_for_probes() {
    assert_eq!(command_timeout(&wsl_status_spec()), DEFAULT_WSL_TIMEOUT);
    assert_eq!(command_timeout(&list_distros_spec()), DEFAULT_WSL_TIMEOUT);
    let probe = probe_spec("anclav-engine").expect("probe spec");
    assert_eq!(command_timeout(&probe), PROBE_WSL_TIMEOUT);
    let script = std::str::from_utf8(probe.stdin.as_deref().unwrap_or(&[])).unwrap_or("");
    assert!(script.contains("echo; echo WSL_CONF_END"), "missing newline guard in PROBE_SCRIPT");
    let imp = import_engine_spec("anclav-engine", Path::new("dir"), Path::new("tar.gz"))
        .expect("import spec");
    assert_eq!(command_timeout(&imp), IMPORT_WSL_TIMEOUT);
    let sync = sync_engine_binaries_spec(
        "anclav-engine",
        "/mnt/c/Program Files/anclav/anclav-engine-linux-x86_64.tar.gz",
        &"a".repeat(64),
    )
    .expect("sync spec");
    assert_eq!(command_timeout(&sync), SYNC_WSL_TIMEOUT);
    let stamp = stamp_bundle_sha256_spec("anclav-engine", &"a".repeat(64)).expect("stamp spec");
    assert_eq!(command_timeout(&stamp), PROBE_WSL_TIMEOUT);
}

#[cfg(unix)]
#[test]
fn run_command_with_timeout_kills_hung_process() {
    let mut cmd = std::process::Command::new("/bin/sh");
    cmd.args(["-c", "sleep 5"]);
    let err = run_command_with_timeout(&mut cmd, None, Duration::from_millis(80))
        .expect_err("must time out");
    assert_eq!(err.kind(), io::ErrorKind::TimedOut);
}

#[cfg(unix)]
#[test]
fn run_command_with_timeout_does_not_wedge_on_grandchild_holding_pipes() {
    let start = std::time::Instant::now();
    let mut cmd = std::process::Command::new("/bin/sh");
    cmd.args(["-c", "sleep 2 & sleep 5"]);
    let err = run_command_with_timeout(&mut cmd, None, Duration::from_millis(80))
        .expect_err("must time out without waiting for grandchild");
    assert_eq!(err.kind(), io::ErrorKind::TimedOut);
    assert!(
        start.elapsed() < Duration::from_secs(1),
        "timed out command wedged waiting for grandchild pipe: {:?}",
        start.elapsed()
    );
}

#[cfg(unix)]
#[test]
fn run_command_with_timeout_streams_stdin_to_sh_s_and_closes_eof() {
    let mut cmd = std::process::Command::new("/bin/sh");
    cmd.args(["-eu", "-s", "--", "/mnt/c/Program Files/a.tar.gz", "deadbeef"]);
    let script = b"TMP=/safe\nprintf '%s|%s|%s\\n' \"$TMP\" \"$1\" \"$2\"\n";
    let out = run_command_with_timeout(&mut cmd, Some(script), Duration::from_secs(5))
        .expect("run sh -s with stdin");
    assert!(out.success, "stderr: {}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "/safe|/mnt/c/Program Files/a.tar.gz|deadbeef\n"
    );
}

#[test]
fn inspect_retries_cold_boot_kvm_before_reporting_remote_only() {
    struct FlakyKvmRunner {
        probes: AtomicUsize,
    }

    impl WslCommandRunner for FlakyKvmRunner {
        fn run(&self, spec: &WslCommandSpec) -> io::Result<CommandOutput> {
            match spec.args.first().and_then(|s| s.to_str()).unwrap_or("") {
                "--status" => Ok(CommandOutput { success: true, stdout: vec![], stderr: vec![] }),
                "--list" => Ok(CommandOutput {
                    success: true,
                    stdout: b"anclav-engine\r\n".to_vec(),
                    stderr: vec![],
                }),
                "-d" => {
                    let n = self.probes.fetch_add(1, Ordering::Relaxed);
                    let kvm = if n == 0 { "missing" } else { "rw" };
                    Ok(CommandOutput {
                        success: true,
                        stdout: format!(
                            "ARCH=x86_64\nKERNEL=6.18.58\nCPU_VIRT=none\nKVM={kvm}\nFUSE=rw\nINTEROP=blocked\nVERSION=0.3.9\n"
                        )
                        .into_bytes(),
                        stderr: vec![],
                    })
                }
                _ => Ok(CommandOutput { success: false, stdout: vec![], stderr: vec![] }),
            }
        }
    }

    let runner = FlakyKvmRunner { probes: AtomicUsize::new(0) };
    let mgr = EngineManager::new("anclav-engine", runner).expect("manager");
    let host = HostContext {
        windows_build: 26200,
        host_arch: "AMD64".into(),
        hypervisor_present: Some(true),
        vbs_running: Some(true),
        wsl_version: Some("2.6.3.0".into()),
        ..HostContext::default()
    };
    assert!(matches!(mgr.inspect(&host).expect("inspect"), WslReadiness::Ready { .. }));
}

#[test]
fn inspect_repairs_kvm_permission_denied_caused_by_other_wsl_distro() {
    struct SharedDevKvmRunner {
        repaired: std::sync::atomic::AtomicBool,
    }
    impl WslCommandRunner for SharedDevKvmRunner {
        fn run(&self, spec: &WslCommandSpec) -> io::Result<CommandOutput> {
            let first = spec.args.first().and_then(|s| s.to_str()).unwrap_or("");
            if first == "--status" {
                return Ok(CommandOutput { success: true, stdout: vec![], stderr: vec![] });
            }
            if first == "--list" {
                return Ok(CommandOutput { success: true, stdout: b"anclav-engine\r\n".to_vec(), stderr: vec![] });
            }
            if spec.args.iter().any(|a| a == "root") {
                assert!(spec.stdin.as_deref().unwrap_or(&[]).starts_with(b"set -eu\nif [ -c /dev/kvm ]"));
                self.repaired.store(true, Ordering::SeqCst);
                return Ok(CommandOutput { success: true, stdout: vec![], stderr: vec![] });
            }
            let kvm = if self.repaired.load(Ordering::SeqCst) { "rw" } else { "no-perm" };
            Ok(CommandOutput {
                success: true,
                stdout: format!("ARCH=x86_64\nKERNEL=6.18.58\nCPU_VIRT=amd-svm\nKVM={kvm}\nFUSE=rw\nINTEROP=blocked\nVERSION=0.3.9\n").into_bytes(),
                stderr: vec![],
            })
        }
    }
    let mgr = EngineManager::new("anclav-engine", SharedDevKvmRunner { repaired: false.into() }).expect("mgr");
    let host = HostContext {
        windows_build: 26200, host_arch: "AMD64".into(), hypervisor_present: Some(true),
        wsl_version: Some("3.0.5.0".into()), ..HostContext::default()
    };
    assert!(matches!(mgr.inspect(&host).expect("inspect"), WslReadiness::Ready { .. }));
}

#[test]
fn decode_wsl_error_combines_stderr_and_stdout() {
    assert_eq!(decode_wsl_error(b"  ", b"  "), "");
    assert_eq!(decode_wsl_error(b"stdout only\r\n", b""), "stdout only");
    assert_eq!(decode_wsl_error(b"", b"stderr only\r\n"), "stderr only");
    assert_eq!(decode_wsl_error(b"out msg\n", b"err msg\n"), "err msg\nout msg");

    let mut utf16 = vec![0xFFu8, 0xFE];
    for u in "Error: 0x80370102\r\n".encode_utf16() {
        utf16.extend_from_slice(&u.to_le_bytes());
    }
    assert_eq!(decode_wsl_error(&utf16, b""), "Error: 0x80370102");
}

#[test]
fn inspect_maps_stdout_only_hypervisor_probe_error_to_reboot_required() {
    struct StdoutErrorRunner;

    impl WslCommandRunner for StdoutErrorRunner {
        fn run(&self, spec: &WslCommandSpec) -> io::Result<CommandOutput> {
            match spec.args.first().and_then(|s| s.to_str()).unwrap_or("") {
                "--status" => Ok(CommandOutput { success: true, stdout: vec![], stderr: vec![] }),
                "--list" => Ok(CommandOutput {
                    success: true,
                    stdout: b"anclav-engine\r\n".to_vec(),
                    stderr: vec![],
                }),
                "-d" => Ok(CommandOutput {
                    success: false,
                    stdout: b"Error code: Wsl/Service/CreateInstance/CreateVm/HCS/0x80370102\r\n".to_vec(),
                    stderr: vec![],
                }),
                _ => Ok(CommandOutput { success: false, stdout: vec![], stderr: vec![] }),
            }
        }
    }

    let mgr = EngineManager::new("anclav-engine", StdoutErrorRunner).expect("manager");
    let host = HostContext {
        windows_build: 26200,
        host_arch: "AMD64".into(),
        wsl_version: Some("2.6.3.0".into()),
        ..HostContext::default()
    };
    let readiness = mgr.inspect(&host).expect("inspect");
    assert!(
        matches!(
            readiness,
            WslReadiness::RebootRequired { ref reason, .. } if reason == "hypervisor_not_running"
        ),
        "expected RebootRequired(hypervisor_not_running), got {readiness:?}"
    );
}

#[test]
fn ensure_imported_surfaces_stdout_only_wsl_error() {
    struct StdoutImportFailRunner;

    impl WslCommandRunner for StdoutImportFailRunner {
        fn run(&self, spec: &WslCommandSpec) -> io::Result<CommandOutput> {
            match spec.args.first().and_then(|s| s.to_str()).unwrap_or("") {
                "--status" | "--list" => Ok(CommandOutput { success: true, stdout: vec![], stderr: vec![] }),
                "--import" => Ok(CommandOutput {
                    success: false,
                    stdout: b"HCS_E_HYPERV_NOT_INSTALLED (0x80370102)\r\n".to_vec(),
                    stderr: vec![],
                }),
                _ => Ok(CommandOutput { success: false, stdout: vec![], stderr: vec![] }),
            }
        }
    }

    let dir = tempfile::tempdir().expect("tempdir");
    let tar = dir.path().join("rootfs.tar.gz");
    let mgr = EngineManager::new("anclav-engine", StdoutImportFailRunner).expect("manager");
    assert!(mgr.ensure_imported(Path::new(r"\\attacker.example\share\eng"), &tar).is_err());
    let err = mgr
        .ensure_imported(&dir.path().join("eng"), &tar)
        .expect_err("import must fail");
    let msg = err.to_string();
    assert!(msg.contains("HCS_E_HYPERV_NOT_INSTALLED"), "expected stdout error in: {msg}");
}

#[test]
fn file_sha256_hex_hashes_empty_small_and_multichunk_files() {
    let dir = tempfile::tempdir().expect("tempdir");

    let empty = dir.path().join("empty.bin");
    std::fs::write(&empty, b"").expect("write empty");
    assert_eq!(
        file_sha256_hex(&empty).expect("hash empty"),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );

    let abc = dir.path().join("abc.bin");
    std::fs::write(&abc, b"abc").expect("write abc");
    assert_eq!(
        file_sha256_hex(&abc).expect("hash abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );

    // > 64 KiB payload exercises multiple streaming read chunks.
    let big = dir.path().join("big.bin");
    let data = vec![b'x'; 150_000];
    std::fs::write(&big, &data).expect("write big");
    let expected = hex::encode(sha2::Sha256::digest(&data));
    assert_eq!(file_sha256_hex(&big).expect("hash big"), expected);

    // Rejects UNC paths before opening.
    assert!(file_sha256_hex(Path::new(r"\\attacker.example\share\rootfs.tar.gz")).is_err());

    // Rejects symlinks before opening.
    #[cfg(unix)]
    {
        let link = dir.path().join("link.bin");
        std::os::unix::fs::symlink(&abc, &link).expect("create symlink");
        let err = file_sha256_hex(&link).expect_err("must reject symlink");
        assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
    }
}

#[test]
fn probe_needs_bundle_sync_handles_match_mismatch_none_and_non_usable_states() {
    let sha_a = "a".repeat(64);
    let sha_b = "b".repeat(64);
    let mk_probe = |bundle_sha256| EngineProbe {
        arch: "x86_64".into(),
        kernel: "6.6.87-microsoft-standard-WSL2".into(),
        cpu_virt: CpuVirt::IntelVmx,
        kvm: KvmStatus::ReadWrite,
        fuse_rw: true,
        interop_blocked: true,
        engine_version: "0.3.9".into(),
        bundle_sha256,
    };

    assert!(!probe_needs_bundle_sync(
        &WslReadiness::Ready { probe: mk_probe(Some(sha_a.clone())), host: None },
        &sha_a
    ));
    assert!(probe_needs_bundle_sync(
        &WslReadiness::Ready { probe: mk_probe(Some(sha_b.clone())), host: None },
        &sha_a
    ));
    assert!(probe_needs_bundle_sync(
        &WslReadiness::Ready { probe: mk_probe(None), host: None },
        &sha_a
    ));

    let remote = |sha| WslReadiness::RemoteOnly {
        probe: mk_probe(sha),
        cause: KvmUnavailableReason::BiosVirtualizationDisabled,
        host: None,
    };
    assert!(!probe_needs_bundle_sync(&remote(Some(sha_a.clone())), &sha_a));
    assert!(probe_needs_bundle_sync(&remote(Some(sha_b)), &sha_a));
    assert!(probe_needs_bundle_sync(&remote(None), &sha_a));

    for non_usable in [
        WslReadiness::Checking,
        WslReadiness::WslNotInstalled { host: None },
        WslReadiness::EngineNotImported { host: None },
        WslReadiness::RebootRequired { reason: "hypervisor_not_running".into(), host: None },
        WslReadiness::WslUpdateRequired { current_version: None, host: None },
        WslReadiness::InsecureInterop { probe: mk_probe(None), host: None },
        WslReadiness::Locked { host: None },
        WslReadiness::EngineError { stage: "inspect".into(), detail: "err".into(), host: None },
    ] {
        assert!(!probe_needs_bundle_sync(&non_usable, &sha_a), "must not sync for {non_usable:?}");
    }
}

#[test]
fn sync_engine_binaries_runs_validated_spec_and_propagates_errors() {
    struct RecordingRunner {
        succeed: bool,
        stderr: Vec<u8>,
        seen: Mutex<Vec<WslCommandSpec>>,
    }

    impl WslCommandRunner for RecordingRunner {
        fn run(&self, spec: &WslCommandSpec) -> io::Result<CommandOutput> {
            self.seen.lock().expect("lock").push(spec.clone());
            Ok(CommandOutput {
                success: self.succeed,
                stdout: vec![],
                stderr: self.stderr.clone(),
            })
        }
    }

    let sha = "0123456789abcdef".repeat(4);
    let win_tar = Path::new(r"C:\Program Files\anclav\anclav-engine-linux-x86_64.tar.gz");

    let ok_mgr = EngineManager::new(
        "anclav-engine",
        RecordingRunner { succeed: true, stderr: vec![], seen: Mutex::new(Vec::new()) },
    )
    .expect("manager");
    ok_mgr.sync_engine_binaries(win_tar, &sha).expect("sync ok");
    {
        let calls = ok_mgr.runner.seen.lock().expect("lock");
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].args[3], std::ffi::OsString::from("root"));
        assert_eq!(calls[0].args[4], std::ffi::OsString::from("-e"));
        assert_eq!(
            calls[0].args[9],
            std::ffi::OsString::from("/mnt/c/Program Files/anclav/anclav-engine-linux-x86_64.tar.gz")
        );
        assert_eq!(calls[0].args[10], std::ffi::OsString::from(&sha));
        assert!(calls[0].stdin.is_some());
    }

    // Rejects unsafe UNC paths, non-Windows paths, and bad digests before invoking runner.
    let before = ok_mgr.runner.seen.lock().expect("lock").len();
    assert!(ok_mgr.sync_engine_binaries(Path::new(r"\\attacker.example\share\eng.tar.gz"), &sha).is_err());
    assert!(ok_mgr.sync_engine_binaries(Path::new("/tmp/eng.tar.gz"), &sha).is_err());
    assert!(ok_mgr.sync_engine_binaries(win_tar, "not-a-sha256").is_err());
    assert_eq!(ok_mgr.runner.seen.lock().expect("lock").len(), before);

    // Propagates non-zero WSL exit errors clearly.
    let fail_mgr = EngineManager::new(
        "anclav-engine",
        RecordingRunner {
            succeed: false,
            stderr: b"missing executable: anclav-vmm\n".to_vec(),
            seen: Mutex::new(Vec::new()),
        },
    )
    .expect("manager");
    let err = fail_mgr
        .sync_engine_binaries(win_tar, &sha)
        .expect_err("sync must fail");
    assert!(err.to_string().contains("missing executable: anclav-vmm"), "unexpected err: {err}");

    // `stamp_bundle_sha256` happy path, validation, and error propagation.
    ok_mgr.stamp_bundle_sha256(&sha).expect("stamp ok");
    {
        let calls = ok_mgr.runner.seen.lock().expect("lock");
        let last = calls.last().expect("stamp call");
        assert_eq!(last.args[3], std::ffi::OsString::from("root"));
        assert_eq!(last.args[4], std::ffi::OsString::from("-e"));
        assert_eq!(last.args[9], std::ffi::OsString::from(&sha));
        assert!(last.stdin.is_some());
    }
    assert!(ok_mgr.stamp_bundle_sha256("bad-sha").is_err());
    let stamp_err = fail_mgr.stamp_bundle_sha256(&sha).expect_err("stamp must fail");
    assert!(stamp_err.to_string().contains("engine bundle stamp failed"), "unexpected err: {stamp_err}");
}
