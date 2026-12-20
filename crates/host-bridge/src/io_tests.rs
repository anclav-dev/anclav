#![allow(clippy::unwrap_used, clippy::panic, reason = "tests fail by panicking")]

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use anclav_domain::{Answer, Grant, HostBuildMode, Permission, PermissionsState};
use anclav_guest_protocol::host_build::{
    HostBuildRun, HostBuildWireRequest, HostBuildWireResponse, MAX_REQUEST_BYTES, MAX_RESPONSE_BYTES,
    read_frame, write_frame,
};
use anclav_host_build::HostBuildError;
use anclav_vmm_protocol::{EnabledToolSpec, HostBuildSpec};
use serde_json::json;
use tempfile::TempDir;

use super::*;
use crate::fixtures::{RecordingObserver, make_test_spec};

const SECRET_USER: &str = "tester_real_user";
const SECRET_HOST: &str = "MacStudio-PrivateHost";

#[test]
fn error_mapping_never_leaks_host_paths_or_usernames() {
    let tmp = TempDir::new().unwrap();
    let spec = make_test_spec(tmp.path(), tmp.path());
    let live = Live::new(&spec);
    let secret_path = PathBuf::from(format!("/Users/{SECRET_USER}/secret-project/file"));
    let home = PathBuf::from(format!("/Users/{SECRET_USER}"));
    let errors = [
        HostBuildError::UnsupportedTool {
            tool: format!("/Users/{SECRET_USER}/bin/bad"),
        },
        HostBuildError::InvalidArgument {
            arg: secret_path.to_string_lossy().into_owned(),
            reason: "disallowed flag",
        },
        HostBuildError::SymlinkEscape {
            link: secret_path.clone(),
            target: PathBuf::from("/etc/passwd"),
        },
        HostBuildError::HardlinkRejected {
            path: secret_path.clone(),
            nlink: 2,
        },
        HostBuildError::SpecialFileRejected {
            path: secret_path.clone(),
        },
        HostBuildError::InvalidPath {
            path: secret_path.clone(),
            reason: "bad",
        },
        HostBuildError::InvalidSandboxPath {
            path: secret_path.clone(),
            reason: "overlaps home",
        },
        HostBuildError::SandboxNotAvailable {
            path: secret_path.clone(),
        },
        HostBuildError::SnapshotFailed {
            message: format!("cp failed on {SECRET_USER} at {SECRET_HOST}"),
        },
        HostBuildError::Io {
            context: "spawn",
            source: io::Error::other(format!("denied for {SECRET_USER}@{SECRET_HOST}")),
        },
        HostBuildError::RequiresFullMode {
            reason: "opening apps requires Full host bridge mode",
        },
    ];

    let home_str = home.to_string_lossy();
    let secret_str = secret_path.to_string_lossy();
    for err in errors {
        let resp = map_error_to_response(&err, &live);
        assert!(matches!(resp, HostBuildWireResponse::Refused { .. }));
        let serialized = serde_json::to_string(&resp).unwrap();
        assert!(!serialized.contains(SECRET_USER));
        assert!(!serialized.contains(SECRET_HOST));
        assert!(!serialized.contains(home_str.as_ref()));
        assert!(!serialized.contains(secret_str.as_ref()));
    }
}

#[test]
fn malformed_trust_store_digest_fails_closed() {
    let tmp = TempDir::new().unwrap();
    let trust_path = tmp.path().join("host-build-trust.json");
    let bad_digest = json!({
        "mac-dev": {
            "demo": {
                "digest": "not-a-valid-64-hex-digest",
                "approved_at": 1,
                "scripts": {}
            }
        }
    });
    fs::write(&trust_path, serde_json::to_vec(&bad_digest).unwrap()).unwrap();
    assert!(
        load_approved_baseline(&trust_path, "mac-dev", "demo")
            .unwrap()
            .is_none(),
        "malformed digest must be ignored so Script-Gated fails closed"
    );

    fs::write(&trust_path, b"{corrupt json").unwrap();
    assert!(
        load_approved_baseline(&trust_path, "mac-dev", "demo").is_err(),
        "corrupt trust store JSON must fail closed"
    );

    // Oversized trust store (> 1 MiB) must fail closed before JSON parsing.
    fs::write(&trust_path, vec![b' '; 1024 * 1024 + 64]).unwrap();
    assert!(
        load_approved_baseline(&trust_path, "mac-dev", "demo").is_err(),
        "oversized trust store must fail closed"
    );

    // Symlink trust store must be rejected via O_NOFOLLOW.
    let real = tmp.path().join("real-trust.json");
    fs::write(&real, b"{}").unwrap();
    fs::remove_file(&trust_path).unwrap();
    std::os::unix::fs::symlink(&real, &trust_path).unwrap();
    assert!(
        load_approved_baseline(&trust_path, "mac-dev", "demo").is_err(),
        "symlink trust store must fail closed"
    );
}

#[test]
fn deadline_reader_rejects_trickle_slowloris_stream() {
    let (mut reader_end, mut writer_end) = UnixStream::pair().unwrap();
    let trickle = thread::spawn(move || {
        for _ in 0..16 {
            if writer_end.write_all(b"a").is_err() {
                break;
            }
            thread::sleep(Duration::from_millis(25));
        }
    });

    let mut deadline_reader = DeadlineReader::new(&mut reader_end, Duration::from_millis(80));
    let mut buf = [0u8; 64];
    let err = deadline_reader.read_exact(&mut buf).unwrap_err();
    assert!(
        matches!(err.kind(), io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock),
        "expected timeout error, got {err:?}"
    );
    drop(reader_end);
    trickle.join().unwrap();
}

#[test]
fn fit_response_to_frame_caps_heavy_json_escaping_and_multibyte_utf8() {
    let escaped_line = format!("{}\n", "\x01\"".repeat(32));
    let heavy_stdout = escaped_line.repeat(8_000);
    let utf8_line = format!("{}\n", "🦀漢é".repeat(16));
    let heavy_stderr = utf8_line.repeat(20_000);

    let resp = HostBuildWireResponse::Completed {
        exit_code: 1,
        timed_out: false,
        stdout: heavy_stdout,
        stderr: heavy_stderr,
        duration_ms: 99,
    };

    let fitted = fit_response_to_frame(resp);
    let encoded = serde_json::to_vec(&fitted).unwrap();
    assert!(
        encoded.len() <= MAX_RESPONSE_BYTES,
        "fitted response {} exceeded MAX_RESPONSE_BYTES {MAX_RESPONSE_BYTES}",
        encoded.len()
    );
    match fitted {
        HostBuildWireResponse::Completed {
            exit_code,
            stdout,
            stderr,
            ..
        } => {
            assert_eq!(exit_code, 1);
            assert!(stdout.contains("[output truncated to fit frame]"));
            assert!(stderr.contains("[output truncated to fit frame]"));
            assert!(std::str::from_utf8(stdout.as_bytes()).is_ok());
            assert!(std::str::from_utf8(stderr.as_bytes()).is_ok());
        }
        other => panic!("expected truncated Completed response, got {other:?}"),
    }
}

fn send_wire(sock: &Path, req: &HostBuildWireRequest) -> HostBuildWireResponse {
    let mut s = UnixStream::connect(sock).unwrap();
    write_frame(&mut s, req, MAX_REQUEST_BYTES).unwrap();
    read_frame(&mut s, MAX_RESPONSE_BYTES).unwrap()
}

#[test]
fn full_mode_skips_script_approval_while_enforcing_project_allowlist() {
    let tmp = TempDir::new().unwrap();
    let project_dir = tmp.path().join("demo");
    let tool_bin = tmp.path().join("bin");
    let fake_home = tmp.path().join("home");
    let anclav_home = tmp.path().join("anclav-home");
    let scratch_root = tmp.path().join("scratch");
    for d in [&project_dir, &tool_bin, &fake_home, &anclav_home, &scratch_root] {
        fs::create_dir_all(d).unwrap();
    }
    fs::write(project_dir.join("Package.swift"), "// swift-tools-version: 6.0\n").unwrap();
    let fake_swift = tool_bin.join("swift");
    fs::write(&fake_swift, "#!/bin/sh\necho FULL_OK\n").unwrap();
    fs::set_permissions(&fake_swift, fs::Permissions::from_mode(0o755)).unwrap();

    let spec = HostBuildSpec {
        enabled: true,
        mode: HostBuildMode::Full,
        profile_id: "mac-dev".into(),
        enabled_tools: vec![EnabledToolSpec {
            id: "apple/swift".into(),
            name: "swift".into(),
            program_path: fake_swift,
        }],
        read_roots: Vec::new(),
        permissions_path: anclav_home.join("permissions.json"),
        projects: BTreeMap::from([("demo".into(), project_dir)]),
        trust_store_path: anclav_home.join("host-build-trust.json"),
        anclav_home,
        scratch_root,
        host_home: fake_home,
        host_username: SECRET_USER.into(),
        host_hostname: SECRET_HOST.into(),
        extra_readonly_roots: Vec::new(),
        developer_dir: None,
        cargo_home_readonly: None,
        rustup_home_readonly: None,
        tool_search_path: Some(format!("{}:/usr/bin:/bin", tool_bin.display())),
        tool_dirs: vec![tool_bin],
    };
    let sock = tmp.path().join("host-build-full.sock");
    let live = Live::new(&spec);
    let runner = crate::make_runner(&spec);
    let bridge = Arc::new(crate::Bridge::new(spec, live.clone(), runner));
    let _handle = crate::spawn_unix_listener(sock.clone(), bridge).unwrap();

    let req = |project: &str| {
        HostBuildWireRequest::Run(HostBuildRun {
            project: project.into(),
            program: "swift".into(),
            args: vec!["build".into()],
            cwd_rel: None,
        })
    };
    assert_eq!(
        send_wire(&sock, &req("other")),
        HostBuildWireResponse::Refused {
            reason: "unknown project: available synced projects: demo".into()
        }
    );
    let sock_for_run = sock.clone();
    let run_handle = thread::spawn(move || send_wire(&sock_for_run, &req("demo")));
    let mut answered = false;
    for _ in 0..200 {
        if let Some(ask) = live.asks().into_iter().next() {
            assert_eq!(
                (ask.sandboxed, ask.longest, ask.changed_scripts),
                (Some(false), Some(Grant::Session), None)
            );
            assert!(live.answer_ask(&ask.id, Answer::Once));
            answered = true;
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    assert!(answered, "full mode run must ask");
    assert!(matches!(
        run_handle.join().unwrap(),
        HostBuildWireResponse::Completed { exit_code: 0, ref stdout, .. } if stdout.contains("FULL_OK")
    ));
}

#[test]
fn load_permissions_reads_grants_and_distinguishes_absent_from_unreadable() {
    let tmp = TempDir::new().unwrap();
    let spec = make_test_spec(tmp.path(), tmp.path());
    let live = Live::new(&spec);
    let perms_path = tmp.path().join("permissions.json");
    assert_eq!(load_permissions(&perms_path, &live), PermissionsLoad::Absent);

    let mut state = PermissionsState::default();
    state.set(
        "profile:p1",
        "tool:rust/cargo",
        Permission {
            enabled: true,
            grant: Grant::Always,
        },
    );
    fs::write(&perms_path, serde_json::to_vec(&state).unwrap()).unwrap();
    let PermissionsLoad::Loaded(loaded) = load_permissions(&perms_path, &live) else {
        panic!("expected Loaded permissions state");
    };
    assert_eq!(loaded.get("profile:p1", "tool:rust/cargo").grant, Grant::Always);

    fs::write(&perms_path, b"{corrupt").unwrap();
    assert_eq!(
        load_permissions(&perms_path, &live),
        PermissionsLoad::Unreadable
    );

    let real = tmp.path().join("real.json");
    fs::write(&real, serde_json::to_vec(&state).unwrap()).unwrap();
    fs::remove_file(&perms_path).unwrap();
    std::os::unix::fs::symlink(&real, &perms_path).unwrap();
    assert_eq!(
        load_permissions(&perms_path, &live),
        PermissionsLoad::Unreadable
    );
}

#[test]
fn a_refused_argument_is_logged_by_its_reason_only() {
    let tmp = TempDir::new().unwrap();
    let spec = make_test_spec(tmp.path(), tmp.path());
    let observer = Arc::new(RecordingObserver::default());
    let live = Live::with_observer(&spec, Arc::clone(&observer) as Arc<dyn crate::BridgeObserver>);
    let err = HostBuildError::InvalidArgument {
        arg: "--token=/secret-value".into(),
        reason: "absolute or home paths are not allowed: use a path inside the project",
    };
    let _ = map_error_to_response(&err, &live);
    let lines = observer.logs();
    assert!(
        lines.iter().any(|l| l.contains("host-build refused")),
        "{lines:?}"
    );
    assert!(lines.iter().all(|l| !l.contains("secret-value")), "{lines:?}");
}
