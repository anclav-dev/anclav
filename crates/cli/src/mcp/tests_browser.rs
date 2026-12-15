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
