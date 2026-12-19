use super::*;

#[test]
fn reconnect_pause_doubles_to_longest_and_resets_after_stable_link() {
    let mut link = Link::default();
    let mut now = Instant::now();
    assert!(link.due_at(now));
    assert_eq!(link.wait_until(now), Duration::ZERO);

    // Consecutive failures double from 1 s up to 30 s and hold there.
    for expected in [1, 2, 4, 8, 16, 30, 30] {
        let expected = Duration::from_secs(expected);
        link.pause_before_retry(now);
        assert_eq!(link.wait_until(now), expected);
        assert!(!link.due_at(now + expected.saturating_sub(Duration::from_millis(1))));
        now += expected;
        assert!(link.due_at(now));
        assert_eq!(link.wait_until(now), Duration::ZERO);
    }

    // A link that drops before LINK_STABLE keeps the longest pause.
    link.up_since = Some(now);
    now += LINK_STABLE - Duration::from_secs(1);
    link.pause_before_retry(now);
    assert_eq!(link.wait_until(now), RECONNECT_LONGEST);

    // A link that stays up for LINK_STABLE starts the pauses over.
    now += RECONNECT_LONGEST;
    link.up_since = Some(now);
    now += LINK_STABLE;
    link.pause_before_retry(now);
    assert_eq!(link.wait_until(now), RECONNECT_FIRST);
}
