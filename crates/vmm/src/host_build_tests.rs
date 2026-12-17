#![allow(clippy::unwrap_used, clippy::panic, reason = "tests fail by panicking")]

use std::fs;
use std::sync::{Arc, Barrier};
use std::thread;

use anclav_guest_protocol::host_build::HostBuildWireResponse;
use anclav_vmm_protocol::host_build::{HostBuildResult, read_last_build};
use tempfile::TempDir;

use super::fixtures::*;
use super::{SyncFlusher, replace_projects};

#[test]
fn listener_refuses_unknown_project_enforces_approval_and_redacts_output() {
    let tmp = TempDir::new().unwrap();
    let project_dir = tmp.path().join(format!("Users/{SECRET_USER}/src/demo"));
    fs::create_dir_all(&project_dir).unwrap();
    fs::write(
        project_dir.join("Cargo.toml"),
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    fs::write(project_dir.join("build.rs"), "fn main() {}\n").unwrap();

    let spec = make_test_spec(tmp.path(), &project_dir);
    let sock = tmp.path().join("host-build.sock");
    let runner = Arc::new(PolicyAndRedactRunner {
        spec: spec.clone(),
        barrier: None,
    });
    let flushed = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let flushed_log = Arc::clone(&flushed);
    let sync_hook: SyncFlusher = Arc::new(move |project, _| {
        flushed_log.lock().unwrap().push(project.to_owned());
    });
    let _live = spawn_listener(&sock, spec.clone(), runner, Some(sync_hook));

    // 1. Unknown project is strictly refused (guest cannot pass a host path).
    let resp = send_check(&sock, &project_dir.to_string_lossy());
    assert_eq!(
        resp,
        HostBuildWireResponse::Refused {
            reason: "unknown project".into()
        }
    );
    assert_no_host_leak(&resp, &spec.host_home, &project_dir);

    // 2. A program that is not a developer tool is refused, and recorded as not started.
    let resp = send_request(&sock, &run_request("demo", "sh", &["-c", "id"]));
    assert_eq!(
        resp,
        HostBuildWireResponse::Refused {
            reason: "not a developer tool on this computer".into()
        }
    );
    let last = read_last_build(tmp.path()).unwrap();
    assert_eq!(
        (last.project.as_str(), last.result),
        ("demo", HostBuildResult::Refused)
    );

    // 3. Unapproved build scripts return NeedsApproval with digest and relative script paths.
    let resp = send_check(&sock, "demo");
    let digest = match &resp {
        HostBuildWireResponse::NeedsApproval {
            changed_scripts,
            digest,
        } => {
            assert!(changed_scripts.contains(&"Cargo.toml".to_owned()));
            assert!(changed_scripts.contains(&"build.rs".to_owned()));
            assert_eq!(digest.len(), 64);
            digest.clone()
        }
        other => panic!("expected NeedsApproval, got {other:?}"),
    };
    assert_no_host_leak(&resp, &spec.host_home, &project_dir);
    assert_eq!(
        read_last_build(tmp.path()).unwrap().result,
        HostBuildResult::NeedsApproval
    );

    // 4. Write approval to trust store JSON (matching FsHostBuildTrustStore schema) -> Completed!
    write_trust_approval(&spec.trust_store_path, "mac-dev", "demo", &digest);

    let resp = send_check(&sock, "demo");
    match &resp {
        HostBuildWireResponse::Completed {
            exit_code,
            timed_out,
            stdout,
            duration_ms,
            ..
        } => {
            assert_eq!(*exit_code, 0);
            assert!(!timed_out);
            assert_eq!(*duration_ms, 42);
            assert!(stdout.contains("/work/demo"));
            assert!(stdout.contains("workstation"));
            assert!(stdout.contains("/home/user"));
        }
        other => panic!("expected Completed, got {other:?}"),
    }
    assert_no_host_leak(&resp, &spec.host_home, &project_dir);
    assert!(
        flushed.lock().unwrap().iter().any(|p| p == "demo"),
        "target project sync must flush before build runs"
    );
    assert_eq!(
        read_last_build(tmp.path()).unwrap().result,
        HostBuildResult::Succeeded
    );
}

#[test]
fn the_machine_asks_one_name_at_a_time_and_learns_only_yes_or_no() {
    let tmp = TempDir::new().unwrap();
    let project_dir = tmp.path().join("demo");
    fs::create_dir_all(&project_dir).unwrap();
    let spec = make_test_spec(tmp.path(), &project_dir);
    let sock = tmp.path().join("host-build.sock");
    let runner = Arc::new(PolicyAndRedactRunner {
        spec: spec.clone(),
        barrier: None,
    });
    let _live = spawn_listener(&sock, spec, runner, None);
    assert_eq!(
        lookup(&sock, "cargo"),
        HostBuildWireResponse::Lookup { found: true }
    );
    for name in ["pbpaste", "../developer-tools/cargo", "/bin/sh", ""] {
        assert_eq!(
            lookup(&sock, name),
            HostBuildWireResponse::Lookup { found: false },
            "{name}"
        );
    }
    // Neither a question nor an unknown project's run is a build of the person's: no record.
    assert!(matches!(
        send_check(&sock, "elsewhere"),
        HostBuildWireResponse::Refused { .. }
    ));
    assert_eq!(read_last_build(tmp.path()), None);
}

#[test]
fn a_second_build_at_the_same_time_waits_its_turn() {
    let tmp = TempDir::new().unwrap();
    let project_dir = tmp.path().join("demo");
    fs::create_dir_all(&project_dir).unwrap();

    let spec = make_test_spec(tmp.path(), &project_dir);
    let sock = tmp.path().join("host-build.sock");
    let barrier = Arc::new(Barrier::new(2));
    let runner = Arc::new(PolicyAndRedactRunner {
        spec: spec.clone(),
        barrier: Some(Arc::clone(&barrier)),
    });
    let _live = spawn_listener(&sock, spec, runner, None);

    let sock_first = sock.clone();
    let first = thread::spawn(move || send_check(&sock_first, "demo"));
    // The first request has entered runner.run() and holds the turn.
    barrier.wait();
    let sock_second = sock.clone();
    let second = thread::spawn(move || send_check(&sock_second, "demo"));
    thread::sleep(std::time::Duration::from_millis(200));
    assert!(!second.is_finished(), "the second waits instead of failing");

    // The first ends; the second takes its turn and runs too.
    barrier.wait();
    barrier.wait();
    barrier.wait();
    for build in [first, second] {
        assert!(matches!(
            build.join().unwrap(),
            HostBuildWireResponse::Completed { exit_code: 0, .. }
        ));
    }
}

#[test]
fn a_mode_changed_while_running_stops_the_bridge_until_it_is_changed_back() {
    let tmp = TempDir::new().unwrap();
    let project_dir = tmp.path().join("demo");
    fs::create_dir_all(&project_dir).unwrap();
    let spec = make_test_spec(tmp.path(), &project_dir);
    let booted = spec.effective_mode();
    let sock = tmp.path().join("host-build.sock");
    let runner = Arc::new(PolicyAndRedactRunner {
        spec: spec.clone(),
        barrier: None,
    });
    let live = spawn_listener(&sock, spec, runner, None);

    super::set_mode(&live, anclav_domain::HostBuildMode::Off);
    assert_eq!(
        lookup(&sock, "cargo"),
        HostBuildWireResponse::Lookup { found: false }
    );
    assert!(matches!(
        send_check(&sock, "demo"),
        HostBuildWireResponse::Refused { reason } if reason.contains("restart the machine")
    ));

    super::set_mode(&live, booted);
    assert_eq!(
        lookup(&sock, "cargo"),
        HostBuildWireResponse::Lookup { found: true }
    );
    assert!(matches!(
        send_check(&sock, "demo"),
        HostBuildWireResponse::Completed { exit_code: 0, .. }
    ));
}

#[test]
fn live_project_detach_and_attach_updates_allowlist_immediately() {
    let tmp = TempDir::new().unwrap();
    let demo_dir = tmp.path().join("demo");
    let extra_dir = tmp.path().join("extra");
    fs::create_dir_all(&demo_dir).unwrap();
    fs::create_dir_all(&extra_dir).unwrap();

    let spec = make_test_spec(tmp.path(), &demo_dir);
    let sock = tmp.path().join("host-build.sock");
    let runner = Arc::new(PolicyAndRedactRunner {
        spec: spec.clone(),
        barrier: None,
    });
    let live = spawn_listener(&sock, spec, runner, None);

    // Initially `demo` is allowed and `extra` is unknown.
    assert!(matches!(
        send_check(&sock, "demo"),
        HostBuildWireResponse::Completed { exit_code: 0, .. }
    ));
    assert_eq!(
        send_check(&sock, "extra"),
        HostBuildWireResponse::Refused {
            reason: "unknown project".into()
        }
    );

    // Live control update: detach `demo` and attach `extra`.
    replace_projects(&live.projects, &[make_project_spec("extra", extra_dir)]);

    // Detached project is refused immediately; newly attached project runs without VM restart.
    assert_eq!(
        send_check(&sock, "demo"),
        HostBuildWireResponse::Refused {
            reason: "unknown project".into()
        }
    );
    assert!(matches!(
        send_check(&sock, "extra"),
        HostBuildWireResponse::Completed { exit_code: 0, .. }
    ));
}

#[test]
fn an_older_agents_build_is_told_to_update_the_image_and_shown_in_the_settings() {
    use std::os::unix::net::UnixStream;

    use anclav_guest_protocol::host_build::{
        MAX_REQUEST_BYTES, MAX_RESPONSE_BYTES, OLDER_IMAGE_REASON, read_frame, write_frame,
    };

    let tmp = TempDir::new().unwrap();
    let project_dir = tmp.path().join("demo");
    fs::create_dir_all(&project_dir).unwrap();
    let spec = make_test_spec(tmp.path(), &project_dir);
    let sock = tmp.path().join("host-build.sock");
    let runner = Arc::new(PolicyAndRedactRunner {
        spec: spec.clone(),
        barrier: None,
    });
    let _live = spawn_listener(&sock, spec, runner, None);
    // The request of guest agents before the missing-command bridge: no `type`, a fixed `tool`.
    let older = |project: &str| {
        let mut stream = UnixStream::connect(&sock).unwrap();
        let req = serde_json::json!({ "project": project, "tool": "xcodebuild", "args": ["-scheme", "App"] });
        write_frame(&mut stream, &req, MAX_REQUEST_BYTES).unwrap();
        read_frame::<HostBuildWireResponse>(&mut stream, MAX_RESPONSE_BYTES).unwrap()
    };
    let told = HostBuildWireResponse::Refused {
        reason: OLDER_IMAGE_REASON.into(),
    };

    assert_eq!(older("elsewhere"), told);
    assert_eq!(
        read_last_build(tmp.path()),
        None,
        "an unknown project leaves no record"
    );

    assert_eq!(older("demo"), told);
    let last = read_last_build(tmp.path()).unwrap();
    assert_eq!(
        (last.project.as_str(), last.result),
        ("demo", HostBuildResult::OlderImage)
    );
}
