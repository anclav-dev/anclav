use super::*;

const DAY: u64 = 24 * 60 * 60;

#[test]
fn a_quiet_kind_in_a_row_is_one_line_with_a_count() {
    let mut events = Vec::new();
    keep(&mut events, MachineEvent::new(EventKind::MemoryReturned), 10);
    keep(&mut events, MachineEvent::new(EventKind::MemoryReturned), 20);
    assert_eq!(events.len(), 1);
    assert_eq!((events[0].count, events[0].at), (2, 20));
    keep(&mut events, MachineEvent::new(EventKind::Stopped), 30);
    keep(&mut events, MachineEvent::new(EventKind::MemoryReturned), 40);
    assert_eq!(events.len(), 3, "another kind between starts a new line");
    keep(&mut events, MachineEvent::new(EventKind::Started), 50);
    keep(&mut events, MachineEvent::new(EventKind::Started), 60);
    assert_eq!(events.len(), 5, "other kinds never merge");
}

#[test]
fn the_list_keeps_a_thousand_events_and_thirty_days() {
    let mut events = Vec::new();
    for at in 0..1100 {
        keep(
            &mut events,
            MachineEvent::new(EventKind::ExitBack),
            100 * DAY + at,
        );
    }
    assert_eq!(events.len(), KEPT_EVENTS);
    assert_eq!(events[0].at, 100 * DAY + 100, "the oldest went");
    keep(&mut events, MachineEvent::new(EventKind::Started), 131 * DAY);
    assert_eq!(events.len(), 1, "older than thirty days went");
}

#[test]
fn facts_and_details_are_cut_short() {
    let e = MachineEvent::new(EventKind::Failed)
        .fact("harness", "x".repeat(500))
        .detail("y ".repeat(5000));
    assert!(e.fact_of("harness").unwrap().chars().count() <= 121);
    assert!(e.detail.as_ref().unwrap().chars().count() <= 2001);
    assert_eq!(MachineEvent::new(EventKind::Failed).detail("  ").detail, None);
}

#[test]
fn secrets_never_reach_an_event() {
    let cases = [
        "proxy socks5://alice:hunter2@1.2.3.4:1080 refused",
        "line 1.2.3.4:1080:alice:hunter2 is wrong",
        "alice:hunter2@1.2.3.4:1080 timed out",
        "header Authorization: Bearer abcDEF123ghi456",
        "password=hunter2 rejected",
        "password: hunter2",
        "ANTHROPIC_API_KEY=sk-ant-api03-AbCdEf0123456789xyz",
        "the key sk-ant-api03-AbCdEf0123456789xyzQQ was refused",
        "token: \"eyJhbGciOiJIUzI1NiJ9abcdef12345\"",
        r#"{"api_key":"q1w2e3r4t5y6"}"#,
    ];
    for text in cases {
        let e = MachineEvent::new(EventKind::Failed)
            .detail(text)
            .fact("why", text);
        let stored = serde_json::to_string(&e).unwrap();
        for secret in ["hunter2", "sk-ant", "abcDEF123", "eyJhbG", "q1w2e3"] {
            assert!(!stored.contains(secret), "{secret} in {stored}");
        }
    }
}

#[test]
fn plain_words_stay_as_they_are() {
    let text = "exit down: the proxy refused the connection (code 5); see api.anthropic.com:443";
    assert_eq!(redact(text), text);
    assert_eq!(
        redact("claude-code 1.0.31 installed"),
        "claude-code 1.0.31 installed"
    );
    assert_eq!(redact("ip 1.2.3.4:1080 refused"), "ip 1.2.3.4:1080 refused");
}

#[test]
fn an_event_reads_back_as_written() {
    let e = MachineEvent::new(EventKind::HarnessUpdated)
        .fact("harness", "claude")
        .fact("version", "1.2.3");
    let text = serde_json::to_string(&e).unwrap();
    assert_eq!(
        text,
        r#"{"at":0,"kind":"harness_updated","facts":{"harness":"claude","version":"1.2.3"}}"#
    );
    assert_eq!(serde_json::from_str::<MachineEvent>(&text).unwrap(), e);
}

#[test]
fn tool_ran_event_round_trips_and_backs_tool_runs_newest_first() {
    let args = vec!["-scheme".into(), "My Shop".into(), "build".into()];
    let mut events = Vec::new();
    let denied = MachineEvent::tool_ran(ToolRunRecord {
        tool_name: "Simulator",
        project: "web-shop",
        args: &["boot".into(), "iPhone 16".into()],
        duration_ms: None,
        result: ToolRunResult::Denied,
        allowed_by: None,
    });
    let ran = MachineEvent::tool_ran(ToolRunRecord {
        tool_name: "xcodebuild",
        project: "web-shop",
        args: &args,
        duration_ms: Some(48_200),
        result: ToolRunResult::Succeeded,
        allowed_by: Some(AllowedBy::Always),
    });

    keep(&mut events, MachineEvent::new(EventKind::Started), 100);
    keep(&mut events, denied, 200);
    keep(&mut events, ran, 300);

    let json = serde_json::to_string(&events[2]).unwrap();
    assert!(json.contains(r#""kind":"tool_ran""#), "{json}");
    let decoded: MachineEvent = serde_json::from_str(&json).unwrap();
    assert_eq!(decoded, events[2]);

    let runs = tool_runs_from_events(&events);
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[0].tool_name, "xcodebuild");
    assert_eq!(runs[0].project, "web-shop");
    assert_eq!(runs[0].args, args);
    assert_eq!(runs[0].at, 300);
    assert_eq!(runs[0].duration_ms, Some(48_200));
    assert_eq!(runs[0].result, ToolRunResult::Succeeded);
    assert_eq!(runs[0].allowed_by, Some(AllowedBy::Always));

    assert_eq!(runs[1].tool_name, "Simulator");
    assert_eq!(runs[1].args, vec!["boot", "iPhone 16"]);
    assert_eq!(runs[1].at, 200);
    assert_eq!(runs[1].duration_ms, None);
    assert_eq!(runs[1].result, ToolRunResult::Denied);
    assert_eq!(runs[1].allowed_by, None);
}

#[test]
fn tool_ran_redacts_secrets_and_enforces_bounds() {
    let secret_args = vec![
        "--password=hunter2".into(),
        "--token".into(),
        "shortsecret".into(),
        "Authorization:".into(),
        "Bearer".into(),
        "abcDEF123ghi456".into(),
        "sk-ant-api03-AbCdEf0123456789xyz".into(),
        "line1\nline2".into(),
        "-p".into(),
        "anclav-domain".into(),
    ];
    let event = MachineEvent::tool_ran(ToolRunRecord {
        tool_name: "cargo",
        project: "anclav",
        args: &secret_args,
        duration_ms: Some(1_250),
        result: ToolRunResult::Failed,
        allowed_by: Some(AllowedBy::Once),
    });
    let stored = serde_json::to_string(&event).unwrap();
    for secret in ["hunter2", "shortsecret", "abcDEF123", "sk-ant"] {
        assert!(!stored.contains(secret), "{secret} leaked in {stored}");
    }
    let run = event.to_tool_run("r1".into()).unwrap();
    assert_eq!(run.args[0], "--password=…");
    assert_eq!(run.args[1], "--token");
    assert_eq!(run.args[2], "…");
    assert_eq!(run.args[3], "Authorization:");
    assert_eq!(run.args[4], "Bearer");
    assert_eq!(run.args[5], "…");
    assert_eq!(run.args[6], "…");
    assert_eq!(
        run.args[7], "line1 line2",
        "newlines inside an arg never split into fake args"
    );
    assert_eq!(run.args[8], "-p");
    assert_eq!(run.args[9], "anclav-domain");

    // Long args respect FACT_MAX on facts["args"] and DETAIL_MAX on detail.
    let huge_args: Vec<String> = (0..100).map(|i| format!("arg-{i}-{}", "z".repeat(300))).collect();
    let bounded = MachineEvent::tool_ran(ToolRunRecord {
        tool_name: "clang",
        project: "big",
        args: &huge_args,
        duration_ms: Some(500),
        result: ToolRunResult::TimedOut,
        allowed_by: Some(AllowedBy::Session),
    });
    assert!(bounded.fact_of(TOOL_FACT_ARGS).unwrap().chars().count() <= FACT_MAX + 1);
    let detail = bounded.detail.as_ref().unwrap();
    assert!(detail.chars().count() <= DETAIL_MAX);
    assert!(detail.ends_with('…'));
    let run = bounded.to_tool_run("r2".into()).unwrap();
    assert_eq!(run.result, ToolRunResult::TimedOut);
    assert!(run.args.len() <= TOOL_ARGS_MAX + 1);
    assert!(run.args.iter().all(|a| a.chars().count() <= TOOL_ARG_MAX + 1));
}

#[test]
fn tool_ran_redacts_prefixed_headers_and_single_dash_secret_flags() {
    let args = vec![
        "-H".into(),
        "X-Api-Key: shortsecret".into(),
        "GITHUB_TOKEN: shortsecret".into(),
        "-token".into(),
        "shortsecret".into(),
        "-password".into(),
        "hunter2".into(),
        "-p".into(),
        "anclav-domain".into(),
    ];
    let event = MachineEvent::tool_ran(ToolRunRecord {
        tool_name: "curl",
        project: "web-shop",
        args: &args,
        duration_ms: Some(420),
        result: ToolRunResult::Succeeded,
        allowed_by: Some(AllowedBy::Once),
    });
    let stored = serde_json::to_string(&event).unwrap();
    for secret in ["shortsecret", "hunter2"] {
        assert!(!stored.contains(secret), "{secret} leaked in {stored}");
    }
    let run = event.to_tool_run("r3".into()).unwrap();
    assert_eq!(run.args[0], "-H");
    assert_eq!(run.args[1], "X-Api-Key: …");
    assert_eq!(run.args[2], "GITHUB_TOKEN: …");
    assert_eq!(run.args[3], "-token");
    assert_eq!(run.args[4], "…");
    assert_eq!(run.args[5], "-password");
    assert_eq!(run.args[6], "…");
    assert_eq!(run.args[7], "-p");
    assert_eq!(run.args[8], "anclav-domain");
}
