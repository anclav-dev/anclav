use std::collections::HashMap;

use super::*;

fn sid(hex: &str) -> ServerId {
    ServerId::try_from(hex).unwrap()
}

fn pid(name: &str) -> ProfileId {
    ProfileId::try_from(name).unwrap()
}

#[test]
fn in_flight_and_handled_boot_deduplicate_per_server() {
    let guard = ServerAutoStarts::default();
    let s1 = sid("0011223344556677");
    let s2 = sid("8899aabbccddeeff");

    assert!(guard.try_start(&s1, "boot-1"));
    assert!(!guard.try_start(&s1, "boot-1"), "duplicate while in-flight");
    assert!(guard.try_start(&s2, "boot-1"), "independent server allowed");

    // Error finish (None) releases in_flight (duplicate same-boot never re-queued) and allows retry.
    assert_eq!(guard.complete_step(&s1, None), None);
    assert!(guard.try_start(&s1, "boot-1"));

    // Successful finish suppresses duplicate runs for the same boot_id,
    // while a new boot_id triggers immediately.
    assert_eq!(guard.complete_step(&s1, Some("boot-1".into())), None);
    assert!(!guard.try_start(&s1, "boot-1"));
    assert!(guard.try_start(&s1, "boot-2"));

    assert_eq!(guard.complete_step(&s1, Some("boot-2".into())), None);
    assert!(!guard.forget(&s1));
    assert!(guard.try_start(&s1, "boot-2"), "forgotten server starts fresh");
}

#[test]
fn queued_boot_observed_during_in_flight_is_processed_immediately() {
    let guard = ServerAutoStarts::default();
    let s1 = sid("0011223344556677");

    // Worker starts handling boot-B.
    assert!(guard.try_start(&s1, "boot-B"));
    // A second reboot (boot-C) arrives while boot-B is still running.
    assert!(!guard.try_start(&s1, "boot-C"));
    // Completing boot-B hands boot-C directly to the same worker without releasing in_flight.
    assert_eq!(
        guard.complete_step(&s1, Some("boot-B".into())),
        Some("boot-C".into())
    );
    assert!(!guard.try_start(&s1, "boot-C"), "still in-flight for boot-C");
    // Completing boot-C releases in_flight and suppresses duplicate boot-C.
    assert_eq!(guard.complete_step(&s1, Some("boot-C".into())), None);
    assert!(!guard.try_start(&s1, "boot-C"));
    assert!(guard.try_start(&s1, "boot-D"));
}

#[test]
fn manual_restart_tracks_dedups_and_prunes_individual_profiles() {
    let guard = ServerAutoStarts::default();
    let s1 = sid("0011223344556677");
    let p1 = pid("alpha");
    let p2 = pid("beta");
    let p3 = pid("gamma");

    // Setting empty is a no-op.
    assert!(!guard.set_manual(&s1, Vec::new()));
    assert!(guard.pending_manual_snapshot().is_empty());

    // Setting dedups preserving order; setting the identical list returns false.
    assert!(guard.set_manual(&s1, vec![p1.clone(), p2.clone(), p1.clone()]));
    assert!(!guard.set_manual(&s1, vec![p1.clone(), p2.clone()]));

    // Pruning an unrelated profile is a no-op.
    assert!(!guard.prune_profile(&p3));

    // Starting/stopping p1 individually updates the notice to keep only p2.
    assert!(guard.prune_profile(&p1));
    assert_eq!(
        guard.pending_manual_snapshot(),
        vec![(s1.clone(), vec![p2.clone()])]
    );

    // Pruning the last remaining profile clears the server's notice completely.
    assert!(guard.prune_profile(&p2));
    assert!(guard.pending_manual_snapshot().is_empty());
    assert!(!guard.prune_profile(&p2));
}

#[test]
fn manual_restart_dismiss_and_forget_clear_server_notice() {
    let guard = ServerAutoStarts::default();
    let s1 = sid("0011223344556677");
    let s2 = sid("8899aabbccddeeff");
    let p1 = pid("alpha");
    let p2 = pid("beta");

    assert!(guard.set_manual(&s1, vec![p1.clone()]));
    assert!(guard.set_manual(&s2, vec![p2.clone()]));

    // Dismissing s1 leaves s2 intact.
    assert!(guard.dismiss_manual(&s1));
    assert!(!guard.dismiss_manual(&s1));
    assert_eq!(guard.pending_manual_snapshot(), vec![(s2.clone(), vec![p2])]);

    // Forgetting a server clears pending_manual as well as handled_boot.
    assert!(guard.set_manual(&s1, vec![p1]));
    assert!(guard.forget(&s1));
    assert!(!guard.forget(&s1));
    assert!(guard.forget(&s2));
    assert!(guard.pending_manual_snapshot().is_empty());
}

#[test]
fn manual_start_deduplicates_concurrent_clicks_and_retains_failed_profiles() {
    let guard = ServerAutoStarts::default();
    let s1 = sid("0011223344556677");
    let p1 = pid("alpha");
    let p2 = pid("beta");

    // Nothing pending returns None.
    assert_eq!(guard.begin_manual_start(&s1), None);

    assert!(guard.set_manual(&s1, vec![p1.clone(), p2.clone()]));
    // First click claims in-flight start while leaving pending_manual intact.
    assert_eq!(guard.begin_manual_start(&s1), Some(vec![p1.clone(), p2.clone()]));
    assert_eq!(
        guard.pending_manual_snapshot(),
        vec![(s1.clone(), vec![p1.clone(), p2.clone()])]
    );
    // Concurrent click is deduplicated.
    assert_eq!(guard.begin_manual_start(&s1), None);

    // Partial success: p1 resolved, p2 failed -> only p2 stays pending and retries are allowed.
    guard.finish_manual_start(&s1, std::slice::from_ref(&p1));
    assert_eq!(
        guard.pending_manual_snapshot(),
        vec![(s1.clone(), vec![p2.clone()])]
    );

    // Abort releases in-flight mark without losing pending p2.
    assert_eq!(guard.begin_manual_start(&s1), Some(vec![p2.clone()]));
    guard.abort_manual_start(&s1);
    assert_eq!(guard.begin_manual_start(&s1), Some(vec![p2.clone()]));

    // Concurrent dismiss during in-flight start is respected on finish.
    assert!(guard.dismiss_manual(&s1));
    guard.finish_manual_start(&s1, &[p2]);
    assert!(guard.pending_manual_snapshot().is_empty());
}

#[test]
fn build_restart_views_sorts_by_name_and_skips_removed_servers() {
    let s1 = sid("0011223344556677");
    let s2 = sid("8899aabbccddeeff");
    let s3 = sid("1122334455667788");
    let names = HashMap::from([(s1.clone(), "zeta".into()), (s2.clone(), "alpha".into())]);

    let views = build_restart_views(
        vec![
            (s1.clone(), vec![pid("p1"), pid("p2")]),
            (s2.clone(), vec![pid("p3")]),
            (s3, vec![pid("orphan")]),
        ],
        &names,
    );

    assert_eq!(
        views,
        vec![
            ServerRestartView {
                server_id: s2.to_string(),
                server_name: "alpha".into(),
                profile_ids: vec!["p3".into()],
            },
            ServerRestartView {
                server_id: s1.to_string(),
                server_name: "zeta".into(),
                profile_ids: vec!["p1".into(), "p2".into()],
            },
        ]
    );
}
