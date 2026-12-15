use super::*;

#[test]
fn events_carry_their_kind_for_the_page() {
    let out = serde_json::to_value(TerminalEvent::from(Shown::Output(b"hi".to_vec()))).unwrap();
    assert_eq!(out, serde_json::json!({"kind": "output", "data": "aGk="}));
    let end = serde_json::to_value(TerminalEvent::Exit { code: Some(0) }).unwrap();
    assert_eq!(end, serde_json::json!({"kind": "exit", "code": 0}));
    assert_eq!(
        serde_json::to_value(TerminalEvent::Away).unwrap(),
        serde_json::json!({"kind": "away"})
    );
    assert_eq!(size(0, 0).cols, 1, "a hidden terminal has no zero size");
}

#[test]
fn a_profiles_first_terminal_is_named_by_the_profile_and_the_others_by_their_slot() {
    assert_eq!(screen_of("work", None), "work");
    assert_eq!(screen_of("work", Some(1)), "work");
    assert_eq!(screen_of("work", Some(0)), "work");
    assert_eq!(screen_of("work", Some(3)), "work#3");
}

#[test]
fn pending_text_flushes_in_fifo_order_before_becoming_ready() {
    let s = crate::terminal_screen::Screens::default();
    assert_eq!(s.keep_or_ready_key("p", "echo "), None);
    s.add("p", 7, "main", Box::new(|_| true));
    assert_eq!(s.keep_or_ready_key("p", "hi"), None);
    s.keep_typed("p", "\r");
    assert_eq!(s.begin_ready("p", 9), None);
    assert_eq!(s.begin_ready("p", 7).as_deref(), Some("echo hi\r"));
    assert_eq!(s.keep_or_ready_key("p", "ls\r"), None);
    assert_eq!(s.finish_flush("p", 7).as_deref(), Some("ls\r"));
    assert_eq!(s.finish_flush("p", 7), None);
    assert_eq!(s.keep_or_ready_key("p", "pwd\r"), Some(7));
    s.add("q", 8, "main", Box::new(|_| true));
    assert_eq!(s.begin_ready("q", 8), None);
    assert_eq!(s.keep_or_ready_key("q", "id\r"), Some(8));
}
