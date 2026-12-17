//! Unit tests for fail-closed [`PinGuard`] semantics: startup gating, lookup
//! failures, dual-stack exits, `loc=XX` enrichment, rotating proxies, and live
//! re-enable.

use std::net::{IpAddr, Ipv6Addr};

use super::*;

fn v4(octets: [u8; 4], country: Option<&str>) -> Located {
    Located {
        ip: IpAddr::from(octets),
        country: country.map(str::to_owned),
        city: None,
        timezone: None,
        coords: None,
    }
}

fn v6(ip: Ipv6Addr, country: Option<&str>) -> Located {
    Located {
        ip: IpAddr::V6(ip),
        country: country.map(str::to_owned),
        city: None,
        timezone: None,
        coords: None,
    }
}

fn verified(located: Located, observations: Vec<Located>) -> Verified {
    Verified {
        cross_checked: observations.len() >= 2,
        located,
        observations,
    }
}

#[test]
fn active_pin_starts_pending_and_blocks_until_verified() {
    let mut guard = PinGuard::new(ExitPin::Country { expected: None });
    assert!(guard.is_paused());
    assert_eq!(guard.gate(), &PinGate::Pending);
    assert_eq!(guard.block_why(), Some(Why::ExitPinPending));

    // Unresolved country keeps the gate fail-closed (never opens without country).
    let none_cc = verified(v4([203, 0, 113, 7], None), vec![v4([203, 0, 113, 7], None)]);
    assert_eq!(
        guard.observe_verified(none_cc),
        &PinGate::Unverified(Why::EchoUnreadable)
    );
    assert!(guard.is_paused());

    // Enriched country (e.g. Cloudflare loc=XX + secondary JP) opens and locks JP.
    let enriched = verified(
        v4([203, 0, 113, 7], Some("JP")),
        vec![v4([203, 0, 113, 7], None), v4([203, 0, 113, 7], Some("JP"))],
    );
    assert_eq!(guard.observe_verified(enriched), &PinGate::Open);
    assert!(!guard.is_paused());
}

#[test]
fn lookup_failure_pauses_active_pin_fail_closed() {
    let mut guard = PinGuard::new(ExitPin::Ip {
        expected: Some(IpAddr::from([203, 0, 113, 7])),
    });
    let ok = verified(
        v4([203, 0, 113, 7], Some("NL")),
        vec![v4([203, 0, 113, 7], Some("NL"))],
    );
    assert_eq!(guard.observe_verified(ok), &PinGate::Open);

    // TLS MITM or blocked echo must pause fail-closed instead of bypassing the pin.
    assert_eq!(
        guard.observe_failed(Why::EchoUntrusted),
        &PinGate::Unverified(Why::EchoUntrusted)
    );
    assert!(guard.is_paused());
    assert_eq!(guard.block_why(), Some(Why::EchoUntrusted));
}

#[test]
fn dual_stack_exit_tracks_v4_and_v6_without_false_positives_and_catches_rotation() {
    let ipv6 = "2001:db8::7".parse::<Ipv6Addr>().unwrap();
    let mut guard = PinGuard::new(ExitPin::Ip { expected: None });
    let dual = verified(
        v4([203, 0, 113, 7], Some("NL")),
        vec![v6(ipv6, Some("NL")), v4([203, 0, 113, 7], Some("NL"))],
    );
    assert_eq!(guard.observe_verified(dual.clone()), &PinGate::Open);
    assert_eq!(guard.observe_verified(dual), &PinGate::Open);

    // Same-family disagreement (rotating proxy) immediately trips Mismatch.
    let rotating = verified(
        v4([203, 0, 113, 7], Some("NL")),
        vec![
            v4([203, 0, 113, 7], Some("NL")),
            v4([198, 51, 100, 9], Some("NL")),
        ],
    );
    assert_eq!(
        guard.observe_verified(rotating),
        &PinGate::Mismatch(PinMismatch {
            mode: PinMode::Ip,
            expected: "203.0.113.7".into(),
            observed: "198.51.100.9".into(),
        })
    );
}

#[test]
fn live_re_enable_from_off_gates_pending_instead_of_trusting_stale_cache() {
    let mut guard = PinGuard::new(ExitPin::Country {
        expected: Some("NL".into()),
    });
    let nl = verified(
        v4([203, 0, 113, 7], Some("NL")),
        vec![v4([203, 0, 113, 7], Some("NL"))],
    );
    assert_eq!(guard.observe_verified(nl), &PinGate::Open);

    // Disabling opens and clears cache; re-enabling must enter Pending fail-closed.
    assert_eq!(guard.set_pin(ExitPin::Off), &PinGate::Open);
    assert_eq!(
        guard.set_pin(ExitPin::Country {
            expected: Some("NL".into()),
        }),
        &PinGate::Pending
    );
    assert!(guard.is_paused());
}

#[test]
fn transient_failures_stay_fail_closed_while_pending_but_tolerate_bounded_blips_after_open() {
    let mut guard = PinGuard::new(ExitPin::Country {
        expected: Some("NL".into()),
    });
    // While Pending (never yet verified), even a single transient 429/timeout stays fail-closed.
    assert_eq!(
        guard.observe_transient_failed(Why::TimedOut),
        &PinGate::Unverified(Why::TimedOut)
    );
    assert!(guard.is_paused());

    // First valid observation opens the pin.
    let nl = verified(
        v4([203, 0, 113, 7], Some("NL")),
        vec![v4([203, 0, 113, 7], Some("NL")), v4([203, 0, 113, 7], Some("NL"))],
    );
    assert_eq!(guard.observe_verified(nl.clone()), &PinGate::Open);
    assert!(!guard.is_paused());

    // After Open, transient blips below TRANSIENT_FAILURE_LIMIT keep the gate Open (no false RST).
    for _ in 0..(TRANSIENT_FAILURE_LIMIT - 1) {
        assert_eq!(
            guard.observe_transient_failed(Why::EchoUnreadable),
            &PinGate::Open
        );
        assert!(!guard.is_paused());
    }

    // A successful verification resets the transient failure counter.
    assert_eq!(guard.observe_verified(nl), &PinGate::Open);
    assert_eq!(guard.observe_transient_failed(Why::TimedOut), &PinGate::Open);
    assert_eq!(guard.observe_transient_failed(Why::TimedOut), &PinGate::Open);

    // Reaching TRANSIENT_FAILURE_LIMIT consecutive failures trips fail-closed Unverified.
    assert_eq!(
        guard.observe_transient_failed(Why::TimedOut),
        &PinGate::Unverified(Why::TimedOut)
    );
    assert!(guard.is_paused());
}

#[test]
fn genuine_mismatch_fails_closed_immediately_and_is_not_masked_by_transient_blips() {
    let mut guard = PinGuard::new(ExitPin::Country {
        expected: Some("NL".into()),
    });
    let nl = verified(
        v4([203, 0, 113, 7], Some("NL")),
        vec![v4([203, 0, 113, 7], Some("NL"))],
    );
    assert_eq!(guard.observe_verified(nl), &PinGate::Open);

    // Single transient failure keeps Open.
    assert_eq!(
        guard.observe_transient_failed(Why::EchoUnreadable),
        &PinGate::Open
    );

    // Genuine country change trips Mismatch immediately.
    let de = verified(
        v4([198, 51, 100, 9], Some("DE")),
        vec![v4([198, 51, 100, 9], Some("DE"))],
    );
    let expected_mismatch = PinGate::Mismatch(PinMismatch {
        mode: PinMode::Country,
        expected: "NL".into(),
        observed: "DE".into(),
    });
    assert_eq!(guard.observe_verified(de), &expected_mismatch);
    assert!(guard.is_paused());

    // Subsequent transient outage preserves Mismatch instead of overwriting it.
    assert_eq!(guard.observe_transient_failed(Why::TimedOut), &expected_mismatch);
}

#[test]
fn require_reverify_returns_to_pending_and_preserves_implicit_lock() {
    let mut guard = PinGuard::new(ExitPin::Country { expected: None });
    let nl = verified(
        v4([203, 0, 113, 7], Some("NL")),
        vec![v4([203, 0, 113, 7], Some("NL"))],
    );
    assert_eq!(guard.observe_verified(nl), &PinGate::Open);

    // Circuit rotation forces Pending fail-closed without forgetting locked NL.
    assert_eq!(guard.require_reverify(), &PinGate::Pending);
    assert!(guard.is_paused());

    // A single transient failure while Pending fails closed immediately.
    assert_eq!(
        guard.observe_transient_failed(Why::TimedOut),
        &PinGate::Unverified(Why::TimedOut)
    );

    // Observing a different country trips Mismatch against the preserved lock.
    let de = verified(
        v4([198, 51, 100, 9], Some("DE")),
        vec![v4([198, 51, 100, 9], Some("DE"))],
    );
    assert_eq!(
        guard.observe_verified(de),
        &PinGate::Mismatch(PinMismatch {
            mode: PinMode::Country,
            expected: "NL".into(),
            observed: "DE".into(),
        })
    );
}
