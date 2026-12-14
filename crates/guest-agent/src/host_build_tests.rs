#![allow(clippy::unwrap_used, reason = "tests fail by panicking")]

use std::os::unix::net::UnixListener;
use std::path::Path;
use std::thread;

use anclav_guest_protocol::host_build::{
    HostBuildWireRequest, HostBuildWireResponse, MAX_REQUEST_BYTES, MAX_RESPONSE_BYTES, read_frame,
    write_frame,
};
use tempfile::TempDir;

use super::*;

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

fn assert_neutral(text: &str) {
    let lower = text.to_ascii_lowercase();
    let forbidden_a = ["on", "clave"].concat();
    let forbidden_b = ["en", "clave"].concat();
    assert!(
        !lower.contains(&forbidden_a),
        "guest output must never contain product name: {text}"
    );
    assert!(
        !lower.contains(&forbidden_b),
        "guest output must never contain product name: {text}"
    );
}

#[test]
fn infer_project_extracts_top_directory_under_home_work() {
    let home = Path::new("/home/dev");
    assert_eq!(
        infer_project_from_cwd(Path::new("/home/dev/work/my-app"), home),
        Some("my-app".into())
    );
    assert_eq!(
        infer_project_from_cwd(Path::new("/home/dev/work/my-app/sub/dir"), home),
        Some("my-app".into())
    );
    assert_eq!(infer_project_from_cwd(Path::new("/home/dev/work"), home), None);
    assert_eq!(
        infer_project_from_cwd(Path::new("/home/dev/other/my-app"), home),
        None
    );
    assert_eq!(infer_project_from_cwd(Path::new("/tmp/work/my-app"), home), None);
}

#[test]
fn infer_project_handles_symlinked_home_and_work_directories() {
    let tmp = TempDir::new().unwrap();
    let real_home = tmp.path().join("real-home");
    let real_work = tmp.path().join("real-work");
    let project_sub = real_work.join("my-app/crates/sub");
    std::fs::create_dir_all(&real_home).unwrap();
    std::fs::create_dir_all(&project_sub).unwrap();

    // Symlink `~/work -> real-work` and `home-link -> real-home`.
    std::os::unix::fs::symlink(&real_work, real_home.join("work")).unwrap();
    let home_link = tmp.path().join("home-link");
    std::os::unix::fs::symlink(&real_home, &home_link).unwrap();

    // Canonical cwd vs symlinked $HOME.
    let canonical_cwd = std::fs::canonicalize(&project_sub).unwrap();
    assert_eq!(
        infer_project_from_cwd(&canonical_cwd, &home_link),
        Some("my-app".into())
    );
    // Symlinked cwd vs real $HOME.
    assert_eq!(
        infer_project_from_cwd(&home_link.join("work/my-app/crates/sub"), &real_home),
        Some("my-app".into())
    );
}

#[test]
fn cli_arg_parsing_handles_inferred_explicit_and_tool_flags() {
    let home = Path::new("/home/dev");
    let cwd = Path::new("/home/dev/work/my-app/crates/core");

    // Inferred project; `-p` after `cargo` belongs to cargo, NOT host-build!
    let parsed = parse_cli_args(
        &strings(&["cargo", "test", "-p", "core", "--", "--nocapture"]),
        Some(cwd),
        Some(home),
    )
    .unwrap();
    assert_eq!(
        parsed,
        CliAction::Run(HostBuildWireRequest {
            project: "my-app".into(),
            tool: "cargo".into(),
            args: strings(&["test", "-p", "core", "--", "--nocapture"]),
            cwd_rel: Some("crates/core".into()),
        })
    );

    // Explicit `--project` overrides cwd inference and works outside ~/work.
    let parsed = parse_cli_args(
        &strings(&["--project", "ios-app", "swift", "build"]),
        Some(Path::new("/tmp")),
        Some(home),
    )
    .unwrap();
    assert_eq!(
        parsed,
        CliAction::Run(HostBuildWireRequest {
            project: "ios-app".into(),
            tool: "swift".into(),
            args: strings(&["build"]),
            cwd_rel: None,
        })
    );

    // `--project=name` and `-p name` forms.
    let parsed = parse_cli_args(&strings(&["--project=mac-ui", "npm", "run", "build"]), None, None).unwrap();
    assert_eq!(
        parsed,
        CliAction::Run(HostBuildWireRequest {
            project: "mac-ui".into(),
            tool: "npm".into(),
            args: strings(&["run", "build"]),
            cwd_rel: None,
        })
    );

    assert_eq!(
        parse_cli_args(&strings(&["--help"]), Some(cwd), Some(home)).unwrap(),
        CliAction::Help
    );

    // Errors: missing project context, path traversal in --project, empty --project=, missing tool, unknown option.
    assert!(parse_cli_args(&strings(&["cargo", "check"]), Some(Path::new("/tmp")), Some(home)).is_err());
    assert!(parse_cli_args(&strings(&["--project", "../etc", "cargo", "check"]), None, None).is_err());
    assert!(parse_cli_args(&strings(&["--project=", "cargo", "check"]), None, None).is_err());
    assert!(parse_cli_args(&strings(&[]), Some(cwd), Some(home)).is_err());
    assert!(parse_cli_args(&strings(&["--unknown", "cargo"]), Some(cwd), Some(home)).is_err());

    // `strip_prefix` removes only one `--project=` prefix.
    let parsed = parse_cli_args(
        &strings(&["--project=--project=app", "cargo", "check"]),
        None,
        None,
    )
    .unwrap();
    assert_eq!(
        parsed,
        CliAction::Run(HostBuildWireRequest {
            project: "--project=app".into(),
            tool: "cargo".into(),
            args: strings(&["check"]),
            cwd_rel: None,
        })
    );
}

#[test]
fn mock_unix_socket_round_trips_completed_approval_and_refused_responses() {
    let tmp = TempDir::new().unwrap();
    let sock = tmp.path().join("host-build.sock");
    let listener = UnixListener::bind(&sock).unwrap();

    let server = thread::spawn(move || {
        let responses = [
            HostBuildWireResponse::Completed {
                exit_code: 0,
                timed_out: false,
                stdout: "Finished dev\n".into(),
                stderr: "warning: unused\n".into(),
                duration_ms: 120,
            },
            HostBuildWireResponse::NeedsApproval {
                changed_scripts: vec!["Cargo.toml".into(), "build.rs".into()],
                digest: "a".repeat(64),
            },
            HostBuildWireResponse::Refused {
                reason: "a build is already running".into(),
            },
        ];
        for resp in responses {
            let (mut conn, _) = listener.accept().unwrap();
            let req: HostBuildWireRequest = read_frame(&mut conn, MAX_REQUEST_BYTES).unwrap();
            assert_eq!(req.project, "my-app");
            assert_eq!(req.tool, "cargo");
            assert_eq!(req.args, vec!["check".to_owned()]);
            write_frame(&mut conn, &resp, MAX_RESPONSE_BYTES).unwrap();
        }
    });

    let home = Path::new("/home/dev");
    let cwd = Path::new("/home/dev/work/my-app/sub");

    // 1. Completed
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run_cli_with_socket(
        &strings(&["cargo", "check"]),
        Some(cwd),
        Some(home),
        Some(&sock),
        &mut out,
        &mut err,
    );
    assert_eq!(code, 0);
    assert_eq!(String::from_utf8(out).unwrap(), "Finished dev\n");
    assert_eq!(String::from_utf8(err).unwrap(), "warning: unused\n");

    // 2. NeedsApproval
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run_cli_with_socket(
        &strings(&["cargo", "check"]),
        Some(cwd),
        Some(home),
        Some(&sock),
        &mut out,
        &mut err,
    );
    assert_eq!(code, EXIT_NEEDS_APPROVAL);
    assert!(out.is_empty());
    let err_text = String::from_utf8(err).unwrap();
    assert!(err_text.contains("host approval"));
    assert!(err_text.contains("Cargo.toml"));
    assert!(err_text.contains(&"a".repeat(64)));
    assert_neutral(&err_text);

    // 3. Refused
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run_cli_with_socket(
        &strings(&["cargo", "check"]),
        Some(cwd),
        Some(home),
        Some(&sock),
        &mut out,
        &mut err,
    );
    assert_eq!(code, EXIT_REFUSED);
    let err_text = String::from_utf8(err).unwrap();
    assert!(err_text.contains("a build is already running"));
    assert_neutral(&err_text);

    server.join().unwrap();
}

#[test]
fn disabled_bridge_and_all_cli_strings_stay_strictly_neutral() {
    let tmp = TempDir::new().unwrap();
    let missing_sock = tmp.path().join("not-listening.sock");
    let home = Path::new("/home/dev");
    let cwd = Path::new("/home/dev/work/my-app");

    // Missing socket -> clean neutral disabled message.
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run_cli_with_socket(
        &strings(&["cargo", "check"]),
        Some(cwd),
        Some(home),
        Some(&missing_sock),
        &mut out,
        &mut err,
    );
    assert_eq!(code, EXIT_REFUSED);
    let disabled_err = String::from_utf8(err).unwrap();
    assert!(disabled_err.contains(BRIDGE_DISABLED_MSG));
    assert_neutral(&disabled_err);

    // Help text and CLI name.
    assert!(is_invoked_as_cli("/usr/local/bin/host-build"));
    assert!(is_invoked_as_cli("host-build"));
    assert!(!is_invoked_as_cli("/usr/local/bin/guest-agent"));
    assert_neutral(CLI_NAME);
    assert_neutral(USAGE);
    assert_neutral(BRIDGE_DISABLED_MSG);

    // Help command output.
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run_cli_with_socket(&strings(&["--help"]), None, None, None, &mut out, &mut err);
    assert_eq!(code, 0);
    assert_neutral(&String::from_utf8(out).unwrap());
    assert!(err.is_empty());

    // Usage error output.
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run_cli_with_socket(&strings(&[]), None, None, None, &mut out, &mut err);
    assert_eq!(code, EXIT_USAGE);
    assert_neutral(&String::from_utf8(err).unwrap());
}

#[test]
fn multicall_argv0_dispatches_transparent_shims_and_preserves_all_args() {
    let home = Path::new("/home/dev");
    let cwd = Path::new("/home/dev/work/ios-app/App");

    for (argv0, tool, args) in [
        ("/usr/local/bin/swift", "swift", &["build", "-c", "release"][..]),
        (
            "/usr/local/bin/xcodebuild",
            "xcodebuild",
            &["-project", "App.xcodeproj", "-scheme", "App", "build"][..],
        ),
        ("xcrun", "xcrun", &["simctl", "list", "devices"][..]),
        ("codesign", "codesign", &["-s", "-", "--force", "MyApp.app"][..]),
        ("/usr/local/bin/open", "open", &["-n", "build/MyApp.app"][..]),
    ] {
        assert!(is_invoked_as_cli(argv0), "expected shim recognition for {argv0}");
        let action = parse_invoked_args(argv0, &strings(args), Some(cwd), Some(home)).unwrap();
        assert_eq!(
            action,
            CliAction::Run(HostBuildWireRequest {
                project: "ios-app".into(),
                tool: tool.into(),
                args: strings(args),
                cwd_rel: Some("App".into()),
            })
        );
    }

    // Shim outside ~/work/<project> fails with neutral message.
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run_invoked_with_socket(
        "/usr/local/bin/swift",
        &strings(&["build"]),
        Some(Path::new("/tmp")),
        Some(home),
        None,
        &mut out,
        &mut err,
    );
    assert_eq!(code, EXIT_USAGE);
    let msg = String::from_utf8(err).unwrap();
    assert!(msg.contains("swift:"));
    assert_neutral(&msg);

    // Shim invocation with missing bridge uses shim label (`swift:`), not `host-build:`.
    let tmp = TempDir::new().unwrap();
    let missing_sock = tmp.path().join("missing.sock");
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run_invoked_with_socket(
        "/usr/local/bin/swift",
        &strings(&["build"]),
        Some(cwd),
        Some(home),
        Some(&missing_sock),
        &mut out,
        &mut err,
    );
    assert_eq!(code, EXIT_REFUSED);
    let msg = String::from_utf8(err).unwrap();
    assert!(msg.starts_with("swift: "), "expected shim label prefix: {msg}");
    assert!(!msg.starts_with("host-build:"));
    assert_neutral(&msg);
}
