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

/// Debian's commands beside `fallback`, as the image's index lists them.
const DEBIAN_INDEX: &str = "cc\t\nmake\tmake\nmake\tmake-guile\npip3\tpython3-pip\n";

/// Writes the index [`invoke`] reads with fallback folder `dir/fallback`.
fn write_index(dir: &Path) {
    std::fs::write(dir.join("linux-commands"), DEBIAN_INDEX).unwrap();
}

/// Runs the CLI against `sock` from `cwd` under `/home/dev`, remembering in
/// `fallback`, with the index beside it.
fn invoke(args: &[&str], cwd: &str, sock: Option<&Path>, fallback: &Path) -> (i32, String, String) {
    let index = fallback.with_file_name("linux-commands");
    let inv = Invocation {
        cwd: Some(Path::new(cwd)),
        home: Some(Path::new("/home/dev")),
        socket: sock,
        fallback_dir: fallback,
        linux_commands: &index,
    };
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run_cli(&strings(args), &inv, &mut out, &mut err);
    (
        code,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

/// A bridge answering each connection with the next of `responses`; returns what it was asked.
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

fn completed(stdout: &str) -> HostBuildWireResponse {
    HostBuildWireResponse::Completed {
        exit_code: 0,
        timed_out: false,
        stdout: stdout.into(),
        stderr: String::new(),
        duration_ms: 5,
    }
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
fn cli_arg_parsing_handles_inferred_explicit_and_program_flags() {
    let home = Path::new("/home/dev");
    let cwd = Path::new("/home/dev/work/my-app/crates/core");
    let parse = |args: &[&str], cwd: Option<&Path>| parse_cli_args(&strings(args), cwd, Some(home));

    // Inferred project; `-p` after the program belongs to it, not to host-build.
    assert_eq!(
        parse(&["cargo", "test", "-p", "core", "--", "--nocapture"], Some(cwd)).unwrap(),
        CliAction::Run(run(
            "my-app",
            "cargo",
            &["test", "-p", "core", "--", "--nocapture"],
            Some("crates/core")
        ))
    );
    // Explicit `--project`, `--project=` and `--` forms.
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

    // Errors: no project context, traversal in --project, empty --project=, no program,
    // unknown option, a program given as a path.
    assert!(parse(&["cargo", "check"], Some(Path::new("/tmp"))).is_err());
    assert!(parse(&["--project", "../etc", "cargo", "check"], None).is_err());
    assert!(parse(&["--project=", "cargo", "check"], None).is_err());
    assert!(parse(&[], Some(cwd)).is_err());
    assert!(parse(&["--unknown", "cargo"], Some(cwd)).is_err());
    assert!(parse(&["/usr/bin/xcrun", "--show-sdk-path"], Some(cwd)).is_err());
}

#[test]
fn a_missing_command_is_asked_about_then_run_on_the_computer_and_remembered() {
    let tmp = TempDir::new().unwrap();
    write_index(tmp.path());
    let sock = tmp.path().join("bridge.sock");
    let fallback = tmp.path().join("fallback");
    std::fs::create_dir_all(&fallback).unwrap();
    let server = serve(
        &sock,
        vec![
            HostBuildWireResponse::Lookup { found: true },
            completed("Build Succeeded\n"),
        ],
    );
    let (code, out, err) = invoke(
        &["--missing", "xcodebuild", "-scheme", "App", "build"],
        "/home/dev/work/ios-app/App",
        Some(&sock),
        &fallback,
    );
    assert_eq!((code, out.as_str(), err.as_str()), (0, "Build Succeeded\n", ""));
    let asked = server.join().unwrap();
    assert_eq!(
        asked,
        vec![
            HostBuildWireRequest::Lookup {
                name: "xcodebuild".into()
            },
            HostBuildWireRequest::Run(run(
                "ios-app",
                "xcodebuild",
                &["-scheme", "App", "build"],
                Some("App")
            )),
        ]
    );
    let launcher = std::fs::read_to_string(fallback.join("xcodebuild")).unwrap();
    assert!(launcher.contains("host-build -- xcodebuild"), "{launcher}");
    assert_neutral(&launcher);
}

#[test]
fn a_command_the_computer_lacks_stays_not_found_and_outside_a_project_nothing_is_asked() {
    let tmp = TempDir::new().unwrap();
    write_index(tmp.path());
    let sock = tmp.path().join("bridge.sock");
    let fallback = tmp.path().join("fallback");
    let server = serve(&sock, vec![HostBuildWireResponse::Lookup { found: false }]);
    let (code, out, err) = invoke(
        &["--missing", "pbpaste"],
        "/home/dev/work/app",
        Some(&sock),
        &fallback,
    );
    assert_eq!((code, out.as_str()), (EXIT_NOT_FOUND, ""));
    assert_eq!(err, "pbpaste: command not found\n");
    assert_eq!(server.join().unwrap().len(), 1, "one question, no run");
    assert!(!fallback.join("pbpaste").exists());

    // Outside ~/work, or with the bridge gone: plain «not found», no question.
    let gone = tmp.path().join("gone.sock");
    for (cwd, sock) in [("/tmp", None), ("/home/dev/work/app", Some(gone.as_path()))] {
        let (code, _, err) = invoke(&["--missing", "xcodebuild"], cwd, sock, &fallback);
        assert_eq!(
            (code, err.as_str()),
            (EXIT_NOT_FOUND, "xcodebuild: command not found\n")
        );
    }
    let (code, _, err) = invoke(
        &["--missing", "../x"],
        "/home/dev/work/app",
        Some(&gone),
        &fallback,
    );
    assert_eq!(
        (code, err.as_str()),
        (EXIT_NOT_FOUND, "../x: command not found\n")
    );
}

/// A bridge that would say yes to anything, for `wait`: how many times it was asked.
fn watch(sock: &Path, wait: Duration) -> thread::JoinHandle<usize> {
    let listener = UnixListener::bind(sock).unwrap();
    listener.set_nonblocking(true).unwrap();
    let yes = HostBuildWireResponse::Lookup { found: true };
    thread::spawn(move || {
        let (mut asked, until) = (0, std::time::Instant::now() + wait);
        while std::time::Instant::now() < until {
            if let Ok((mut conn, _)) = listener.accept() {
                conn.set_nonblocking(false).unwrap();
                let _: HostBuildWireRequest = read_frame(&mut conn, MAX_REQUEST_BYTES).unwrap();
                write_frame(&mut conn, &yes, MAX_RESPONSE_BYTES).unwrap();
                asked += 1;
            }
            thread::sleep(Duration::from_millis(10));
        }
        asked
    })
}

#[test]
fn a_command_debian_provides_is_the_machines_to_install_and_never_asked() {
    let tmp = TempDir::new().unwrap();
    write_index(tmp.path());
    let sock = tmp.path().join("bridge.sock");
    let fallback = tmp.path().join("fallback");
    std::fs::create_dir_all(&fallback).unwrap();
    let asked = watch(&sock, Duration::from_millis(800));
    let here = "/home/dev/work/app";
    let (code, out, err) = invoke(&["--missing", "make", "-j4"], here, Some(&sock), &fallback);
    assert_eq!((code, out.as_str()), (EXIT_NOT_FOUND, ""));
    assert_eq!(
        err,
        "Command 'make' not found, but can be installed with:\n\
         sudo apt install make\nsudo apt install make-guile\n"
    );
    // Debian has `cc` only through an alternative: no package to name, still not asked.
    let (code, _, err) = invoke(&["--missing", "cc", "x.c"], here, Some(&sock), &fallback);
    assert_eq!((code, err.as_str()), (EXIT_NOT_FOUND, "cc: command not found\n"));
    // Without the index nothing can be told apart: nothing is asked.
    std::fs::remove_file(tmp.path().join("linux-commands")).unwrap();
    let (code, _, err) = invoke(&["--missing", "xcodebuild"], here, Some(&sock), &fallback);
    assert_eq!(
        (code, err.as_str()),
        (EXIT_NOT_FOUND, "xcodebuild: command not found\n")
    );
    assert_eq!(asked.join().unwrap(), 0, "the computer was never asked");
    let launchers = std::fs::read_dir(&fallback).unwrap().count();
    assert_eq!(launchers, 0, "no launcher for any of them");
}

#[test]
fn responses_render_as_if_the_program_ran_here() {
    let tmp = TempDir::new().unwrap();
    let sock = tmp.path().join("bridge.sock");
    let fallback = tmp.path().join("fallback");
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
            HostBuildWireResponse::NeedsApproval {
                changed_scripts: vec!["Cargo.toml".into(), "build.rs".into()],
                digest: "a".repeat(64),
            },
            HostBuildWireResponse::Refused {
                reason: "a build is already running".into(),
            },
        ],
    );
    let here = "/home/dev/work/my-app/sub";
    let (code, out, err) = invoke(&["cargo", "check"], here, Some(&sock), &fallback);
    assert_eq!(
        (code, out.as_str(), err.as_str()),
        (3, "partial\n", "error: failed\n")
    );

    let (code, out, err) = invoke(&["cargo", "check"], here, Some(&sock), &fallback);
    assert_eq!(code, EXIT_NEEDS_APPROVAL);
    assert!(out.is_empty());
    assert!(err.contains("host approval") && err.contains("Cargo.toml") && err.contains(&"a".repeat(64)));
    assert_neutral(&err);

    let (code, _, err) = invoke(&["cargo", "check"], here, Some(&sock), &fallback);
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
    let fallback = tmp.path().join("fallback");
    let (code, _, err) = invoke(
        &["cargo", "check"],
        "/home/dev/work/my-app",
        Some(&missing_sock),
        &fallback,
    );
    assert_eq!(code, EXIT_REFUSED);
    assert!(err.contains(BRIDGE_DISABLED_MSG), "{err}");
    assert_neutral(&err);

    assert!(is_invoked_as_cli("/usr/local/bin/host-build"));
    assert!(is_invoked_as_cli("host-build"));
    assert!(!is_invoked_as_cli("/usr/local/bin/guest-agent"));
    assert!(
        !is_invoked_as_cli("xcodebuild"),
        "launchers name the program to host-build instead"
    );
    for text in [CLI_NAME, USAGE, BRIDGE_DISABLED_MSG] {
        assert_neutral(text);
    }
    let (code, out, err) = invoke(&["--help"], "/tmp", None, &fallback);
    assert_eq!((code, err.as_str()), (0, ""));
    assert_neutral(&out);
    let (code, _, err) = invoke(&[], "/tmp", None, &fallback);
    assert_eq!(code, EXIT_USAGE);
    assert_neutral(&err);
}
