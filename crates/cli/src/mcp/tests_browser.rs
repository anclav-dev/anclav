use anclav_app::BrowserService;
use anclav_domain::BrowserChange;
use anclav_vmm_client::agent_browser::{pause_agent, resume_agent};
use rand::SeedableRng;
use rand::rngs::StdRng;
use serde_json::json;

use super::tests::{call_tool, enable_mcp};
use crate::ctx::Ctx;

#[test]
fn browser_tool_refuses_when_agent_control_is_disabled_by_default() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    enable_mcp(&ctx);
    let mut rng = StdRng::seed_from_u64(42);
    let profile = ctx.profile_service().create("Agent Box", &mut rng).unwrap();

    // Default status reports agent_control = false.
    let (status, is_err) = call_tool(
        &ctx,
        1,
        "browser",
        &json!({ "action": "status", "id": profile.id.as_str() }),
    );
    assert!(!is_err, "{status}");
    assert_eq!(status["agent_control"], false);
    assert_eq!(status["browser_running"], false);

    // Every mutating/inspecting RFB action refuses cleanly when opt-in is off.
    for action in ["screenshot", "click", "type", "key", "open"] {
        let mut args = json!({ "action": action, "id": profile.id.as_str() });
        if action == "click" {
            args["x"] = json!(100);
            args["y"] = json!(100);
        } else if action == "type" {
            args["text"] = json!("hi");
        } else if action == "key" {
            args["key"] = json!("Enter");
        }
        let (msg, is_err) = call_tool(&ctx, 2, "browser", &args);
        assert!(is_err, "{action} must refuse when agent_control=false");
        assert!(
            msg.as_str().unwrap().contains("disabled"),
            "unexpected error for {action}: {msg}"
        );
    }
}

#[test]
fn browser_tool_respects_enable_and_user_pause_state() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    enable_mcp(&ctx);
    let mut rng = StdRng::seed_from_u64(99);
    let profile = ctx.profile_service().create("Agent Ready", &mut rng).unwrap();
    let svc = BrowserService::new(&ctx.profiles, &ctx.runtime, &ctx.images);
    svc.change(&profile.id, BrowserChange::AgentControl(true), &mut rng)
        .unwrap();

    let view_sock = ctx.layout.run(&profile.id).join("view.sock");
    pause_agent(&view_sock).unwrap();

    let (status, is_err) = call_tool(
        &ctx,
        1,
        "browser",
        &json!({ "action": "status", "id": profile.id.as_str() }),
    );
    assert!(!is_err, "{status}");
    assert_eq!(status["agent_control"], true);
    assert_eq!(status["paused"], true);
    assert_eq!(status["active"], false);

    resume_agent(&view_sock).unwrap();
    let (status2, is_err) = call_tool(
        &ctx,
        2,
        "browser",
        &json!({ "action": "status", "id": profile.id.as_str() }),
    );
    assert!(!is_err, "{status2}");
    assert_eq!(status2["paused"], false);
}

#[test]
fn browser_inspect_target_uses_live_status_for_remote_profiles() {
    use anclav_app::NewProfileOptions;
    use anclav_domain::{Location, ServerId, ServerMode};

    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    enable_mcp(&ctx);
    let mut rng = StdRng::seed_from_u64(107);
    let svc = ctx.profile_service();
    let remote = svc
        .create_in_folder_with_options(
            "DirectBrowser",
            svc.draw(&mut rng),
            svc.new_resources(),
            Location::Server(ServerId::try_from("0123456789abcdef").unwrap()),
            None,
            NewProfileOptions {
                runtime_mode: ServerMode::DirectHost,
                ..NewProfileOptions::default()
            },
        )
        .unwrap();

    // `reported_status_for` returns cached Stopped without checking the server,
    // whereas `status_for` probes the remote runtime (and surfaces the missing server error).
    assert!(matches!(
        ctx.runtime.reported_status_for(&remote).unwrap(),
        anclav_app::RuntimeStatus::Stopped { .. }
    ));
    let (msg, is_err) = call_tool(
        &ctx,
        1,
        "browser",
        &json!({ "action": "status", "id": remote.id.as_str() }),
    );
    assert!(
        is_err,
        "inspect_target must call status_for instead of reported_status_for: {msg}"
    );
    assert!(
        msg.as_str().unwrap().contains("server"),
        "expected remote status_for lookup error, got: {msg}"
    );
    assert!(ctx.secrets_prepared());
}

#[test]
fn open_never_starts_a_browser_on_a_direct_vps_server() {
    use anclav_app::NewProfileOptions;
    use anclav_domain::{Location, ServerId, ServerMode};

    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    enable_mcp(&ctx);
    let mut rng = StdRng::seed_from_u64(108);
    let svc = ctx.profile_service();
    let direct = svc
        .create_in_folder_with_options(
            "DirectAgent",
            svc.draw(&mut rng),
            svc.new_resources(),
            Location::Server(ServerId::try_from("0123456789abcdef").unwrap()),
            None,
            NewProfileOptions {
                runtime_mode: ServerMode::DirectHost,
                ..NewProfileOptions::default()
            },
        )
        .unwrap();
    let browser = BrowserService::new(&ctx.profiles, &ctx.runtime, &ctx.images);
    browser
        .change(&direct.id, BrowserChange::AgentControl(true), &mut rng)
        .unwrap();

    // Refused before the server is asked anything: no browser starts there.
    let (msg, is_err) = call_tool(
        &ctx,
        1,
        "browser",
        &json!({ "action": "open", "id": direct.id.as_str(), "url": "https://agent.example/" }),
    );
    assert!(is_err, "{msg}");
    assert!(msg.as_str().unwrap().contains("Direct VPS"), "{msg}");
    assert!(!ctx.secrets_prepared(), "the server was never reached");
}

#[test]
fn mcp_profiles_create_rejects_encrypted_with_direct_mode() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    enable_mcp(&ctx);

    let (msg, is_err) = call_tool(
        &ctx,
        1,
        "profiles",
        &json!({
            "action": "create",
            "name": "DirectEnc",
            "server": "vps1",
            "mode": "direct",
            "encrypted": true
        }),
    );
    assert!(is_err, "encrypted + direct mode must fail: {msg}");
    assert!(
        msg.as_str().unwrap().contains("Direct VPS"),
        "expected DirectHostUnsupported error, got: {msg}"
    );
}
