use anclav_app::{SaveProxyInput, SaveTemplateInput};
use anclav_domain::{
    BrowserOs, EventKind, Location, MachineEvent, ProxyKind, ProxyNames, Resources, TemplateExit,
};
use rand::SeedableRng;
use rand::rngs::StdRng;
use serde_json::{Value, json};

use super::{DISABLED_MSG, handle_line};
use crate::ctx::Ctx;

pub(super) fn call(ctx: &Ctx, req: &Value) -> Value {
    let line = serde_json::to_string(req).unwrap();
    handle_line(ctx, &line).expect("expected JSON-RPC response")
}

pub(super) fn call_tool(ctx: &Ctx, id: u64, name: &str, arguments: &Value) -> (Value, bool) {
    let resp = call(
        ctx,
        &json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "tools/call",
            "params": { "name": name, "arguments": arguments }
        }),
    );
    let result = resp.get("result").expect("expected result object");
    let is_err = result.get("isError").and_then(Value::as_bool).unwrap_or(false);
    let text = result["content"][0]["text"].as_str().unwrap();
    if is_err {
        (Value::String(text.to_owned()), true)
    } else {
        let parsed: Value = serde_json::from_str(text).expect("tool payload must be valid JSON");
        (parsed, false)
    }
}

pub(super) fn assert_no_nulls(value: &Value) {
    assert!(!value.is_null(), "unexpected null value in compact MCP response");
    match value {
        Value::Array(items) => {
            for item in items {
                assert_no_nulls(item);
            }
        }
        Value::Object(map) => {
            for (k, v) in map {
                assert!(!v.is_null(), "unexpected null for key '{k}' in {value}");
                assert_no_nulls(v);
            }
        }
        _ => {}
    }
}

pub(super) fn enable_mcp(ctx: &Ctx) {
    ctx.settings.update(|s| s.mcp_enabled = true).unwrap();
}

#[test]
fn initialize_ping_notifications_and_compact_tools_list() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());

    let init_25 = call(
        &ctx,
        &json!({
            "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": { "protocolVersion": "2025-03-26" }
        }),
    );
    assert_eq!(init_25["result"]["protocolVersion"], "2025-03-26");
    assert_eq!(init_25["result"]["serverInfo"]["name"], "anclav");
    assert!(init_25["result"]["capabilities"]["tools"].is_object());

    let init_24 = call(
        &ctx,
        &json!({
            "jsonrpc": "2.0", "id": 2, "method": "initialize",
            "params": { "protocolVersion": "2024-11-05" }
        }),
    );
    assert_eq!(init_24["result"]["protocolVersion"], "2024-11-05");

    let init_unknown = call(
        &ctx,
        &json!({
            "jsonrpc": "2.0", "id": 3, "method": "initialize",
            "params": { "protocolVersion": "2099-01-01" }
        }),
    );
    assert_eq!(init_unknown["result"]["protocolVersion"], "2025-03-26");

    let notif = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
    assert!(handle_line(&ctx, notif).is_none());

    let ping = call(&ctx, &json!({"jsonrpc": "2.0", "id": 4, "method": "ping"}));
    assert_eq!(ping["result"], json!({}));

    let list = call(&ctx, &json!({"jsonrpc": "2.0", "id": 5, "method": "tools/list"}));
    let tools = list["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 7);
    let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(
        names,
        vec![
            "profiles", "network", "modules", "folders", "servers", "system", "browser"
        ]
    );
    let schema_bytes = serde_json::to_string(&list["result"]).unwrap().len();
    assert!(
        schema_bytes < 6000,
        "tools/list schema must stay compact (< 6000 bytes), got {schema_bytes}"
    );
}

#[test]
fn disabled_gate_allows_handshake_and_blocks_tool_calls() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    assert!(!ctx.settings.load().unwrap().mcp_enabled);

    let (msg, is_err) = call_tool(&ctx, 1, "profiles", &json!({ "action": "list" }));
    assert!(is_err);
    assert_eq!(msg.as_str().unwrap(), DISABLED_MSG);
}

#[test]
fn enabled_profiles_folders_and_modules_calls() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    enable_mcp(&ctx);

    let (created, is_err) = call_tool(
        &ctx,
        1,
        "profiles",
        &json!({ "action": "create", "name": "Dev Box" }),
    );
    assert!(!is_err, "{created}");
    assert_no_nulls(&created);
    let pid = created["id"].as_str().unwrap().to_owned();
    assert_eq!(created["state"], "stopped");

    let (listed, is_err) = call_tool(&ctx, 2, "profiles", &json!({ "action": "list", "limit": 5 }));
    assert!(!is_err);
    assert_no_nulls(&listed);
    assert_eq!(listed["total"], 1);

    let (renamed, is_err) = call_tool(
        &ctx,
        3,
        "profiles",
        &json!({ "action": "rename", "id": pid, "name": "Work VM" }),
    );
    assert!(!is_err);
    assert_eq!(renamed["name"], "Work VM");

    let (res, is_err) = call_tool(
        &ctx,
        4,
        "profiles",
        &json!({ "action": "set_resources", "id": pid, "cores": 2, "memory_mib": 2048 }),
    );
    assert!(!is_err, "{res}");
    assert_no_nulls(&res);
    assert_eq!(res["cores"], 2);

    // Repeating current values succeeds idempotently; omitting all resource fields fails.
    let (same, is_err) = call_tool(
        &ctx,
        41,
        "profiles",
        &json!({ "action": "set_resources", "id": pid, "cores": 2 }),
    );
    assert!(!is_err, "{same}");
    let (_, missing_err) = call_tool(
        &ctx,
        42,
        "profiles",
        &json!({ "action": "set_resources", "id": pid }),
    );
    assert!(missing_err);

    let (folder, is_err) = call_tool(
        &ctx,
        5,
        "folders",
        &json!({ "action": "create", "name": "Clients", "color": 3 }),
    );
    assert!(!is_err);
    let fid = folder["id"].as_str().unwrap().to_owned();

    let (assigned, is_err) = call_tool(
        &ctx,
        6,
        "folders",
        &json!({ "action": "assign", "profile_id": pid, "id": fid }),
    );
    assert!(!is_err);
    assert_eq!(assigned["folder_id"], fid);

    let (flist, is_err) = call_tool(&ctx, 7, "folders", &json!({ "action": "list" }));
    assert!(!is_err);
    assert_no_nulls(&flist);
    assert_eq!(flist["folders"][0]["profiles"], 1);

    let (frename, is_err) = call_tool(
        &ctx,
        8,
        "folders",
        &json!({ "action": "rename", "id": fid, "name": "Projects" }),
    );
    assert!(!is_err);
    assert_eq!(frename["name"], "Projects");

    let (mods, is_err) = call_tool(
        &ctx,
        9,
        "modules",
        &json!({ "action": "set_modules", "id": pid, "persona": true, "vault": true, "agents": false }),
    );
    assert!(!is_err, "{mods}");
    assert_no_nulls(&mods);
    assert_eq!(mods["persona"], true);
    assert_eq!(mods["agents"], false);

    let (harnesses, is_err) = call_tool(&ctx, 10, "modules", &json!({ "action": "harnesses", "id": pid }));
    assert!(!is_err);
    assert_no_nulls(&harnesses);
    assert!(!harnesses["harnesses"].as_array().unwrap().is_empty());
}

#[test]
fn enabled_system_and_servers_calls() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    enable_mcp(&ctx);
    let mut rng = StdRng::seed_from_u64(42);

    let p = ctx.profile_service().create("Sys Box", &mut rng).unwrap();
    let pid = p.id.as_str().to_owned();

    ctx.events
        .record(
            &p.id,
            MachineEvent::new(EventKind::ExitChanged)
                .fact("exit", "system")
                .detail("via socks5://u:top-secret-pw@1.2.3.4:1080\x1b[31m"),
        )
        .unwrap();
    let (events, is_err) = call_tool(
        &ctx,
        1,
        "system",
        &json!({ "action": "events", "id": pid, "limit": 5 }),
    );
    assert!(!is_err);
    assert_no_nulls(&events);
    let ev_str = serde_json::to_string(&events).unwrap();
    assert!(!ev_str.contains("top-secret-pw"), "{ev_str}");
    assert!(!ev_str.chars().any(char::is_control), "{ev_str}");

    let (status, is_err) = call_tool(&ctx, 2, "system", &json!({ "action": "status" }));
    assert!(!is_err);
    assert_no_nulls(&status);
    assert_eq!(status["profiles"], 1);
    assert_eq!(status["running"], 0);

    ctx.templates()
        .save(
            SaveTemplateInput {
                name: "Fast Linux".into(),
                location: Location::Local,
                encrypted: false,
                exit: TemplateExit::System,
                resources: Resources::default(),
                browser_enabled: false,
                browser_os: Some(BrowserOs::Linux),
                browser_match_device: true,
                persona_enabled: false,
                agents_enabled: true,
                vault_enabled: false,
            },
            &mut rng,
        )
        .unwrap();
    let (tpls, is_err) = call_tool(&ctx, 3, "system", &json!({ "action": "templates" }));
    assert!(!is_err);
    assert_no_nulls(&tpls);
    assert_eq!(tpls["total"], 1);

    let (servers, is_err) = call_tool(&ctx, 4, "servers", &json!({ "action": "list" }));
    assert!(!is_err);
    assert_no_nulls(&servers);
    assert_eq!(servers["total"], 0);
}

#[test]
fn enabled_network_calls_prepare_secrets_and_never_leak_passwords() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    enable_mcp(&ctx);
    let mut rng = StdRng::seed_from_u64(43);

    let p = ctx.profile_service().create("Net Box", &mut rng).unwrap();
    let pid = p.id.as_str().to_owned();

    let (saved_proxy, _) = ctx
        .proxy_library()
        .save_or_find(
            SaveProxyInput {
                name: Some("EU Proxy".into()),
                kind: ProxyKind::Socks5,
                host: "10.0.0.5".into(),
                port: 1080,
                user: Some("alice".into()),
                password: Some("ultra-secret-proxy-pw".into()),
                names: ProxyNames::Proxy,
                last_check: None,
            },
            &mut rng,
        )
        .unwrap();
    let (proxies, is_err) = call_tool(&ctx, 1, "network", &json!({ "action": "list_proxies" }));
    assert!(!is_err);
    assert_no_nulls(&proxies);
    let pstr = serde_json::to_string(&proxies).unwrap();
    assert!(pstr.contains("EU Proxy") && pstr.contains("10.0.0.5"), "{pstr}");
    assert!(!pstr.contains("ultra-secret-proxy-pw"), "password leaked: {pstr}");
    assert!(!pstr.contains("alice"), "username leaked: {pstr}");

    let (bad_exit, is_err) = call_tool(
        &ctx,
        2,
        "network",
        &json!({ "action": "set_exit", "id": pid, "exit": "socks5://alice:secret@10.0.0.5:1080" }),
    );
    assert!(is_err);
    assert!(!bad_exit.as_str().unwrap().contains("secret"));

    let (bound, is_err) = call_tool(
        &ctx,
        3,
        "network",
        &json!({ "action": "set_exit", "id": pid, "exit": format!("saved:{}", saved_proxy.id) }),
    );
    assert!(!is_err, "{bound}");
    assert_no_nulls(&bound);

    let (sys_exit, is_err) = call_tool(
        &ctx,
        4,
        "network",
        &json!({ "action": "set_exit", "id": pid, "exit": "system" }),
    );
    assert!(is_err, "{sys_exit}");
    assert!(sys_exit.as_str().unwrap().contains("own address"), "{sys_exit}");
    assert!(ctx.secrets_prepared());

    let (tor_exit, is_err) = call_tool(
        &ctx,
        5,
        "network",
        &json!({ "action": "set_exit", "id": pid, "exit": "tor" }),
    );
    assert!(!is_err, "{tor_exit}");
    assert_no_nulls(&tor_exit);
    assert_eq!(tor_exit["exit"], "tor");

    let (none_exit, is_err) = call_tool(
        &ctx,
        6,
        "network",
        &json!({ "action": "set_exit", "id": pid, "exit": "none" }),
    );
    assert!(!is_err, "{none_exit}");
}
