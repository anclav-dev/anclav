//! Unit tests for native OS notification alerts and cooldown rate limiting (`notify.rs`).

use super::*;

fn stopped(last: Option<MachinePhase>, idle: bool) -> RuntimeStatus {
    RuntimeStatus::Stopped {
        last,
        applied_revision: Some(1),
        error: None,
        idle,
    }
}

#[test]
fn sanitize_text_strips_controls_secrets_and_ips() {
    let dirty = "Alert\"\n\x07Bearer sk-ant-secret12345678\tfrom 203.0.113.9 /Users/alice";
    let clean = sanitize_text(dirty, 180);
    assert!(!clean.contains('\n') && !clean.contains('\x07') && !clean.contains('\t'));
    assert!(!clean.contains("sk-ant-secret12345678"), "{clean}");
    assert!(!clean.contains("203.0.113.9"), "{clean}");
    assert!(!clean.contains("alice"), "{clean}");
    // Quotes are harmless in argv mode and stay plain characters.
    assert!(clean.contains("Alert\""));
}

#[test]
fn cooldown_rate_limits_per_profile_and_kind() {
    let notifier = Notifier::default();
    let t0 = Instant::now();
    assert!(notifier.allow("work", NotifyKind::VmCrash, t0));
    assert!(!notifier.allow("work", NotifyKind::VmCrash, t0 + Duration::from_secs(10)));
    // Different kind or different profile is still allowed.
    assert!(notifier.allow("work", NotifyKind::ExitDrop, t0 + Duration::from_secs(10)));
    assert!(notifier.allow("work", NotifyKind::IdleGrace, t0 + Duration::from_secs(10)));
    assert!(!notifier.allow("work", NotifyKind::IdleGrace, t0 + Duration::from_secs(20)));
    assert!(notifier.allow("__host__", NotifyKind::LowBattery, t0 + Duration::from_secs(10)));
    assert!(!notifier.allow("__host__", NotifyKind::LowBattery, t0 + Duration::from_secs(20)));
    assert!(notifier.allow("other", NotifyKind::VmCrash, t0 + Duration::from_secs(10)));
    // After cooldown expires, allowed again.
    assert!(notifier.allow("work", NotifyKind::VmCrash, t0 + COOLDOWN));
    assert!(notifier.allow(
        "work",
        NotifyKind::IdleGrace,
        t0 + COOLDOWN + Duration::from_secs(10)
    ));
    assert!(notifier.allow(
        "__host__",
        NotifyKind::LowBattery,
        t0 + COOLDOWN + Duration::from_secs(10)
    ));
}

#[test]
fn idle_grace_and_low_battery_alerts_format_clearly_and_rate_limit() {
    let p = crate::views::tests::profile("work");
    let grace = idle_grace_alert(&p);
    assert_eq!(grace.kind, NotifyKind::IdleGrace);
    assert_eq!(grace.title, "anclav: Client A will stop in 1 minute");
    assert_eq!(grace.body, "Open anclav to snooze or keep it awake.");

    let one = low_battery_alert(18, 1);
    assert_eq!(one.kind, NotifyKind::LowBattery);
    assert_eq!(one.title, "anclav: Low battery");
    assert!(
        one.body.contains("18%") && one.body.contains("1 local machine."),
        "{one:?}"
    );

    let many = low_battery_alert(15, 3);
    assert_eq!(many.kind, NotifyKind::LowBattery);
    assert!(
        many.body.contains("15%") && many.body.contains("3 local machines."),
        "{many:?}"
    );

    // Calling dispatchers exercises cooldown tracking safely without spawning OS binaries in tests.
    let notifier = Notifier::default();
    notifier.on_idle_grace(&p);
    assert!(!notifier.allow(p.id.as_str(), NotifyKind::IdleGrace, Instant::now()));

    // Zero count is a no-op and does not consume the low-battery cooldown.
    notifier.on_low_battery(20, 0);
    assert!(notifier.allow("__host__", NotifyKind::LowBattery, Instant::now()));
    notifier.on_low_battery(20, 2);
    assert!(!notifier.allow("__host__", NotifyKind::LowBattery, Instant::now()));
}

#[test]
fn crash_detection_ignores_user_stop_idle_stop_and_orderly_cli_stop() {
    let p = crate::views::tests::profile("work");
    let by_you = vec![MachineEvent::new(EventKind::Stopped).fact("by", "you")];
    assert!(detect_alerts(&p, &stopped(Some(MachinePhase::Stopping), false), &by_you).is_empty());

    let by_idle = vec![MachineEvent::new(EventKind::Stopped).fact("by", "idle")];
    assert!(detect_alerts(&p, &stopped(Some(MachinePhase::Stopping), true), &by_idle).is_empty());

    let cli_stop = vec![MachineEvent::new(EventKind::Stopped).fact("by", "outside")];
    assert!(detect_alerts(&p, &stopped(Some(MachinePhase::Stopping), false), &cli_stop).is_empty());

    // Unexpected crash with error (`by=crash`) notifies.
    let crash = vec![MachineEvent::new(EventKind::Stopped).fact("by", "crash")];
    let alerts = detect_alerts(&p, &stopped(Some(MachinePhase::Failed), false), &crash);
    assert_eq!(alerts.len(), 1);
    assert_eq!(alerts[0].kind, NotifyKind::VmCrash);

    // Hard SIGKILL while Ready (`by=outside`, `last=Ready`, `idle=false`) notifies.
    let hard_kill = vec![MachineEvent::new(EventKind::Stopped).fact("by", "outside")];
    let alerts = detect_alerts(&p, &stopped(Some(MachinePhase::Ready), false), &hard_kill);
    assert_eq!(alerts.len(), 1);
    assert_eq!(alerts[0].kind, NotifyKind::VmCrash);
}

#[test]
fn exit_drop_notifies_on_pin_mismatch_and_proxy_drop_but_skips_pin_pending() {
    let p = crate::views::tests::profile("work");
    let status = stopped(None, false);

    let pending = vec![MachineEvent::new(EventKind::ExitDown).fact("why", "exitPinPending")];
    assert!(detect_alerts(&p, &status, &pending).is_empty());

    let mismatch = vec![MachineEvent::new(EventKind::ExitDown).fact("why", "exitPinMismatch")];
    let alerts = detect_alerts(&p, &status, &mismatch);
    assert_eq!(alerts.len(), 1);
    assert_eq!(alerts[0].kind, NotifyKind::ExitDrop);
    assert!(alerts[0].title.contains("exit blocked"), "{:?}", alerts[0]);

    let down = vec![MachineEvent::new(EventKind::ExitDown).fact("why", "proxyUnreachable")];
    let alerts = detect_alerts(&p, &status, &down);
    assert_eq!(alerts.len(), 1);
    assert_eq!(alerts[0].kind, NotifyKind::ExitDrop);
}

#[test]
fn tool_ask_alert_formats_enable_and_run_and_deduplicates_per_ask_id() {
    let enable = tool_ask_alert("Client A", "cargo", ToolAskKind::Enable);
    assert_eq!(enable.kind, NotifyKind::ToolAsk);
    assert_eq!(enable.title, "anclav: Client A");
    assert_eq!(enable.body, "Agent asks to enable cargo");

    let run = tool_ask_alert("Client A", "xcodebuild", ToolAskKind::Run);
    assert_eq!(run.kind, NotifyKind::ToolAsk);
    assert_eq!(run.title, "anclav: Client A");
    assert_eq!(run.body, "Agent wants to run xcodebuild");

    let fallback = tool_ask_alert("   ", "\n", ToolAskKind::Run);
    assert_eq!(fallback.title, "anclav");
    assert_eq!(fallback.body, "Agent wants to run a computer tool");

    let notifier = Notifier::default();
    // Empty ask_id is ignored.
    assert!(!notifier.allow_ask(""));
    // Distinct ask IDs notify immediately without waiting for the 60s profile cooldown.
    notifier.on_tool_ask("ask-1", "Client A", "cargo", ToolAskKind::Enable);
    assert!(!notifier.allow_ask("ask-1"), "same ask_id never notifies twice");
    assert!(
        notifier.allow_ask("ask-2"),
        "distinct ask_id notifies immediately"
    );
    assert!(!notifier.allow_ask("ask-2"));

    // Bounded FIFO tracking evicts only the oldest entries past MAX_TRACKED_KEYS.
    for i in 0..MAX_TRACKED_KEYS {
        assert!(notifier.allow_ask(&format!("evict-{i}")));
    }
    assert!(
        notifier.allow_ask("ask-1"),
        "oldest evicted entry can be tracked again"
    );
}
