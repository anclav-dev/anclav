#![allow(clippy::unwrap_used, reason = "tests fail by panicking")]

#[path = "direct_tools_control_tests.rs"]
mod control_tests;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::thread;

use anclav_guest_protocol::host_build::{
    HostBuildRun, HostBuildWireRequest, HostBuildWireResponse, MAX_REQUEST_BYTES, MAX_RESPONSE_BYTES,
    read_frame, write_frame,
};
use tempfile::TempDir;

use super::sync::{HOST_BUILD_MARKER, HOST_TOOLS_MCP_MARKER};
use super::{
    BRIDGE_DISABLED_MSG, COMPUTER_TOOLS_FILE, CliAction, HOST_BUILD_BIN_NAME, HOST_BUILD_PATH_FILE,
    HOST_TOOLS_BIN_REL, HOST_TOOLS_MCP_BIN_NAME, LOCAL_BIN_REL, cleanup_direct_tools, exchange,
    parse_cli_args, read_enabled_tools, resolve_bridge_socket, run_host_build_cli_with, sync_direct_tools,
};

fn serve_bridge(
    sock: &Path,
    responses: Vec<HostBuildWireResponse>,
) -> thread::JoinHandle<Vec<HostBuildWireRequest>> {
    let listener = UnixListener::bind(sock).unwrap();
    thread::spawn(move || {
        let mut received = Vec::new();
        for resp in responses {
            let (mut conn, _) = listener.accept().unwrap();
            received.push(read_frame(&mut conn, MAX_REQUEST_BYTES).unwrap());
            write_frame(&mut conn, &resp, MAX_RESPONSE_BYTES).unwrap();
        }
        received
    })
}

#[test]
fn cli_parses_args_and_infers_project_and_cwd_rel_from_home_work() {
    let tmp = TempDir::new().unwrap();
    let home = tmp.path().join("home");
    let sub = home.join("work/my-app/crates/core");
    fs::create_dir_all(&sub).unwrap();
    let run = tmp.path().join("run");

    let args: Vec<String> = [
        "--run",
        &run.to_string_lossy(),
        "--",
        "xcodebuild",
        "-scheme",
        "App",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    let parsed = parse_cli_args(&args, Some(&sub), Some(&home)).unwrap();
    assert_eq!(
        parsed,
        CliAction::Run {
            run_dir: run.clone(),
            run: HostBuildRun {
                project: "my-app".into(),
                program: "xcodebuild".into(),
                args: vec!["-scheme".into(), "App".into()],
                cwd_rel: Some("crates/core".into()),
            },
        }
    );

    let explicit: Vec<String> = [
        format!("--run={}", run.display()),
        "--project".into(),
        "ios-app".into(),
        "swift".into(),
        "test".into(),
    ]
    .into();
    let parsed = parse_cli_args(&explicit, Some(tmp.path()), Some(&home)).unwrap();
    assert_eq!(
        parsed,
        CliAction::Run {
            run_dir: run.clone(),
            run: HostBuildRun {
                project: "ios-app".into(),
                program: "swift".into(),
                args: vec!["test".into()],
                cwd_rel: None,
            },
        }
    );

    assert_eq!(
        parse_cli_args(&["--help".into()], None, None).unwrap(),
        CliAction::Help
    );
    assert!(parse_cli_args(&["swift".into()], Some(&sub), Some(&home)).is_err());
    let run_s = run.to_string_lossy().into_owned();
    assert!(
        parse_cli_args(
            &["--run".into(), run_s.clone(), "/bin/sh".into()],
            Some(&sub),
            Some(&home)
        )
        .is_err()
    );
    assert!(
        parse_cli_args(
            &["--run".into(), run_s, "swift".into()],
            Some(tmp.path()),
            Some(&home)
        )
        .is_err()
    );
}

#[test]
fn resolve_bridge_socket_accepts_run_dir_sockets_and_rejects_escapes() {
    let tmp = TempDir::new().unwrap();
    let run = tmp.path().join("run");
    let other = tmp.path().join("other");
    fs::create_dir_all(run.join("nested")).unwrap();
    fs::create_dir_all(&other).unwrap();
    let canon_run = fs::canonicalize(&run).unwrap();

    assert_eq!(resolve_bridge_socket(&run).unwrap_err(), BRIDGE_DISABLED_MSG);

    let full = run.join("host-build-1.sock");
    fs::write(run.join(HOST_BUILD_PATH_FILE), format!("{}\n", full.display())).unwrap();
    assert_eq!(
        resolve_bridge_socket(&run).unwrap(),
        canon_run.join("host-build-1.sock")
    );

    fs::write(run.join(HOST_BUILD_PATH_FILE), "host-build-2.sock\n").unwrap();
    assert_eq!(
        resolve_bridge_socket(&run).unwrap(),
        canon_run.join("host-build-2.sock")
    );

    for bad in [
        "../other/evil.sock".to_owned(),
        "nested/deep.sock".to_owned(),
        format!("{}/../other/evil.sock", run.display()),
        format!("{}/evil.sock", other.display()),
        format!("{}/nested/deep.sock", run.display()),
        "bad\nsock".to_owned(),
    ] {
        fs::write(run.join(HOST_BUILD_PATH_FILE), &bad).unwrap();
        assert!(resolve_bridge_socket(&run).is_err(), "must reject {bad:?}");
    }

    let link_sock = run.join("link.sock");
    std::os::unix::fs::symlink(other.join("real.sock"), &link_sock).unwrap();
    fs::write(run.join(HOST_BUILD_PATH_FILE), "link.sock\n").unwrap();
    assert!(resolve_bridge_socket(&run).is_err());

    let real_pf = other.join("real.path");
    fs::write(&real_pf, "host-build-1.sock\n").unwrap();
    fs::remove_file(run.join(HOST_BUILD_PATH_FILE)).unwrap();
    std::os::unix::fs::symlink(&real_pf, run.join(HOST_BUILD_PATH_FILE)).unwrap();
    assert!(resolve_bridge_socket(&run).is_err());
}

#[test]
fn exchange_and_cli_round_trip_over_mock_unix_bridge() {
    let tmp = TempDir::new().unwrap();
    let run = tmp.path().join("run");
    let home = tmp.path().join("home");
    let cwd = home.join("work/shop/ios");
    fs::create_dir_all(&run).unwrap();
    fs::create_dir_all(&cwd).unwrap();

    let sock = run.join("host-build-1.sock");
    fs::write(run.join(HOST_BUILD_PATH_FILE), format!("{}\n", sock.display())).unwrap();
    let server = serve_bridge(
        &sock,
        vec![
            HostBuildWireResponse::Completed {
                exit_code: 0,
                timed_out: false,
                stdout: "ok\n".into(),
                stderr: String::new(),
                duration_ms: 15,
            },
            HostBuildWireResponse::Denied {
                reason: "denied by person".into(),
            },
        ],
    );

    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = run_host_build_cli_with(
        &[
            "--run".into(),
            run.to_string_lossy().into_owned(),
            "--".into(),
            "swift".into(),
            "build".into(),
        ],
        Some(&cwd),
        Some(&home),
        &mut out,
        &mut err,
    );
    assert_eq!(code, 0);
    assert_eq!(out, b"ok\n");
    assert!(err.is_empty());

    let denied = exchange(
        &run,
        &HostBuildWireRequest::RequestEnable {
            name: "blender".into(),
        },
    )
    .unwrap();
    assert_eq!(
        denied,
        HostBuildWireResponse::Denied {
            reason: "denied by person".into(),
        }
    );

    let asked = server.join().unwrap();
    assert_eq!(
        asked,
        vec![
            HostBuildWireRequest::Run(HostBuildRun {
                project: "shop".into(),
                program: "swift".into(),
                args: vec!["build".into()],
                cwd_rel: Some("ios".into()),
            }),
            HostBuildWireRequest::RequestEnable {
                name: "blender".into(),
            },
        ]
    );
}

#[test]
fn sync_direct_tools_respects_marker_safety_and_syncs_launchers() {
    let tmp = TempDir::new().unwrap();
    let home = tmp.path().join("home");
    let run = tmp.path().join("run");
    let local_bin = home.join(LOCAL_BIN_REL);
    fs::create_dir_all(&local_bin).unwrap();

    // Untagged user binary at ~/.local/bin/host-build must never be overwritten or removed.
    let user_script = "#!/bin/sh\necho my-own-host-build\n";
    let user_hb = local_bin.join(HOST_BUILD_BIN_NAME);
    fs::write(&user_hb, user_script).unwrap();

    let exe = PathBuf::from("/opt/anclav/current/anclav-remote");
    // Legacy launcher directory from earlier versions is cleaned up on sync.
    let legacy_launchers = home.join(".local/share/anclav/host-tools/bin");
    fs::create_dir_all(&legacy_launchers).unwrap();
    fs::write(legacy_launchers.join("old"), "#!/bin/sh\n").unwrap();
    sync_direct_tools(
        &home,
        &run,
        &exe,
        &[
            "swift".into(),
            "xcodebuild".into(),
            "../bad".into(),
            "swift".into(),
        ],
        true,
    )
    .unwrap();
    assert!(!home.join(".local/share/anclav/host-tools").exists());

    assert_eq!(fs::read_to_string(&user_hb).unwrap(), user_script);
    let mcp_shim = fs::read_to_string(local_bin.join(HOST_TOOLS_MCP_BIN_NAME)).unwrap();
    assert!(mcp_shim.contains(HOST_TOOLS_MCP_MARKER), "{mcp_shim}");
    assert!(mcp_shim.contains("host-tools-mcp --run"), "{mcp_shim}");

    let state_path = run.join(COMPUTER_TOOLS_FILE);
    assert_eq!(
        fs::metadata(&state_path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(read_enabled_tools(&state_path), vec!["swift", "xcodebuild"]);

    let launchers = home.join(HOST_TOOLS_BIN_REL);
    let swift_launcher = fs::read_to_string(launchers.join("swift")).unwrap();
    assert!(swift_launcher.contains("exec \"$HOME/.local/bin/host-build\" -- 'swift' \"$@\""));
    assert_eq!(
        fs::metadata(launchers.join("swift"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o755
    );
    assert!(launchers.join("xcodebuild").is_file());

    sync_direct_tools(&home, &run, &exe, &["swift".into()], true).unwrap();
    assert!(launchers.join("swift").is_file());
    assert!(!launchers.join("xcodebuild").exists());

    // Bridge still enabled with 0 tools: launchers removed, host-tools-mcp stays active.
    sync_direct_tools(&home, &run, &exe, &[], true).unwrap();
    assert!(!launchers.exists());
    assert!(local_bin.join(HOST_TOOLS_MCP_BIN_NAME).is_file());
    assert!(read_enabled_tools(&state_path).is_empty());

    // Bridge disabled with 0 tools: host-tools-mcp removed, untagged user binary untouched.
    sync_direct_tools(&home, &run, &exe, &[], false).unwrap();
    assert!(!launchers.exists());
    assert!(!local_bin.join(HOST_TOOLS_MCP_BIN_NAME).exists());
    assert_eq!(fs::read_to_string(&user_hb).unwrap(), user_script);

    fs::remove_file(&user_hb).unwrap();
    sync_direct_tools(&home, &run, &exe, &["swift".into()], true).unwrap();
    assert!(fs::read_to_string(&user_hb).unwrap().contains(HOST_BUILD_MARKER));
    fs::write(run.join(HOST_BUILD_PATH_FILE), "host-build-1.sock\n").unwrap();
    cleanup_direct_tools(&home, &run);
    assert!(!user_hb.exists());
    assert!(!local_bin.join(HOST_TOOLS_MCP_BIN_NAME).exists());
    assert!(!state_path.exists());
    assert!(!run.join(HOST_BUILD_PATH_FILE).exists());
}
