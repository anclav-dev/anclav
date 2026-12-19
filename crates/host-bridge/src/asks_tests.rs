#![allow(clippy::unwrap_used, clippy::panic, reason = "tests fail by panicking")]

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use anclav_domain::{AllowedBy, Answer, Grant, Isolation, ToolAskKind};
use anclav_guest_protocol::host_build::HostBuildWireResponse;
use anclav_vmm_protocol::EnabledToolSpec;
use tempfile::TempDir;

use crate::asks::{MAX_DENIED_ENABLES, MAX_PENDING_ENABLE_ASKS};

use super::fixtures::*;

#[test]
fn no_cage_isolation_caps_grants_to_ask_every_time() {
    let tmp = TempDir::new().unwrap();
    let project_dir = tmp.path().join("demo");
    fs::create_dir_all(&project_dir).unwrap();

    let spec = make_test_spec(tmp.path(), &project_dir);
    write_tool_grant(&spec.permissions_path, "mac-dev", CARGO_TOOL_ID, Grant::Always);
    let sock = tmp.path().join("host-build.sock");
    let runner = Arc::new(PolicyAndRedactRunner {
        spec: spec.clone(),
        barrier: None,
    });
    let live = spawn_listener_with(
        &sock,
        spec,
        runner,
        None,
        None,
        Isolation::NoCage,
        Duration::from_secs(5),
    );

    let s = sock.clone();
    let call = thread::spawn(move || send_check(&s, "demo"));
    let ask = wait_for_ask(&live);
    assert_eq!(ask.sandboxed, Some(false));
    assert_eq!(ask.longest, None);
    // Even if Always is sent, NoCage downgrades it to Once (never session-cached).
    assert!(live.answer_ask(&ask.id, Answer::Always));
    assert!(matches!(
        call.join().unwrap(),
        HostBuildWireResponse::Completed { exit_code: 0, .. }
    ));
    let runs = live.drain_runs();
    assert_eq!(runs[0].allowed_by, Some(AllowedBy::Once));
}

#[test]
fn request_enable_suppresses_session_denials_rejects_session_answer_and_live_updates() {
    let tmp = TempDir::new().unwrap();
    let project_dir = tmp.path().join("demo");
    fs::create_dir_all(&project_dir).unwrap();

    let spec = make_test_spec(tmp.path(), &project_dir);
    let sock = tmp.path().join("host-build.sock");
    let runner = Arc::new(PolicyAndRedactRunner {
        spec: spec.clone(),
        barrier: None,
    });
    let live = spawn_listener(&sock, spec, runner, None);

    assert_eq!(
        send_enable(&sock, "cargo"),
        HostBuildWireResponse::EnableResult {
            enabled: true,
            reason: None,
        }
    );
    assert!(matches!(
        send_enable(&sock, "../bin/sh"),
        HostBuildWireResponse::EnableResult { enabled: false, .. }
    ));

    // Denied enable is remembered for the session and never re-asked.
    let s1 = sock.clone();
    let deny_call = thread::spawn(move || send_enable(&s1, "blender"));
    let ask = wait_for_ask(&live);
    assert_eq!(ask.kind, ToolAskKind::Enable);
    assert_eq!(ask.tool_name, "blender");
    assert_eq!(ask.scripts_digest, None);
    assert!(live.answer_ask(&ask.id, Answer::Deny));
    assert_eq!(
        deny_call.join().unwrap(),
        HostBuildWireResponse::EnableResult {
            enabled: false,
            reason: Some("denied".into()),
        }
    );
    assert_eq!(
        send_enable(&sock, "blender"),
        HostBuildWireResponse::EnableResult {
            enabled: false,
            reason: Some("denied".into()),
        }
    );
    assert!(live.asks().is_empty());

    // Answer::Session is NOT accepted for Enable asks (only Always | Once).
    let s_sess = sock.clone();
    let sess_call = thread::spawn(move || send_enable(&s_sess, "ffmpeg"));
    let ask = wait_for_ask(&live);
    assert!(live.answer_ask(&ask.id, Answer::Session));
    assert_eq!(
        sess_call.join().unwrap(),
        HostBuildWireResponse::EnableResult {
            enabled: false,
            reason: Some("denied".into()),
        }
    );

    // Approved enable returns enabled: true; live set_tools adds blender & clears denial.
    let s2 = sock.clone();
    let ok_call = thread::spawn(move || send_enable(&s2, "swift"));
    let ask = wait_for_ask(&live);
    assert!(live.answer_ask(&ask.id, Answer::Always));
    assert_eq!(
        ok_call.join().unwrap(),
        HostBuildWireResponse::EnableResult {
            enabled: true,
            reason: None,
        }
    );

    let (generation, names) = live.set_tools(
        vec![EnabledToolSpec {
            id: "media/blender".into(),
            name: "blender".into(),
            program_path: PathBuf::from("/usr/bin/blender"),
        }],
        vec![PathBuf::from("/opt/blender")],
    );
    assert_eq!(generation, 1);
    assert_eq!(names, ["blender"]);
    assert_eq!(live.tool_names(), ["blender"]);
    assert_eq!(
        send_enable(&sock, "blender"),
        HostBuildWireResponse::EnableResult {
            enabled: true,
            reason: None,
        }
    );
}

#[test]
fn ask_ids_are_disjoint_across_profiles() {
    let tmp = TempDir::new().unwrap();
    let project_dir = tmp.path().join("demo");
    fs::create_dir_all(&project_dir).unwrap();

    let mut spec_a = make_test_spec(tmp.path(), &project_dir);
    spec_a.profile_id = "profile-alpha".into();
    let mut spec_b = spec_a.clone();
    spec_b.profile_id = "profile-beta".into();

    let sock_a = tmp.path().join("hb-a.sock");
    let sock_b = tmp.path().join("hb-b.sock");
    let live_a = spawn_listener(
        &sock_a,
        spec_a.clone(),
        Arc::new(PolicyAndRedactRunner {
            spec: spec_a,
            barrier: None,
        }),
        None,
    );
    let live_b = spawn_listener(
        &sock_b,
        spec_b.clone(),
        Arc::new(PolicyAndRedactRunner {
            spec: spec_b,
            barrier: None,
        }),
        None,
    );

    let ca = thread::spawn(move || send_check(&sock_a, "demo"));
    let cb = thread::spawn(move || send_check(&sock_b, "demo"));
    let ask_a = wait_for_ask(&live_a);
    let ask_b = wait_for_ask(&live_b);
    assert_ne!(ask_a.id, ask_b.id);
    assert!(ask_a.id.starts_with("profile-alpha:"));
    assert!(ask_b.id.starts_with("profile-beta:"));
    assert!(live_a.answer_ask(&ask_a.id, Answer::Deny));
    assert!(live_b.answer_ask(&ask_b.id, Answer::Deny));
    let _ = ca.join().unwrap();
    let _ = cb.join().unwrap();
}

#[test]
fn duplicate_and_flooded_enable_asks_fail_closed_while_run_stays_available() {
    let tmp = TempDir::new().unwrap();
    let project_dir = tmp.path().join("demo");
    fs::create_dir_all(&project_dir).unwrap();

    let spec = make_test_spec(tmp.path(), &project_dir);
    write_tool_grant(&spec.permissions_path, "mac-dev", CARGO_TOOL_ID, Grant::Always);
    let sock = tmp.path().join("host-build.sock");
    let runner = Arc::new(PolicyAndRedactRunner {
        spec: spec.clone(),
        barrier: None,
    });
    let live = spawn_listener(&sock, spec, runner, None);

    // 1. Open first enable ask for "blender", then verify duplicate "blender" fails closed at once.
    let s1 = sock.clone();
    let e1 = thread::spawn(move || send_enable(&s1, "blender"));
    let ask1 = wait_for_ask(&live);
    assert!(matches!(
        send_enable(&sock, "blender"),
        HostBuildWireResponse::EnableResult { enabled: false, .. }
    ));
    assert_eq!(live.asks().len(), 1);

    // 2. Fill remaining pending enable slots (MAX_PENDING_ENABLE_ASKS = 2).
    assert_eq!(MAX_PENDING_ENABLE_ASKS, 2);
    let s2 = sock.clone();
    let e2 = thread::spawn(move || send_enable(&s2, "ffmpeg"));
    for _ in 0..200 {
        if live.asks().len() == 2 {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(live.asks().len(), 2);

    // 3. A 3rd distinct RequestEnable fails closed immediately, while Run still succeeds!
    assert!(matches!(
        send_enable(&sock, "godot"),
        HostBuildWireResponse::EnableResult { enabled: false, .. }
    ));
    assert!(matches!(
        send_check(&sock, "demo"),
        HostBuildWireResponse::Completed { exit_code: 0, .. }
    ));

    let ask2 = live.asks().into_iter().find(|a| a.id != ask1.id).unwrap();
    assert!(live.answer_ask(&ask1.id, Answer::Deny));
    assert!(live.answer_ask(&ask2.id, Answer::Deny));
    let _ = e1.join().unwrap();
    let _ = e2.join().unwrap();

    // 4. Saturation did NOT poison denied_enables for "godot": now it can be asked and approved.
    let s3 = sock.clone();
    let e3 = thread::spawn(move || send_enable(&s3, "godot"));
    let ask3 = wait_for_ask(&live);
    assert_eq!(ask3.tool_name, "godot");
    assert!(live.answer_ask(&ask3.id, Answer::Always));
    assert_eq!(
        e3.join().unwrap(),
        HostBuildWireResponse::EnableResult {
            enabled: true,
            reason: None,
        }
    );
}

#[test]
fn denied_enables_session_cap_fails_closed_without_enqueuing() {
    let tmp = TempDir::new().unwrap();
    let project_dir = tmp.path().join("demo");
    fs::create_dir_all(&project_dir).unwrap();

    let spec = make_test_spec(tmp.path(), &project_dir);
    let sock = tmp.path().join("host-build.sock");
    let runner = Arc::new(PolicyAndRedactRunner {
        spec: spec.clone(),
        barrier: None,
    });
    let live = spawn_listener(&sock, spec, runner, None);

    for i in 0..MAX_DENIED_ENABLES {
        live.mark_enable_denied(&format!("tool-{i}"));
    }
    assert_eq!(
        send_enable(&sock, "one-more-tool"),
        HostBuildWireResponse::EnableResult {
            enabled: false,
            reason: Some("denied".into()),
        }
    );
    assert!(live.asks().is_empty());
}
