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
