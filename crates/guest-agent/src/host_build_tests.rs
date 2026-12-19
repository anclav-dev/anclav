#![allow(clippy::unwrap_used, reason = "tests fail by panicking")]

use std::os::unix::net::UnixListener;
use std::path::Path;
use std::thread;

use anclav_guest_protocol::host_build::{
    HostBuildRun, HostBuildWireRequest, HostBuildWireResponse, MAX_REQUEST_BYTES, MAX_RESPONSE_BYTES,
    read_frame, write_frame,
};
use tempfile::TempDir;

use super::*;

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

fn run(project: &str, program: &str, args: &[&str], cwd_rel: Option<&str>) -> HostBuildRun {
    HostBuildRun {
        project: project.into(),
        program: program.into(),
        args: strings(args),
        cwd_rel: cwd_rel.map(Into::into),
    }
}

fn invoke(args: &[&str], cwd: &str, sock: Option<&Path>) -> (i32, String, String) {
    let inv = Invocation {
        cwd: Some(Path::new(cwd)),
        home: Some(Path::new("/home/dev")),
        socket: sock,
    };
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run_cli(&strings(args), &inv, &mut out, &mut err);
    (
        code,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

fn serve(
    sock: &Path,
    responses: Vec<HostBuildWireResponse>,
) -> thread::JoinHandle<Vec<HostBuildWireRequest>> {
    let listener = UnixListener::bind(sock).unwrap();
    thread::spawn(move || {
        let mut asked = Vec::new();
        for resp in responses {
            let (mut conn, _) = listener.accept().unwrap();
            asked.push(read_frame(&mut conn, MAX_REQUEST_BYTES).unwrap());
            write_frame(&mut conn, &resp, MAX_RESPONSE_BYTES).unwrap();
        }
        asked
    })
}

fn assert_neutral(text: &str) {
    let lower = text.to_ascii_lowercase();
    let forbidden_a = ["on", "clave"].concat();
    let forbidden_b = ["en", "clave"].concat();
    assert!(
        !lower.contains(&forbidden_a),
        "guest output must never contain old product name: {text}"
    );
    assert!(
        !lower.contains(&forbidden_b),
        "guest output must never contain old product name: {text}"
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

    std::os::unix::fs::symlink(&real_work, real_home.join("work")).unwrap();
    let home_link = tmp.path().join("home-link");
    std::os::unix::fs::symlink(&real_home, &home_link).unwrap();

    let canonical_cwd = std::fs::canonicalize(&project_sub).unwrap();
    assert_eq!(
        infer_project_from_cwd(&canonical_cwd, &home_link),
        Some("my-app".into())
    );
    assert_eq!(
        infer_project_from_cwd(&home_link.join("work/my-app/crates/sub"), &real_home),
        Some("my-app".into())
    );
}

#[test]
fn cli_arg_parsing_handles_inferred_explicit_and_program_flags() {
    let home = Path::new("/home/dev");
    let cwd = Path::new("/home/dev/work/my-app/crates/core");
    let parse = |args: &[&str], cwd: Option<&Path>| parse_cli_args(&strings(args), cwd, Some(home));

    assert_eq!(
        parse(&["cargo", "test", "-p", "core", "--", "--nocapture"], Some(cwd)).unwrap(),
        CliAction::Run(run(
            "my-app",
            "cargo",
            &["test", "-p", "core", "--", "--nocapture"],
            Some("crates/core")
        ))
    );
    assert_eq!(
        parse(
            &["--project", "ios-app", "swift", "build"],
            Some(Path::new("/tmp"))
        )
        .unwrap(),
        CliAction::Run(run("ios-app", "swift", &["build"], None))
    );
    assert_eq!(
        parse(&["--project=mac-ui", "--", "xcodebuild", "-list"], None).unwrap(),
        CliAction::Run(run("mac-ui", "xcodebuild", &["-list"], None))
    );
    assert_eq!(parse(&["--help"], Some(cwd)).unwrap(), CliAction::Help);

    // ADR 0030 `--missing` is gone and rejected as an unknown option.
    assert!(parse(&["--missing", "xcodebuild"], Some(cwd)).is_err());
    assert!(parse(&["cargo", "check"], Some(Path::new("/tmp"))).is_err());
    assert!(parse(&["--project", "../etc", "cargo", "check"], None).is_err());
    assert!(parse(&["--project=", "cargo", "check"], None).is_err());
    assert!(parse(&[], Some(cwd)).is_err());
    assert!(parse(&["--unknown", "cargo"], Some(cwd)).is_err());
    assert!(parse(&["/usr/bin/xcrun", "--show-sdk-path"], Some(cwd)).is_err());
}

#[test]
fn responses_render_completed_denied_and_refused() {
    let tmp = TempDir::new().unwrap();
    let sock = tmp.path().join("bridge.sock");
    let server = serve(
        &sock,
        vec![
            HostBuildWireResponse::Completed {
                exit_code: 3,
                timed_out: false,
                stdout: "partial\n".into(),
                stderr: "error: failed\n".into(),
                duration_ms: 120,
            },
            HostBuildWireResponse::Denied {
                reason: "denied by the person".into(),
            },
            HostBuildWireResponse::Refused {
                reason: "a build is already running".into(),
            },
        ],
    );
    let here = "/home/dev/work/my-app/sub";
    let (code, out, err) = invoke(&["cargo", "check"], here, Some(&sock));
    assert_eq!(
        (code, out.as_str(), err.as_str()),
        (3, "partial\n", "error: failed\n")
    );

    let (code, out, err) = invoke(&["cargo", "check"], here, Some(&sock));
    assert_eq!(code, EXIT_REFUSED);
    assert!(out.is_empty());
    assert!(err.contains("denied: denied by the person"));
    assert_neutral(&err);

    let (code, _, err) = invoke(&["cargo", "check"], here, Some(&sock));
    assert_eq!(code, EXIT_REFUSED);
    assert!(err.contains("a build is already running"));
    assert_neutral(&err);

    let asked = server.join().unwrap();
    assert!(
        asked
            .iter()
            .all(|r| *r == HostBuildWireRequest::Run(run("my-app", "cargo", &["check"], Some("sub"))))
    );
}

#[test]
fn disabled_bridge_and_all_cli_strings_stay_strictly_neutral() {
    let tmp = TempDir::new().unwrap();
    let missing_sock = tmp.path().join("not-listening.sock");
    let (code, _, err) = invoke(&["cargo", "check"], "/home/dev/work/my-app", Some(&missing_sock));
    assert_eq!(code, EXIT_REFUSED);
    assert!(err.contains(BRIDGE_DISABLED_MSG), "{err}");
    assert_neutral(&err);

    assert!(is_invoked_as_cli("/usr/local/bin/host-build"));
    assert!(is_invoked_as_cli("host-build"));
    assert!(!is_invoked_as_cli("/usr/local/bin/guest-agent"));
    assert!(!is_invoked_as_cli("xcodebuild"));
    for text in [CLI_NAME, USAGE, BRIDGE_DISABLED_MSG] {
        assert_neutral(text);
    }
    let (code, out, err) = invoke(&["--help"], "/tmp", None);
    assert_eq!((code, err.as_str()), (0, ""));
    assert_neutral(&out);
    let (code, _, err) = invoke(&[], "/tmp", None);
    assert_eq!(code, EXIT_USAGE);
    assert_neutral(&err);
}
