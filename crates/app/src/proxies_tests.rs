use std::net::{IpAddr, Ipv4Addr};

use anclav_domain::{Exit, ProxyCheck, ProxyKind, ProxyNames, PublicExit};
use rand::SeedableRng;
use rand::rngs::StdRng;

use super::*;
use crate::fakes::{
    FakeDisks, FakeHost, FakeImages, FakeKeys, FakeProxies, FakeRuntime, FakeStore, FakeVault,
};
use crate::machines::MachineService;
use crate::ports::{PortResult, ProxyBatchCheck};
use crate::profiles::ProfileService;

struct FakeChecker;

impl ProxyBatchCheck for FakeChecker {
    fn check_many(
        &self,
        proxies: &[(String, Exit)],
        on_result: &mut dyn FnMut(String, ProxyCheck),
    ) -> PortResult<Vec<(String, ProxyCheck)>> {
        let mut out = Vec::new();
        for (id, _) in proxies {
            let check = ProxyCheck {
                ip: Some(IpAddr::V4(Ipv4Addr::new(203, 0, 113, 10))),
                country: Some("DE".into()),
                rtt_ms: 37,
                ok: true,
                why: None,
                checked_at: 1_700_000_000,
            };
            on_result(id.clone(), check.clone());
            out.push((id.clone(), check));
        }
        Ok(out)
    }
}

fn input(host: &str, port: u16, user: Option<&str>, password: Option<&str>) -> SaveProxyInput {
    SaveProxyInput {
        name: None,
        kind: ProxyKind::Socks5,
        host: host.into(),
        port,
        user: user.map(str::to_owned),
        password: password.map(str::to_owned),
        names: ProxyNames::Proxy,
        last_check: None,
    }
}

#[test]
fn save_dedups_by_key_and_keeps_password_in_vault() {
    let proxies = FakeProxies::default();
    let profiles = FakeStore::default();
    let vault = FakeVault::default();
    let svc = ProxyLibraryService {
        proxies: &proxies,
        profiles: &profiles,
        vault: &vault,
    };
    let mut rng = StdRng::seed_from_u64(1);

    let (first, created) = svc
        .save_or_find(input("Proxy.Example", 1080, Some("alice"), Some("pw1")), &mut rng)
        .unwrap();
    assert!(created);
    assert_eq!(first.proxy.host, "proxy.example");

    let (again, created) = svc
        .save_or_find(input("proxy.example", 1080, Some("alice"), Some("pw2")), &mut rng)
        .unwrap();
    assert!(!created);
    assert_eq!(again.id, first.id);
    assert_eq!(svc.list().unwrap().len(), 1);
    let resolved = svc.resolve(&first.id).unwrap();
    let Exit::Socks5(p) = resolved else {
        unreachable!("expected socks5");
    };
    assert_eq!(p.auth().unwrap().password, "pw2");
}

#[test]
fn delete_refuses_while_referenced_and_detaches_with_secrets_when_forced() {
    let proxies = FakeProxies::default();
    let profiles = FakeStore::default();
    let vault = FakeVault::default();
    let svc = ProxyLibraryService {
        proxies: &proxies,
        profiles: &profiles,
        vault: &vault,
    };
    let prof_svc = ProfileService::new(&profiles, &FakeHost, &vault);
    let mut rng = StdRng::seed_from_u64(2);

    let p = prof_svc.create("work", &mut rng).unwrap();
    let (saved, _) = svc
        .save_or_find(input("1.2.3.4", 1080, Some("bob"), Some("s3cret")), &mut rng)
        .unwrap();
    let p = prof_svc.set_saved_exit(&p.id, &saved.id, &proxies).unwrap();
    assert_eq!(p.exit, PublicExit::Saved { id: saved.id.clone() });

    let err = svc.delete(&saved.id, false).unwrap_err();
    assert!(matches!(err, AppError::ProxyInUse { profiles, .. } if profiles == vec!["work"]));

    svc.delete(&saved.id, true).unwrap();
    assert!(svc.list().unwrap().is_empty());
    assert!(ProxyVault::get(&vault, &saved.id).unwrap().is_empty());

    let detached = prof_svc.get(&p.id).unwrap();
    assert!(matches!(detached.exit, PublicExit::Socks5(_)));
    let concrete = prof_svc.exit(&detached).unwrap();
    let Exit::Socks5(px) = concrete else {
        unreachable!("expected detached socks5");
    };
    assert_eq!(px.auth().unwrap().password, "s3cret");
}

#[test]
fn editing_a_saved_proxy_applies_on_boot_and_marks_running_machine_stale() {
    let proxies = FakeProxies::default();
    let profiles = FakeStore::default();
    let vault = FakeVault::default();
    let disks = FakeDisks::default();
    let runtime = FakeRuntime::on(&disks);
    let svc = ProxyLibraryService {
        proxies: &proxies,
        profiles: &profiles,
        vault: &vault,
    };
    let prof_svc = ProfileService::new(&profiles, &FakeHost, &vault);
    let machines = MachineService {
        store: &profiles,
        images: &FakeImages,
        disks: &disks,
        keys: &FakeKeys,
        runtime: &runtime,
        vault: &vault,
        proxies: &proxies,
        crypt: &crate::NoopLocalCrypt,
        idle: crate::IdlePolicy::default(),
    };
    let mut rng = StdRng::seed_from_u64(3);
    let p = prof_svc.create("dev", &mut rng).unwrap();
    let (saved, _) = svc
        .save_or_find(input("1.2.3.4", 1080, Some("u"), Some("pw")), &mut rng)
        .unwrap();
    prof_svc.set_saved_exit(&p.id, &saved.id, &proxies).unwrap();

    machines.start(&p.id).unwrap();
    let booted = runtime.plans().last().unwrap().network.exit.clone();
    assert!(matches!(booted, Exit::Socks5(ref px) if px.host() == "1.2.3.4"));

    let status = machines.status(&p.id).unwrap();
    let current = prof_svc.get(&p.id).unwrap();
    assert!(!machines.since_boot(&current, &status).unwrap().exit);

    // Editing the saved proxy marks the running machine as needing a restart.
    svc.update(&saved.id, input("5.6.7.8", 1081, Some("u"), None))
        .unwrap();
    assert!(machines.since_boot(&current, &status).unwrap().exit);
}

#[test]
fn bulk_import_skips_existing_duplicates_and_check_persists_results() {
    let proxies = FakeProxies::default();
    let profiles = FakeStore::default();
    let vault = FakeVault::default();
    let svc = ProxyLibraryService {
        proxies: &proxies,
        profiles: &profiles,
        vault: &vault,
    };
    let mut rng = StdRng::seed_from_u64(4);
    svc.save_or_find(input("1.1.1.1", 1080, None, None), &mut rng)
        .unwrap();

    let report = svc
        .bulk_import(
            vec![
                BulkImportItem {
                    name: None,
                    kind: ProxyKind::Socks5,
                    host: "1.1.1.1".into(),
                    port: 1080,
                    user: None,
                    password: None,
                    last_check: None,
                },
                BulkImportItem {
                    name: Some("EU".into()),
                    kind: ProxyKind::Http,
                    host: "2.2.2.2".into(),
                    port: 8080,
                    user: Some("u".into()),
                    password: Some("p".into()),
                    last_check: None,
                },
            ],
            &mut rng,
        )
        .unwrap();
    assert_eq!(report.skipped_duplicates, 1);
    assert_eq!(report.added.len(), 1);

    let mut seen = Vec::new();
    let ids = vec![report.added[0].id.clone()];
    let checked = svc
        .check_saved(&ids, &FakeChecker, &mut |id, check| seen.push((id, check.ok)))
        .unwrap();
    assert_eq!(seen, vec![(report.added[0].id.clone(), true)]);
    assert_eq!(
        checked[0].last_check.as_ref().unwrap().country.as_deref(),
        Some("DE")
    );
}

#[test]
fn update_rejects_duplicate_key_and_check_handles_missing_secret() {
    let proxies = FakeProxies::default();
    let profiles = FakeStore::default();
    let vault = FakeVault::default();
    let svc = ProxyLibraryService {
        proxies: &proxies,
        profiles: &profiles,
        vault: &vault,
    };
    let mut rng = StdRng::seed_from_u64(5);
    let (a, _) = svc
        .save_or_find(input("1.1.1.1", 1080, Some("u"), Some("pw1")), &mut rng)
        .unwrap();
    let (b, _) = svc
        .save_or_find(input("2.2.2.2", 1080, None, None), &mut rng)
        .unwrap();

    // Updating b to collide with a's ProxyKey is rejected.
    let err = svc
        .update(&b.id, input("1.1.1.1", 1080, Some("u"), Some("pw2")))
        .unwrap_err();
    assert!(matches!(err, AppError::ProxyDuplicate));

    // Deleting a's secret doesn't abort batch check for b.
    ProxyVault::set(&vault, &a.id, &ProxySecrets::default()).unwrap();
    let mut seen = Vec::new();
    let checked = svc
        .check_saved(&[a.id.clone(), b.id.clone()], &FakeChecker, &mut |id, c| {
            seen.push((id, c.ok));
        })
        .unwrap();
    assert_eq!(checked.len(), 2);
    let a_check = checked
        .iter()
        .find(|p| p.id == a.id)
        .unwrap()
        .last_check
        .as_ref()
        .unwrap();
    let b_check = checked
        .iter()
        .find(|p| p.id == b.id)
        .unwrap()
        .last_check
        .as_ref()
        .unwrap();
    assert!(!a_check.ok);
    assert_eq!(a_check.why.as_deref(), Some("proxyWantsLogin"));
    assert!(b_check.ok);
    assert!(!format!("{:?}", input("1.1.1.1", 1080, Some("u"), Some("s3cret"))).contains("s3cret"));
}
