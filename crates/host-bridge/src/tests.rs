#![allow(clippy::unwrap_used, clippy::panic, reason = "tests fail by panicking")]

use std::fs;
use std::sync::{Arc, Barrier};
use std::thread;
use std::time::Duration;

use anclav_domain::{AllowedBy, Answer, Grant, HostBuildMode, Isolation, ToolAskKind, ToolRunResult};
use anclav_guest_protocol::host_build::HostBuildWireResponse;
use anclav_vmm_protocol::host_build::{HostBuildResult, read_last_build};
use tempfile::TempDir;

use super::fixtures::*;
use crate::{SyncFlush, replace_projects};

#[test]
fn listener_refuses_unknown_project_and_disabled_tool_and_records_allowed_run() {
    let tmp = TempDir::new().unwrap();
    let project_dir = tmp.path().join(format!("Users/{SECRET_USER}/src/demo"));
    fs::create_dir_all(&project_dir).unwrap();

    let spec = make_test_spec(tmp.path(), &project_dir);
    write_tool_grant(&spec.permissions_path, "mac-dev", CARGO_TOOL_ID, Grant::Always);
    let sock = tmp.path().join("host-build.sock");
    let observer = Arc::new(RecordingObserver::default());
    let runner = Arc::new(PolicyAndRedactRunner {
        spec: spec.clone(),
        barrier: None,
    });
    let flushed = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let flushed_log = Arc::clone(&flushed);
    let sync_hook: SyncFlush = Arc::new(move |project, _| {
        flushed_log.lock().unwrap().push(project.to_owned());
        true
    });
    let live = spawn_listener_with(
        &sock,
        spec.clone(),
        runner,
        Some(sync_hook),
        Some(Arc::clone(&observer)),
        Isolation::Caged,
        Duration::from_secs(5),
    );
    assert_eq!(live.tool_names(), ["cargo"]);

    // 1. Unknown project is strictly refused (guest cannot pass a host path).
    let resp = send_check(&sock, &project_dir.to_string_lossy());
    assert_eq!(
        resp,
        HostBuildWireResponse::Refused {
            reason: "unknown project: available synced projects: demo".into()
        }
    );
    assert_no_host_leak(&resp, &spec.host_home, &project_dir);

    // 2. A tool not enabled for this profile is refused without revealing host tools.
    let resp = send_request(&sock, &run_request("demo", "sh", &["-c", "id"]));
    assert_eq!(
        resp,
        HostBuildWireResponse::Refused {
            reason: "this tool is not enabled for this profile".into()
        }
    );
    assert_eq!(
        read_last_build(tmp.path()).unwrap().result,
        HostBuildResult::Refused
    );

    // 3. Enabled tool with Always grant and no build scripts runs immediately, flushes sync,
    // redacts output, and records a ToolRun with AllowedBy::Always.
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
    assert!(flushed.lock().unwrap().iter().any(|p| p == "demo"));
    assert_eq!(
        read_last_build(tmp.path()).unwrap().result,
        HostBuildResult::Succeeded
    );
    assert!(observer.runs_seq() > 0);
    let runs = live.drain_runs();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].tool_name, "cargo");
    assert_eq!(runs[0].project, "demo");
    assert_eq!(runs[0].duration_ms, Some(42));
    assert_eq!(runs[0].result, ToolRunResult::Succeeded);
    assert_eq!(runs[0].allowed_by, Some(AllowedBy::Always));
    assert!(live.drain_runs().is_empty());
}

#[test]
fn changed_scripts_force_reask_even_under_always_grant() {
    let tmp = TempDir::new().unwrap();
    let project_dir = tmp.path().join("demo");
    fs::create_dir_all(&project_dir).unwrap();
    fs::write(project_dir.join("Cargo.toml"), "[package]\nname = \"demo\"\n").unwrap();
    fs::write(project_dir.join("build.rs"), "fn main() {}\n").unwrap();

    let spec = make_test_spec(tmp.path(), &project_dir);
    write_tool_grant(&spec.permissions_path, "mac-dev", CARGO_TOOL_ID, Grant::Always);
    write_trust_approval(&spec.trust_store_path, "mac-dev", "demo", &"0".repeat(64));

    let sock = tmp.path().join("host-build.sock");
    let observer = Arc::new(RecordingObserver::default());
    let runner = Arc::new(PolicyAndRedactRunner {
        spec: spec.clone(),
        barrier: None,
    });
    let live = spawn_listener_with(
        &sock,
        spec,
        runner,
        None,
        Some(Arc::clone(&observer)),
        Isolation::Caged,
        Duration::from_secs(5),
    );

    // 1. Mismatched baseline forces an ask listing changed scripts; Deny rejects and logs Denied.
    let s1 = sock.clone();
    let denied_call = thread::spawn(move || send_check(&s1, "demo"));
    let ask = wait_for_ask(&live);
    assert_eq!(ask.kind, ToolAskKind::Run);
    assert_eq!(ask.sandboxed, Some(true));
    assert_eq!(ask.longest, Some(Grant::Always));
    let changed = ask.changed_scripts.as_ref().unwrap();
    assert!(changed.contains(&"Cargo.toml".to_owned()));
    assert!(changed.contains(&"build.rs".to_owned()));
    assert_eq!(ask.scripts_digest.as_deref().map(str::len), Some(64));
    assert!(observer.asks_seq() > 0);
    assert!(live.answer_ask(&ask.id, Answer::Deny));
    assert!(matches!(
        denied_call.join().unwrap(),
        HostBuildWireResponse::Denied { .. }
    ));
    let runs = live.drain_runs();
    assert_eq!(runs.len(), 1);
    assert_eq!(
        (runs[0].result, runs[0].allowed_by),
        (ToolRunResult::Denied, None)
    );

    // 2. Answering Always approves and remembers the snapshot digest for this session.
    let s2 = sock.clone();
    let allow_call = thread::spawn(move || send_check(&s2, "demo"));
    let ask = wait_for_ask(&live);
    assert!(live.answer_ask(&ask.id, Answer::Always));
    assert!(matches!(
        allow_call.join().unwrap(),
        HostBuildWireResponse::Completed { exit_code: 0, .. }
    ));

    // 3. Unchanged scripts now auto-allow without asking; editing build.rs forces re-ask again.
    assert!(matches!(
        send_check(&sock, "demo"),
        HostBuildWireResponse::Completed { exit_code: 0, .. }
    ));
    fs::write(
        project_dir.join("build.rs"),
        "fn main() { println!(\"changed\"); }\n",
    )
    .unwrap();
    let s3 = sock.clone();
    let reask_call = thread::spawn(move || send_check(&s3, "demo"));
    let ask = wait_for_ask(&live);
    assert_eq!(ask.changed_scripts.as_deref(), Some(&["build.rs".to_owned()][..]));
    assert!(live.answer_ask(&ask.id, Answer::Once));
    assert!(matches!(
        reask_call.join().unwrap(),
        HostBuildWireResponse::Completed { exit_code: 0, .. }
    ));
}

#[test]
fn ask_session_grant_revocation_and_timeout_denial() {
    let tmp = TempDir::new().unwrap();
    let project_dir = tmp.path().join("demo");
    fs::create_dir_all(&project_dir).unwrap();

    let spec = make_test_spec(tmp.path(), &project_dir);
    let sock = tmp.path().join("host-build.sock");
    let observer = Arc::new(RecordingObserver::default());
    let runner = Arc::new(PolicyAndRedactRunner {
        spec: spec.clone(),
        barrier: None,
    });
    let live = spawn_listener_with(
        &sock,
        spec,
        runner,
        None,
        Some(Arc::clone(&observer)),
        Isolation::Caged,
        Duration::from_millis(200),
    );

    // 1. Unanswered ask times out cleanly, clears open asks, bumps seq, and records Denied.
    let resp = send_check(&sock, "demo");
    assert!(matches!(resp, HostBuildWireResponse::Denied { .. }));
    assert!(live.asks().is_empty());
    assert!(observer.asks_seq() >= 2);
    let runs = live.drain_runs();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].result, ToolRunResult::Denied);

    // 2. Answering Session grants for this session until explicitly revoked via ToolGrant::Ask.
    let sock2 = sock.clone();
    let call = thread::spawn(move || send_check(&sock2, "demo"));
    let ask = wait_for_ask(&live);
    assert!(live.answer_ask(&ask.id, Answer::Session));
    assert!(matches!(
        call.join().unwrap(),
        HostBuildWireResponse::Completed { exit_code: 0, .. }
    ));
    assert!(matches!(
        send_check(&sock, "demo"),
        HostBuildWireResponse::Completed { exit_code: 0, .. }
    ));
    let runs = live.drain_runs();
    assert_eq!(runs.last().unwrap().allowed_by, Some(AllowedBy::Session));

    live.set_grant(CARGO_TOOL_ID, Grant::Ask);
    assert!(matches!(
        send_check(&sock, "demo"),
        HostBuildWireResponse::Denied { .. }
    ));
}

#[test]
fn set_grant_session_allows_when_disk_persists_ask_and_revokes_on_delete_or_disable() {
    let tmp = TempDir::new().unwrap();
    let project_dir = tmp.path().join("demo");
    fs::create_dir_all(&project_dir).unwrap();

    let spec = make_test_spec(tmp.path(), &project_dir);
    write_tool_grant(&spec.permissions_path, "mac-dev", CARGO_TOOL_ID, Grant::Ask);
    let sock = tmp.path().join("host-build-set-session.sock");
    let runner = Arc::new(PolicyAndRedactRunner {
        spec: spec.clone(),
        barrier: None,
    });
    let live = spawn_listener_with(
        &sock,
        spec.clone(),
        runner,
        None,
        None,
        Isolation::Caged,
        Duration::from_millis(200),
    );

    // Desktop Settings persists Grant::Ask on disk and sends Live::set_grant(Session).
    live.set_grant(CARGO_TOOL_ID, Grant::Session);
    assert!(matches!(
        send_check(&sock, "demo"),
        HostBuildWireResponse::Completed { exit_code: 0, .. }
    ));
    assert_eq!(live.drain_runs().last().unwrap().allowed_by, Some(AllowedBy::Session));

    // Subsequent external deletion of permissions.json revokes the latched session grant.
    fs::remove_file(&spec.permissions_path).unwrap();
    assert!(matches!(
        send_check(&sock, "demo"),
        HostBuildWireResponse::Denied { .. }
    ));

    // Re-enabling on disk + set_grant(Session) works, then disabling on disk refuses.
    write_tool_grant(&spec.permissions_path, "mac-dev", CARGO_TOOL_ID, Grant::Ask);
    live.set_grant(CARGO_TOOL_ID, Grant::Session);
    assert!(matches!(
        send_check(&sock, "demo"),
        HostBuildWireResponse::Completed { exit_code: 0, .. }
    ));
    let mut disabled = anclav_domain::PermissionsState::default();
    disabled.set(
        &anclav_domain::profile_subject(&spec.profile_id),
        &anclav_domain::tool_capability(CARGO_TOOL_ID),
        anclav_domain::Permission {
            enabled: false,
            grant: Grant::Ask,
        },
    );
    fs::write(&spec.permissions_path, serde_json::to_vec(&disabled).unwrap()).unwrap();
    assert!(matches!(
        send_check(&sock, "demo"),
        HostBuildWireResponse::Refused { .. }
    ));
}

#[test]
fn concurrent_turns_mode_changes_project_updates_and_older_image() {
    use std::os::unix::net::UnixStream;

    use anclav_guest_protocol::host_build::{
        MAX_REQUEST_BYTES, MAX_RESPONSE_BYTES, OLDER_IMAGE_REASON, read_frame, write_frame,
    };

    let tmp = TempDir::new().unwrap();
    let demo_dir = tmp.path().join("demo");
    let extra_dir = tmp.path().join("extra");
    fs::create_dir_all(&demo_dir).unwrap();
    fs::create_dir_all(&extra_dir).unwrap();

    let spec = make_test_spec(tmp.path(), &demo_dir);
    write_tool_grant(&spec.permissions_path, "mac-dev", CARGO_TOOL_ID, Grant::Always);
    let booted = spec.effective_mode();
    let sock = tmp.path().join("host-build.sock");
    let barrier = Arc::new(Barrier::new(2));
    let runner = Arc::new(PolicyAndRedactRunner {
        spec: spec.clone(),
        barrier: Some(Arc::clone(&barrier)),
    });
    let live = spawn_listener(&sock, spec.clone(), runner, None);

    // Concurrent second run waits its turn.
    let s1 = sock.clone();
    let first = thread::spawn(move || send_check(&s1, "demo"));
    barrier.wait();
    let s2 = sock.clone();
    let second = thread::spawn(move || send_check(&s2, "demo"));
    thread::sleep(Duration::from_millis(120));
    assert!(!second.is_finished());
    barrier.wait();
    barrier.wait();
    barrier.wait();
    for build in [first, second] {
        assert!(matches!(
            build.join().unwrap(),
            HostBuildWireResponse::Completed { exit_code: 0, .. }
        ));
    }

    // Mode change stops bridge until changed back; live project replace takes effect immediately.
    let sock2 = tmp.path().join("host-build-2.sock");
    let runner2 = Arc::new(PolicyAndRedactRunner {
        spec: spec.clone(),
        barrier: None,
    });
    let live2 = spawn_listener(&sock2, spec, runner2, None);
    live2.set_mode(HostBuildMode::Off);
    assert!(matches!(
        send_check(&sock2, "demo"),
        HostBuildWireResponse::Refused { reason } if reason.contains("restart the machine")
    ));
    live2.set_mode(booted);
    replace_projects(&live2.projects, &[make_project_spec("extra", extra_dir)]);
    assert_eq!(
        send_check(&sock2, "demo"),
        HostBuildWireResponse::Refused {
            reason: "unknown project: available synced projects: extra".into()
        }
    );
    assert!(matches!(
        send_check(&sock2, "extra"),
        HostBuildWireResponse::Completed { exit_code: 0, .. }
    ));

    // Older guest agent wire format is refused with OLDER_IMAGE_REASON and recorded.
    let mut stream = UnixStream::connect(&sock2).unwrap();
    let req = serde_json::json!({ "project": "extra", "tool": "xcodebuild", "args": [] });
    write_frame(&mut stream, &req, MAX_REQUEST_BYTES).unwrap();
    assert_eq!(
        read_frame::<HostBuildWireResponse>(&mut stream, MAX_RESPONSE_BYTES).unwrap(),
        HostBuildWireResponse::Refused {
            reason: OLDER_IMAGE_REASON.into()
        }
    );
    assert_eq!(
        read_last_build(tmp.path()).unwrap().result,
        HostBuildResult::OlderImage
    );
    let _ = live;
}
