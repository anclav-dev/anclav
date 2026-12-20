//! Tests for race/cancellation hardening across pending permission asks (T5-03, T5-04).

#![allow(clippy::unwrap_used, clippy::panic, reason = "tests fail by panicking")]

use std::collections::BTreeMap;
use std::fs;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use anclav_domain::{Answer, Grant, HostBuildMode, Isolation, Permission, PermissionsState, ToolRunResult};
use anclav_guest_protocol::host_build::HostBuildWireResponse;
use anclav_host_build::{BuildOutcome, BuildRequest, BuildRunner, HostBuildError};
use tempfile::TempDir;

use super::fixtures::*;
use crate::replace_projects;

struct CountingRunner(Arc<AtomicUsize>);

impl BuildRunner for CountingRunner {
    fn run(&self, _req: &BuildRequest) -> Result<BuildOutcome, HostBuildError> {
        self.0.fetch_add(1, Ordering::AcqRel);
        Ok(BuildOutcome {
            exit_code: 0,
            timed_out: false,
            redacted_stdout: String::new(),
            redacted_stderr: String::new(),
            duration_ms: 1,
            stdout_truncated: false,
            stderr_truncated: false,
            landlock: None,
        })
    }
}

#[test]
fn disabling_tool_or_detaching_project_during_ask_refuses_execution() {
    let tmp = TempDir::new().unwrap();
    let project_dir = tmp.path().join("demo");
    fs::create_dir_all(&project_dir).unwrap();

    let spec = make_test_spec(tmp.path(), &project_dir);
    let sock = tmp.path().join("host-build.sock");
    let runs = Arc::new(AtomicUsize::new(0));
    let observer = Arc::new(RecordingObserver::default());
    let live = spawn_listener_with(
        &sock,
        spec.clone(),
        Arc::new(CountingRunner(Arc::clone(&runs))),
        None,
        Some(Arc::clone(&observer)),
        Isolation::Caged,
        Duration::from_secs(5),
    );

    // 1. Disabling the tool while its Run ask is open drops the ask immediately and refuses.
    let s1 = sock.clone();
    let call1 = thread::spawn(move || send_check(&s1, "demo"));
    let _ask1 = wait_for_ask(&live);
    let seq_before = observer.asks_seq();
    let t0 = Instant::now();
    let _ = live.set_tools(vec![], vec![]);
    let resp1 = call1.join().unwrap();
    assert!(t0.elapsed() < Duration::from_secs(1), "must wake promptly");
    assert!(matches!(resp1, HostBuildWireResponse::Refused { .. }));
    assert!(live.asks().is_empty());
    assert!(observer.asks_seq() > seq_before);
    assert_eq!(runs.load(Ordering::Acquire), 0);

    // Re-enable the tool so we can test detaching the project during an open ask.
    let _ = live.set_tools(spec.enabled_tools.clone(), vec![]);

    // 2. Detaching the project while its Run ask is open refuses even after Allow once.
    let s2 = sock.clone();
    let call2 = thread::spawn(move || send_check(&s2, "demo"));
    let ask2 = wait_for_ask(&live);
    replace_projects(&live.projects, &[]);
    assert!(live.answer_ask(&ask2.id, Answer::Once));
    let resp2 = call2.join().unwrap();
    assert_eq!(
        resp2,
        HostBuildWireResponse::Refused {
            reason: "unknown project: no synced project folders are connected; ask the user to attach a project folder in Projects first".into()
        }
    );
    assert_eq!(runs.load(Ordering::Acquire), 0);

    // 3. Re-attaching via Live::set_projects restores project access immediately.
    live.set_projects(BTreeMap::from([("demo".into(), project_dir)]));
    let s3 = sock.clone();
    let call3 = thread::spawn(move || send_check(&s3, "demo"));
    let ask3 = wait_for_ask(&live);
    assert!(live.answer_ask(&ask3.id, Answer::Once));
    assert!(matches!(
        call3.join().unwrap(),
        HostBuildWireResponse::Completed { exit_code: 0, .. }
    ));
    assert_eq!(runs.load(Ordering::Acquire), 1);
}

#[test]
fn live_stop_unblocks_pending_ask_immediately_and_records_stopped() {
    let tmp = TempDir::new().unwrap();
    let project_dir = tmp.path().join("demo");
    fs::create_dir_all(&project_dir).unwrap();

    let spec = make_test_spec(tmp.path(), &project_dir);
    let sock = tmp.path().join("host-build.sock");
    let observer = Arc::new(RecordingObserver::default());
    let live = spawn_listener_with(
        &sock,
        spec.clone(),
        Arc::new(PolicyAndRedactRunner { spec, barrier: None }),
        None,
        Some(Arc::clone(&observer)),
        Isolation::Caged,
        Duration::from_secs(30),
    );

    let s = sock.clone();
    let call = thread::spawn(move || send_check(&s, "demo"));
    let _ask = wait_for_ask(&live);
    let seq_before = observer.asks_seq();

    let t0 = Instant::now();
    live.stop();
    let resp = call.join().unwrap();
    assert!(t0.elapsed() < Duration::from_secs(1), "stop must unblock at once");
    assert!(matches!(
        resp,
        HostBuildWireResponse::Refused { reason } if reason.contains("restart the machine")
    ));
    assert!(live.asks().is_empty());
    assert!(observer.asks_seq() > seq_before);
    let recorded = live.drain_runs();
    assert_eq!(recorded.len(), 1);
    assert_eq!(recorded[0].result, ToolRunResult::Stopped);
}

#[test]
fn mode_toggle_drains_enable_ask_without_poisoning_denied_enables() {
    let tmp = TempDir::new().unwrap();
    let project_dir = tmp.path().join("demo");
    fs::create_dir_all(&project_dir).unwrap();

    let spec = make_test_spec(tmp.path(), &project_dir);
    let booted = spec.effective_mode();
    let sock = tmp.path().join("host-build.sock");
    let live = spawn_listener_with(
        &sock,
        spec.clone(),
        Arc::new(PolicyAndRedactRunner { spec, barrier: None }),
        None,
        None,
        Isolation::Caged,
        Duration::from_secs(30),
    );

    let s1 = sock.clone();
    let call1 = thread::spawn(move || send_enable(&s1, "blender"));
    let _ask = wait_for_ask(&live);

    let t0 = Instant::now();
    live.set_mode(HostBuildMode::Off);
    let resp1 = call1.join().unwrap();
    assert!(t0.elapsed() < Duration::from_secs(1));
    assert!(matches!(
        resp1,
        HostBuildWireResponse::EnableResult { enabled: false, .. }
    ));
    assert!(live.asks().is_empty());

    // Resuming the original mode must allow asking for "blender" again (not poisoned).
    live.set_mode(booted);
    let s2 = sock.clone();
    let call2 = thread::spawn(move || send_enable(&s2, "blender"));
    let ask2 = wait_for_ask(&live);
    assert_eq!(ask2.tool_name, "blender");
    assert!(live.answer_ask(&ask2.id, Answer::Always));
    assert_eq!(
        call2.join().unwrap(),
        HostBuildWireResponse::EnableResult {
            enabled: true,
            reason: None,
        }
    );
}

#[test]
fn disabled_tool_in_permissions_json_is_refused_even_with_always_grant() {
    let tmp = TempDir::new().unwrap();
    let project = tmp.path().join("demo");
    fs::create_dir_all(&project).unwrap();
    let spec = make_test_spec(tmp.path(), &project);
    let mut perms = PermissionsState::default();
    perms.set(
        &format!("profile:{}", spec.profile_id),
        &format!("tool:{}", spec.enabled_tools[0].id),
        Permission {
            enabled: false,
            grant: Grant::Always,
        },
    );
    fs::write(&spec.permissions_path, serde_json::to_vec(&perms).unwrap()).unwrap();
    let sock = tmp.path().join("host-build.sock");
    let runs = Arc::new(AtomicUsize::new(0));
    let _live = spawn_listener_with(
        &sock,
        spec,
        Arc::new(CountingRunner(Arc::clone(&runs))),
        None,
        None,
        Isolation::Caged,
        Duration::from_secs(30),
    );
    let resp = send_check(&sock, "demo");
    assert!(
        matches!(resp, HostBuildWireResponse::Refused { .. }),
        "disabled tool in permissions.json must fail closed: {resp:?}"
    );
    assert_eq!(runs.load(Ordering::Acquire), 0);
}

#[test]
fn unknown_project_refusal_is_neutral_and_actionable() {
    let tmp = TempDir::new().unwrap();
    let alpha = tmp.path().join("alpha");
    let beta = tmp.path().join("beta");
    fs::create_dir_all(&alpha).unwrap();
    fs::create_dir_all(&beta).unwrap();

    let mut spec = make_test_spec(tmp.path(), &alpha);
    spec.projects.clear();
    let sock = tmp.path().join("host-build-unknown.sock");
    let runs = Arc::new(AtomicUsize::new(0));
    let live = spawn_listener_with(
        &sock,
        spec.clone(),
        Arc::new(CountingRunner(Arc::clone(&runs))),
        None,
        None,
        Isolation::Caged,
        Duration::from_secs(5),
    );

    let HostBuildWireResponse::Refused { reason: empty_reason } = send_check(&sock, "probe") else {
        panic!("expected refusal when no projects are attached");
    };
    assert!(empty_reason.starts_with("unknown project:"));
    assert!(empty_reason.contains("no synced project folders"));
    assert!(!empty_reason.to_ascii_lowercase().contains("anclav"));

    live.set_projects(BTreeMap::from([
        ("beta".into(), beta.clone()),
        ("alpha".into(), alpha.clone()),
    ]));
    let HostBuildWireResponse::Refused { reason: list_reason } = send_check(&sock, "probe") else {
        panic!("expected refusal for unlisted project");
    };
    assert_eq!(
        list_reason,
        "unknown project: available synced projects: alpha, beta"
    );
    assert!(!list_reason.contains(&alpha.to_string_lossy().into_owned()));
    assert!(!list_reason.contains(&beta.to_string_lossy().into_owned()));
    assert!(!list_reason.to_ascii_lowercase().contains("anclav"));
    assert_eq!(runs.load(Ordering::Acquire), 0);
}

fn grant_session_via_ask(sock: &std::path::Path, live: &crate::Live) {
    let s = sock.to_path_buf();
    let call = thread::spawn(move || send_check(&s, "demo"));
    let ask = wait_for_ask(live);
    assert!(live.answer_ask(&ask.id, Answer::Session));
    assert!(matches!(
        call.join().unwrap(),
        HostBuildWireResponse::Completed { exit_code: 0, .. }
    ));
}

#[test]
fn corrupt_or_symlinked_permissions_json_with_in_session_fails_closed() {
    let tmp = TempDir::new().unwrap();
    let project = tmp.path().join("demo");
    fs::create_dir_all(&project).unwrap();
    let spec = make_test_spec(tmp.path(), &project);
    write_tool_grant(&spec.permissions_path, "mac-dev", CARGO_TOOL_ID, Grant::Ask);

    let sock = tmp.path().join("host-build-corrupt.sock");
    let runs = Arc::new(AtomicUsize::new(0));
    let live = spawn_listener_with(
        &sock,
        spec.clone(),
        Arc::new(CountingRunner(Arc::clone(&runs))),
        None,
        None,
        Isolation::Caged,
        Duration::from_millis(250),
    );

    // 1. Grant Answer::Session while permissions.json is valid (Grant::Ask); next run auto-allows.
    grant_session_via_ask(&sock, &live);
    assert!(matches!(
        send_check(&sock, "demo"),
        HostBuildWireResponse::Completed { exit_code: 0, .. }
    ));
    assert_eq!(runs.load(Ordering::Acquire), 2);

    // 2. Corrupting permissions.json while in_session is active must fail closed (Refused, 0 runs).
    fs::write(&spec.permissions_path, b"{corrupt json").unwrap();
    assert!(matches!(
        send_check(&sock, "demo"),
        HostBuildWireResponse::Refused { ref reason } if reason.contains("unreadable")
    ));
    assert_eq!(runs.load(Ordering::Acquire), 2);

    // 3. Restoring permissions.json to Grant::Ask must NOT resurrect the cleared session grant.
    write_tool_grant(&spec.permissions_path, "mac-dev", CARGO_TOOL_ID, Grant::Ask);
    assert!(matches!(
        send_check(&sock, "demo"),
        HostBuildWireResponse::Denied { .. }
    ));
    assert_eq!(runs.load(Ordering::Acquire), 2);

    // 4. Re-grant Session, then replace permissions.json with a symlink -> must fail closed.
    grant_session_via_ask(&sock, &live);
    assert_eq!(runs.load(Ordering::Acquire), 3);

    let real = tmp.path().join("real-perms.json");
    fs::copy(&spec.permissions_path, &real).unwrap();
    fs::remove_file(&spec.permissions_path).unwrap();
    std::os::unix::fs::symlink(&real, &spec.permissions_path).unwrap();
    assert!(matches!(
        send_check(&sock, "demo"),
        HostBuildWireResponse::Refused { ref reason } if reason.contains("unreadable")
    ));
    assert_eq!(runs.load(Ordering::Acquire), 3);
}

#[test]
fn external_disk_downgrade_or_disable_revokes_in_session_grant() {
    let tmp = TempDir::new().unwrap();
    let project = tmp.path().join("demo");
    fs::create_dir_all(&project).unwrap();
    let spec = make_test_spec(tmp.path(), &project);
    write_tool_grant(&spec.permissions_path, "mac-dev", CARGO_TOOL_ID, Grant::Session);

    let sock = tmp.path().join("host-build-downgrade.sock");
    let runs = Arc::new(AtomicUsize::new(0));
    let live = spawn_listener_with(
        &sock,
        spec.clone(),
        Arc::new(CountingRunner(Arc::clone(&runs))),
        None,
        None,
        Isolation::Caged,
        Duration::from_millis(250),
    );

    // Activate in-memory session grant while disk has Grant::Session.
    grant_session_via_ask(&sock, &live);
    assert_eq!(runs.load(Ordering::Acquire), 1);

    // External disk downgrade (Session -> Ask) without live.set_grant must revoke in_session.
    write_tool_grant(&spec.permissions_path, "mac-dev", CARGO_TOOL_ID, Grant::Ask);
    assert!(matches!(
        send_check(&sock, "demo"),
        HostBuildWireResponse::Denied { .. }
    ));
    assert_eq!(runs.load(Ordering::Acquire), 1);

    // Re-grant Session under Ask, then externally disable tool on disk -> refused.
    grant_session_via_ask(&sock, &live);
    let mut disabled = PermissionsState::default();
    disabled.set(
        &format!("profile:{}", spec.profile_id),
        &format!("tool:{CARGO_TOOL_ID}"),
        Permission {
            enabled: false,
            grant: Grant::Always,
        },
    );
    fs::write(&spec.permissions_path, serde_json::to_vec(&disabled).unwrap()).unwrap();
    assert!(matches!(
        send_check(&sock, "demo"),
        HostBuildWireResponse::Refused { .. }
    ));
    assert_eq!(runs.load(Ordering::Acquire), 2);
}
