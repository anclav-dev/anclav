//! Tests for resetting stale fail-closed exit pins when a profile's exit changes.

use super::*;
use crate::fakes::{FakeHost, FakeProxies, FakeStore, FakeVault};
use anclav_domain::{ProxyKind, ProxyNames, PublicProxy, SavedProxy};
use rand::SeedableRng;
use rand::rngs::StdRng;

fn sample_saved_proxy(rng: &mut impl Rng, host: &str) -> SavedProxy {
    SavedProxy {
        id: ProxyId::generate(rng),
        name: None,
        kind: ProxyKind::Socks5,
        proxy: PublicProxy {
            host: host.into(),
            port: 1080,
            user: None,
            names: ProxyNames::Proxy,
        },
        last_check: None,
    }
}

#[test]
fn changing_exit_clears_stale_pin_expected_and_none_turns_pin_off() {
    let (store, vault) = (FakeStore::default(), FakeVault::default());
    let svc = ProfileService::new(&store, &FakeHost, &vault);
    let p = svc.create("Pinned", &mut StdRng::seed_from_u64(11)).unwrap();

    let exit_a: Exit = "socks5://10.0.0.1:1080".parse().unwrap();
    svc.set_exit(&p.id, &exit_a).unwrap();
    svc.set_exit_pin(
        &p.id,
        ExitPin::Ip {
            expected: Some("203.0.113.1".into()),
        },
    )
    .unwrap();

    // Switching to another proxy preserves mode (Ip) but clears stale expected.
    let exit_b: Exit = "socks5://10.0.0.2:1080".parse().unwrap();
    let updated = svc.set_exit(&p.id, &exit_b).unwrap();
    assert_eq!(updated.exit_pin, ExitPin::Ip { expected: None });

    // Re-pin by country, then switch to Exit::None -> resets pin to Off.
    svc.set_exit_pin(
        &p.id,
        ExitPin::Country {
            expected: Some("DE".into()),
        },
    )
    .unwrap();
    let cleared = svc.set_exit(&p.id, &Exit::None).unwrap();
    assert_eq!(cleared.exit_pin, ExitPin::Off);
}

#[test]
fn resaving_same_exit_keeps_pin_expected_intact() {
    let (store, vault) = (FakeStore::default(), FakeVault::default());
    let svc = ProfileService::new(&store, &FakeHost, &vault);
    let p = svc.create("SameExit", &mut StdRng::seed_from_u64(12)).unwrap();

    let exit_v1: Exit = "http://alice:oldpw@proxy.example:3128".parse().unwrap();
    svc.set_exit(&p.id, &exit_v1).unwrap();
    let pin = ExitPin::Country {
        expected: Some("NL".into()),
    };
    svc.set_exit_pin(&p.id, pin.clone()).unwrap();

    // Rotating only the password keeps the same PublicExit -> pin expected stays.
    let exit_v2: Exit = "http://alice:newpw@proxy.example:3128".parse().unwrap();
    let updated = svc.set_exit(&p.id, &exit_v2).unwrap();
    assert_eq!(updated.exit_pin, pin);
}

#[test]
fn switching_saved_proxy_clears_pin_expected_and_rebinding_same_keeps_it() {
    let (store, vault, proxies) = (FakeStore::default(), FakeVault::default(), FakeProxies::default());
    let svc = ProfileService::new(&store, &FakeHost, &vault);
    let mut rng = StdRng::seed_from_u64(13);
    let p = svc.create("SavedPin", &mut rng).unwrap();

    let pa = sample_saved_proxy(&mut rng, "10.0.0.10");
    let pb = sample_saved_proxy(&mut rng, "10.0.0.20");
    proxies.save(&pa).unwrap();
    proxies.save(&pb).unwrap();

    svc.set_saved_exit(&p.id, &pa.id, &proxies).unwrap();
    let pin = ExitPin::Ip {
        expected: Some("198.51.100.10".into()),
    };
    svc.set_exit_pin(&p.id, pin.clone()).unwrap();

    // Re-binding the exact same saved proxy keeps expected intact.
    let same = svc.set_saved_exit(&p.id, &pa.id, &proxies).unwrap();
    assert_eq!(same.exit_pin, pin);

    // Switching to another saved proxy keeps mode but clears expected.
    let switched = svc.set_saved_exit(&p.id, &pb.id, &proxies).unwrap();
    assert_eq!(switched.exit_pin, ExitPin::Ip { expected: None });
}
