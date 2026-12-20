use anclav_app::BrowserService;
use anclav_domain::{BrowserChange, ProfileId};
use anclav_vmm_protocol::{CONTROL_VERSION, LOCK_FILE, PID_FILE, STATUS_FILE, lock};
use rand::SeedableRng;
use rand::rngs::StdRng;
use serde_json::json;

use super::{CtlCmd, require_running, run, status_json};
use crate::ctx::Ctx;

/// Creates a test profile with agent browser control enabled and writes a live
/// running VM status file with the given `limited` and `dialog` flags.
fn setup_running_browser(limited: bool, dialog: bool) -> (tempfile::TempDir, Ctx, ProfileId, lock::FileLock) {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    let mut rng = StdRng::seed_from_u64(51);
    let profile = ctx.profile_service().create("CtlTest", &mut rng).unwrap();
    let svc = BrowserService::new(&ctx.profiles, &ctx.runtime, &ctx.images);
    svc.change(&profile.id, BrowserChange::AgentControl(true), &mut rng)
        .unwrap();

    let run_dir = ctx.layout.run(&profile.id);
    std::fs::create_dir_all(&run_dir).unwrap();
    let held = lock::lock_for_life(&run_dir.join(LOCK_FILE)).unwrap().unwrap();
    let pid = std::process::id();
    std::fs::write(run_dir.join(PID_FILE), pid.to_string()).unwrap();
    let status = json!({
        "version": CONTROL_VERSION,
        "phase": "ready",
        "pid": pid,
        "phase_at_ms": 0,
        "applied_revision": null,
        "error": null,
        "browser": {
            "state": "running",
            "opened": 0,
            "run": 1,
            "limited": limited,
            "dialog": dialog,
        }
    });
    anclav_vmm_protocol::write_json_atomic(&run_dir.join(STATUS_FILE), &status).unwrap();
    (dir, ctx, profile.id, held)
}

#[test]
fn status_json_reports_limited_and_dialog_flags() {
    let (_dir, ctx, id, _lock) = setup_running_browser(true, true);
    let payload = status_json(&ctx, &id).unwrap();
    assert_eq!(payload["running"], json!(true));
    assert_eq!(payload["browser_running"], json!(true));
    assert_eq!(payload["limited"], json!(true));
    assert_eq!(payload["dialog"], json!(true));
    assert_eq!(payload["agent_control"], json!(true));

    let (_dir2, ctx2, id2, _lock2) = setup_running_browser(false, false);
    let payload2 = status_json(&ctx2, &id2).unwrap();
    assert_eq!(payload2["limited"], json!(false));
    assert_eq!(payload2["dialog"], json!(false));
}

#[test]
fn unlimited_browser_is_rejected_for_screenshot_and_all_input_actions() {
    let (dir, ctx, id, _lock) = setup_running_browser(false, false);
    let id_str = id.as_str().to_owned();
    let cmds = [
        CtlCmd::Screenshot {
            id: id_str.clone(),
            out: dir.path().join("shot.png"),
            max_width: 1280,
            format: "png".into(),
            quality: 85,
        },
        CtlCmd::Move {
            id: id_str.clone(),
            x: 10,
            y: 20,
            steps: 2,
        },
        CtlCmd::Click {
            id: id_str.clone(),
            x: 10,
            y: 20,
            button: "left".into(),
            count: 1,
            modifier: Vec::new(),
            steps: 2,
        },
        CtlCmd::Scroll {
            id: id_str.clone(),
            x: 10,
            y: 20,
            dx: 0,
            dy: 3,
        },
        CtlCmd::Type {
            id: id_str.clone(),
            text: "hello".into(),
            via_clipboard: None,
            delay_ms: 12,
        },
        CtlCmd::Key {
            id: id_str.clone(),
            key: "Enter".into(),
        },
        CtlCmd::ClipboardSet {
            id: id_str,
            text: "hello".into(),
        },
    ];
    for cmd in cmds {
        let err = run(&ctx, cmd).unwrap_err().to_string();
        assert!(
            err.contains("runs without the limits"),
            "expected ADR 0031 limited guard error, got: {err}"
        );
    }
}

#[test]
fn open_dialog_rejects_all_input_actions_while_screenshot_guard_allows() {
    let (_dir, ctx, id, _lock) = setup_running_browser(true, true);
    let id_str = id.as_str().to_owned();

    // Screenshot uses require_running (limited=true, dialog allowed).
    let info = require_running(&ctx, &id).unwrap();
    assert!(info.limited() && info.dialog());

    let input_cmds = [
        CtlCmd::Move {
            id: id_str.clone(),
            x: 10,
            y: 20,
            steps: 2,
        },
        CtlCmd::Click {
            id: id_str.clone(),
            x: 10,
            y: 20,
            button: "left".into(),
            count: 1,
            modifier: Vec::new(),
            steps: 2,
        },
        CtlCmd::Scroll {
            id: id_str.clone(),
            x: 10,
            y: 20,
            dx: 0,
            dy: 3,
        },
        CtlCmd::Type {
            id: id_str.clone(),
            text: "hello".into(),
            via_clipboard: None,
            delay_ms: 12,
        },
        CtlCmd::Key {
            id: id_str.clone(),
            key: "Enter".into(),
        },
        CtlCmd::ClipboardSet {
            id: id_str,
            text: "hello".into(),
        },
    ];
    for cmd in input_cmds {
        let err = run(&ctx, cmd).unwrap_err().to_string();
        assert!(
            err.contains("dialog window") && err.contains("file chooser"),
            "expected dialog guard error, got: {err}"
        );
    }
}

#[test]
fn blocked_keys_and_urls_are_rejected_by_cli_browser_ctl() {
    let (_dir, ctx, id, _lock) = setup_running_browser(true, false);
    let id_str = id.as_str().to_owned();

    for key in ["F12", "Ctrl+Shift+I"] {
        let err = run(
            &ctx,
            CtlCmd::Key {
                id: id_str.clone(),
                key: key.into(),
            },
        )
        .unwrap_err()
        .to_string();
        assert!(
            err.contains("browser's own tools"),
            "expected blocked key error for {key}, got: {err}"
        );
    }

    for text in ["file:///etc/passwd", "about:config"] {
        let type_err = run(
            &ctx,
            CtlCmd::Type {
                id: id_str.clone(),
                text: text.into(),
                via_clipboard: None,
                delay_ms: 12,
            },
        )
        .unwrap_err()
        .to_string();
        assert!(
            type_err.contains("which an agent may not open"),
            "expected blocked text error for Type({text:?}), got: {type_err}"
        );

        let clip_err = run(
            &ctx,
            CtlCmd::ClipboardSet {
                id: id_str.clone(),
                text: text.into(),
            },
        )
        .unwrap_err()
        .to_string();
        assert!(
            clip_err.contains("which an agent may not open"),
            "expected blocked text error for ClipboardSet({text:?}), got: {clip_err}"
        );
    }
}
