use serde_json::{Value, json};

use super::tests::{call_tool, enable_mcp};
use crate::ctx::Ctx;

#[test]
fn mcp_reports_ssh_alias_permission_mode_list_totals_and_refreshes_ssh() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    enable_mcp(&ctx);
    ctx.settings.update(|s| s.ssh_config = true).unwrap();

    let (created, is_err) = call_tool(
        &ctx,
        1,
        "profiles",
        &json!({ "action": "create", "name": "Alpha" }),
    );
    assert!(!is_err, "{created}");
    let pid = created["id"].as_str().unwrap().to_owned();
    assert_eq!(created["ssh_alias"], format!("anclav-{pid}"));
    assert!(
        ctx.layout.ssh_entries().is_file(),
        "ssh config refreshed on create"
    );

    let (listed, is_err) = call_tool(&ctx, 2, "profiles", &json!({ "action": "list" }));
    assert!(!is_err, "{listed}");
    assert_eq!(listed["profiles"][0]["ssh_alias"], format!("anclav-{pid}"));

    let (_, is_err) = call_tool(
        &ctx,
        3,
        "profiles",
        &json!({ "action": "rename", "id": pid, "name": "Beta" }),
    );
    assert!(!is_err);
    assert!(ctx.layout.ssh_entries().is_file());

    let (harnesses, is_err) = call_tool(&ctx, 4, "modules", &json!({ "action": "harnesses", "id": pid }));
    assert!(!is_err, "{harnesses}");
    assert_eq!(harnesses["harnesses"][0]["permission_mode"], "ask");

    for n in ["One", "Two", "Three"] {
        let (_, err) = call_tool(&ctx, 5, "folders", &json!({ "action": "create", "name": n }));
        assert!(!err);
    }
    let (flist, err) = call_tool(&ctx, 6, "folders", &json!({ "action": "list", "limit": 2 }));
    assert!(!err, "{flist}");
    assert_eq!(flist["folders"].as_array().unwrap().len(), 2);
    assert_eq!(flist["total"], 3);
    assert_eq!(flist["truncated"], true);

    let (ports, err) = call_tool(&ctx, 7, "network", &json!({ "action": "ports", "id": pid }));
    assert!(!err, "{ports}");
    assert_eq!(ports["total"], 0);
    let (projects, err) = call_tool(&ctx, 8, "modules", &json!({ "action": "projects", "id": pid }));
    assert!(!err, "{projects}");
    assert_eq!(projects["total"], 0);

    let pid_val = anclav_domain::ProfileId::try_from(pid.as_str()).unwrap();
    for kind in [
        anclav_domain::EventKind::Started,
        anclav_domain::EventKind::Stopped,
        anclav_domain::EventKind::ExitChanged,
    ] {
        ctx.events
            .record(&pid_val, anclav_domain::MachineEvent::new(kind))
            .unwrap();
    }
    let (events, err) = call_tool(
        &ctx,
        9,
        "system",
        &json!({ "action": "events", "id": pid, "limit": 2 }),
    );
    assert!(!err, "{events}");
    assert_eq!(events["events"].as_array().unwrap().len(), 2);
    assert_eq!(events["total"], 3);
    assert_eq!(events["truncated"], true);
}

#[test]
fn mcp_network_journal_returns_newest_entries_and_supports_after_cursor() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    enable_mcp(&ctx);

    let (created, is_err) = call_tool(&ctx, 1, "profiles", &json!({ "action": "create", "name": "Log" }));
    assert!(!is_err, "{created}");
    let pid = created["id"].as_str().unwrap().to_owned();
    let pid_val = anclav_domain::ProfileId::try_from(pid.as_str()).unwrap();

    let run_dir = ctx.layout.run(&pid_val);
    std::fs::create_dir_all(&run_dir).unwrap();
    let lines = (1u64..=4)
        .map(|i| {
            serde_json::to_string(&anclav_domain::JournalEntry {
                row: anclav_domain::JournalRow {
                    id: i,
                    at_ms: i * 1000,
                    duration_ms: 10,
                    tool: "codex".into(),
                    provider: "openai".into(),
                    host: "api.openai.com".into(),
                    method: "POST".into(),
                    path: "/v1/responses".into(),
                    model: Some("gpt-5".into()),
                    status: Some(200),
                    outcome: anclav_domain::Outcome::Done,
                    usage: anclav_domain::Usage::default(),
                    stream: false,
                    stop: None,
                    note: None,
                    sent: 0,
                    received: 0,
                },
                request: anclav_domain::JournalBody::default(),
                response: anclav_domain::JournalBody::default(),
            })
            .unwrap()
        })
        .collect::<Vec<_>>()
        .join("\n");
    std::fs::write(
        run_dir.join(anclav_vmm_protocol::JOURNAL_FILE),
        format!("{lines}\n"),
    )
    .unwrap();

    let (j, err) = call_tool(
        &ctx,
        10,
        "network",
        &json!({ "action": "journal", "id": pid, "limit": 2 }),
    );
    assert!(!err, "{j}");
    let ids: Vec<u64> = j["entries"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|e| e["id"].as_u64())
        .collect();
    assert_eq!(ids, vec![4, 3]);
    assert_eq!(j["total"], 4);
    assert_eq!(j["truncated"], true);

    let (j_after, err) = call_tool(
        &ctx,
        11,
        "network",
        &json!({ "action": "journal", "id": pid, "after": 2, "limit": 5 }),
    );
    assert!(!err, "{j_after}");
    let ids_after: Vec<u64> = j_after["entries"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|e: &Value| e["id"].as_u64())
        .collect();
    assert_eq!(ids_after, vec![4, 3]);
}
