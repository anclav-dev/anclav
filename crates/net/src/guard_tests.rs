use super::*;
use crate::policy::Refusal;
use crate::why::Why;

fn v4(s: &str) -> Ipv4Addr {
    s.parse().unwrap()
}

const fn policy(r: Refusal) -> Why {
    Why::Policy(r)
}

#[test]
fn the_exits_own_address_is_refused_for_a_far_end_of_ours_only() {
    let guard = Guard::guest(false);
    guard.observe(IpAddr::V4(v4("203.0.113.77")));
    let ours = guard.screen(Far::Ours);
    assert_eq!(ours.check(v4("203.0.113.77")), Some(policy(Refusal::HostNetwork)));
    assert_eq!(ours.check(v4("127.0.0.1")), Some(policy(Refusal::Loopback)));
    assert_eq!(ours.check(v4("1.1.1.1")), None);
    assert!(ours.names_first());
    let elsewhere = guard.screen(Far::Elsewhere);
    assert_eq!(elsewhere.check(v4("203.0.113.77")), None);
    assert_eq!(
        elsewhere.check(v4("10.0.0.1")),
        Some(policy(Refusal::PrivateNetwork))
    );
    assert!(!elsewhere.names_first());
    assert!(
        !Guard::default().screen(Far::Ours).names_first(),
        "the app's own destinations"
    );
}

#[test]
fn only_the_latest_exit_addresses_are_kept() {
    let guard = Guard::guest(false);
    for last in 1..=6_u8 {
        guard.observe(IpAddr::V4(Ipv4Addr::new(203, 0, 113, last)));
    }
    guard.observe("2001:db8::1".parse().unwrap());
    let ours = guard.screen(Far::Ours);
    assert_eq!(ours.check(v4("203.0.113.1")), None);
    assert_eq!(ours.check(v4("203.0.113.6")), Some(policy(Refusal::HostNetwork)));
}

#[test]
fn nothing_goes_out_through_a_far_end_of_ours_before_the_exits_address_is_known() {
    let guard = Guard::guest(true);
    // The SSH server's address is known up front and refused from the start.
    guard.seed(&["198.51.100.40".parse().unwrap()]);
    let ours = guard.screen(Far::Ours);
    assert_eq!(ours.pending(), Some(Why::ExitAddressPending));
    assert_eq!(ours.check(v4("1.1.1.1")), Some(Why::ExitAddressPending));
    assert_eq!(guard.screen(Far::Elsewhere).check(v4("1.1.1.1")), None);
    guard.observe("203.0.113.9".parse().unwrap());
    let ours = guard.screen(Far::Ours);
    assert_eq!(ours.check(v4("1.1.1.1")), None);
    assert_eq!(
        ours.check(v4("198.51.100.40")),
        Some(policy(Refusal::HostNetwork))
    );
    assert_eq!(ours.check(v4("203.0.113.9")), Some(policy(Refusal::HostNetwork)));
    // The app's own destinations never wait.
    assert_eq!(Guard::default().screen(Far::Ours).pending(), None);
}

#[tokio::test]
async fn a_proxy_is_ours_when_any_address_of_its_name_is() {
    let guard = Guard::default();
    let named = Proxy::new("localhost", 1080, None).unwrap();
    let public_peer = Some("198.51.100.1".parse().unwrap());
    assert_eq!(guard.far_of(&named, public_peer).await, Far::Ours);
    let by_address = Proxy::new("198.51.100.1", 1080, None).unwrap();
    assert_eq!(guard.far_of(&by_address, None).await, Far::Elsewhere);
    let by_v6 = Proxy::new("::1", 1080, None).unwrap();
    assert_eq!(guard.far_of(&by_v6, None).await, Far::Ours);
    // A peer of ours makes it ours whatever its address says.
    let loopback_peer = Some("127.0.0.1".parse().unwrap());
    assert_eq!(guard.far_of(&by_address, loopback_peer).await, Far::Ours);
    // The Tor client's port: elsewhere, known up front.
    let tor = Proxy::new("127.0.0.1", 9050, None).unwrap().elsewhere();
    assert_eq!(guard.far_of(&tor, loopback_peer).await, Far::Elsewhere);
}

static MOVES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn moves() -> u64 {
    MOVES.load(std::sync::atomic::Ordering::Relaxed)
}

#[test]
fn another_network_closes_far_ends_of_ours_until_the_exits_address_is_found_again() {
    let guard = Guard::guest_moving(true, moves);
    guard.observe("203.0.113.9".parse().unwrap());
    assert_eq!(guard.screen(Far::Ours).pending(), None);
    assert!(!guard.awaits());
    // The lid opens on another network: its router's outside address is unknown.
    MOVES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(guard.screen(Far::Ours).pending(), Some(Why::ExitAddressPending));
    assert!(guard.awaits(), "a lookup is retried");
    guard.observe("198.51.100.77".parse().unwrap());
    let ours = guard.screen(Far::Ours);
    assert_eq!(ours.pending(), None);
    assert_eq!(
        ours.check(v4("198.51.100.77")),
        Some(policy(Refusal::HostNetwork))
    );
}

#[test]
fn an_ipv6_answer_leaves_the_gate_closed_until_an_ipv4_one_comes() {
    let guard = Guard::guest(true);
    guard.observe("2001:db8::7".parse().unwrap());
    assert_eq!(guard.screen(Far::Ours).pending(), Some(Why::ExitAddressPending));
    guard.observe("203.0.113.9".parse().unwrap());
    assert_eq!(guard.screen(Far::Ours).pending(), None);
}

#[test]
fn only_machines_with_a_far_end_of_ours_retry_their_lookups() {
    let remote = crate::Exit::Socks5(Proxy::new("198.51.100.1", 1080, None).unwrap());
    let guard = Guard::for_machine(&remote, &crate::Entry::Direct, true);
    assert!(!guard.awaits(), "a remote proxy's machine does not beacon");
    // Its far end turned out to be ours (a proxy at home): now it waits, and retries.
    assert_eq!(guard.screen(Far::Ours).pending(), Some(Why::ExitAddressPending));
    assert!(guard.awaits());
    let system = Guard::for_machine(&crate::Exit::System, &crate::Entry::Direct, true);
    assert!(system.awaits());
}

#[test]
fn ipv6_answers_are_judged_by_the_ipv4_address_they_lead_to() {
    let guard = Guard::guest(false);
    guard.observe("203.0.113.77".parse().unwrap());
    let ours = guard.screen(Far::Ours);
    for ip in [
        "::1",
        "::ffff:203.0.113.77",
        "2002:cb00:714d::1",
        "64:ff9b::1.1.1.1",
    ] {
        assert!(ours.check_v6(ip.parse().unwrap()).is_some(), "{ip}");
    }
    assert_eq!(ours.check_v6("2606:4700::1111".parse().unwrap()), None);
}

static LATER_MOVES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn later_moves() -> u64 {
    LATER_MOVES.load(std::sync::atomic::Ordering::Relaxed)
}

#[test]
fn an_answer_from_before_a_move_opens_nothing() {
    let guard = Guard::guest_moving(true, later_moves);
    let started_on = guard.moves_now();
    // The host moves while the lookup runs; its answer is the old network's address.
    LATER_MOVES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    guard.observe_from("203.0.113.9".parse().unwrap(), started_on);
    let ours = guard.screen(Far::Ours);
    assert_eq!(ours.pending(), Some(Why::ExitAddressPending));
    // A lookup started after the move opens it.
    guard.observe_from("198.51.100.5".parse().unwrap(), guard.moves_now());
    assert_eq!(guard.screen(Far::Ours).pending(), None);
}

#[tokio::test(start_paused = true)]
async fn a_connection_waits_for_the_lookup_under_way_and_goes_once_it_answers() {
    let guard = Guard::guest(true);
    let waiting = tokio::spawn({
        let guard = guard.clone();
        async move { guard.screen_known(Far::Ours).await }
    });
    tokio::time::sleep(Duration::from_secs(2)).await;
    guard.observe("203.0.113.9".parse().unwrap());
    let screen = waiting.await.unwrap();
    assert_eq!(screen.pending(), None);
    assert_eq!(
        screen.check(v4("203.0.113.9")),
        Some(policy(Refusal::HostNetwork))
    );
}

#[tokio::test(start_paused = true)]
async fn a_connection_is_refused_when_no_lookup_answers_in_time() {
    let guard = Guard::guest(true);
    let started = tokio::time::Instant::now();
    let screen = guard.screen_known(Far::Ours).await;
    assert_eq!(screen.pending(), Some(Why::ExitAddressPending));
    assert!(started.elapsed() >= HOLD);
    // A far end elsewhere never waits.
    let elsewhere = guard.screen_known(Far::Elsewhere).await;
    assert_eq!(elsewhere.pending(), None);
}

#[test]
fn seeded_bastion_addresses_are_never_evicted_by_observed_updates() {
    let guard = Guard::guest(false);
    let bastions = [
        Ipv4Addr::new(198, 51, 100, 11),
        Ipv4Addr::new(198, 51, 100, 12),
        Ipv4Addr::new(198, 51, 100, 13),
        Ipv4Addr::new(198, 51, 100, 14),
    ];
    let seeded: Vec<IpAddr> = bastions.iter().copied().map(IpAddr::V4).collect();
    guard.seed(&seeded);
    let moves_gen = guard.moves_now();
    for last in 1..=6_u8 {
        guard.observe_from(IpAddr::V4(Ipv4Addr::new(203, 0, 113, last)), moves_gen);
    }
    let ours = guard.screen(Far::Ours);
    for ip in bastions {
        assert_eq!(
            ours.check(ip),
            Some(policy(Refusal::HostNetwork)),
            "seeded bastion {ip} must never be evicted"
        );
    }
    assert_eq!(ours.check(v4("203.0.113.1")), None);
    assert_eq!(ours.check(v4("203.0.113.6")), Some(policy(Refusal::HostNetwork)));
}
