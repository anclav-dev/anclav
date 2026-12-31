use super::*;
use crate::proxies::helpers::failed_check;
use anclav_domain::ExitError;

#[test]
fn passwords_are_bound_to_the_endpoint_and_preserve_whitespace() {
    let (proxies, profiles, vault) = (FakeProxies::default(), FakeStore::default(), FakeVault::default());
    let svc = ProxyLibraryService {
        proxies: &proxies,
        profiles: &profiles,
        vault: &vault,
    };
    let mut rng = StdRng::seed_from_u64(8);
    let original = || input("a.example", 1080, Some(" user "), None);
    let (saved, _) = svc
        .save_or_find(
            SaveProxyInput {
                password: Some(" pw ".into()),
                ..original()
            },
            &mut rng,
        )
        .unwrap();
    for change in [
        SaveProxyInput {
            host: "b.example".into(),
            ..original()
        },
        SaveProxyInput {
            port: 1081,
            ..original()
        },
        SaveProxyInput {
            kind: ProxyKind::Http,
            ..original()
        },
        SaveProxyInput {
            user: Some("user".into()),
            ..original()
        },
    ] {
        assert!(matches!(
            svc.update(&saved.id, change),
            Err(AppError::ProxyExit {
                source: ExitError::PasswordMissing,
                ..
            })
        ));
    }
    svc.update(&saved.id, original()).unwrap();
    let Exit::Socks5(p) = svc.resolve(&saved.id).unwrap() else {
        unreachable!("expected a SOCKS5 proxy")
    };
    assert_eq!(p.host(), "a.example");
    assert_eq!(p.auth().unwrap().user, " user ");
    assert_eq!(p.auth().unwrap().password, " pw ");
}

#[test]
fn changing_credentials_or_dns_invalidates_past_and_in_flight_checks() {
    let (proxies, profiles, vault) = (FakeProxies::default(), FakeStore::default(), FakeVault::default());
    let svc = ProxyLibraryService {
        proxies: &proxies,
        profiles: &profiles,
        vault: &vault,
    };
    let mut rng = StdRng::seed_from_u64(9);
    let login = |pw| input("a.example", 1080, Some("alex"), pw);
    let (saved, _) = svc.save_or_find(login(Some("old")), &mut rng).unwrap();
    let check = |progress: &mut dyn FnMut(ProxyId, ProxyCheck)| {
        svc.check_saved(
            std::slice::from_ref(&saved.id),
            &CheckRoute::default(),
            &FakeChecker::default(),
            progress,
        )
        .unwrap()
    };
    assert!(check(&mut |_, _| {})[0].last_check.is_some());
    assert!(
        svc.update(&saved.id, login(Some("new")))
            .unwrap()
            .last_check
            .is_none()
    );
    check(&mut |_, _| {});
    assert!(
        svc.save_or_find(login(Some("newer")), &mut rng)
            .unwrap()
            .0
            .last_check
            .is_none()
    );
    check(&mut |_, _| {});
    assert!(
        svc.update(
            &saved.id,
            SaveProxyInput {
                names: ProxyNames::Host,
                ..login(None)
            }
        )
        .unwrap()
        .last_check
        .is_none()
    );
    assert!(
        check(&mut |id, _| {
            svc.update(
                &id,
                SaveProxyInput {
                    names: ProxyNames::Host,
                    ..login(Some("final"))
                },
            )
            .unwrap();
        })
        .is_empty()
    );
    assert!(svc.get(&saved.id).unwrap().last_check.is_none());
}

#[test]
fn bulk_password_update_requires_opt_in_and_preserves_saved_settings() {
    let (proxies, profiles, vault) = (FakeProxies::default(), FakeStore::default(), FakeVault::default());
    let svc = ProxyLibraryService {
        proxies: &proxies,
        profiles: &profiles,
        vault: &vault,
    };
    let mut rng = StdRng::seed_from_u64(10);
    let (saved, _) = svc
        .save_or_find(
            SaveProxyInput {
                name: Some("work".into()),
                names: ProxyNames::Host,
                ..input("a.example", 1080, Some("alex"), Some("wrong"))
            },
            &mut rng,
        )
        .unwrap();
    let items = || {
        vec![BulkImportItem {
            name: None,
            kind: ProxyKind::Socks5,
            host: "a.example".into(),
            port: 1080,
            user: Some("alex".into()),
            password: Some(" corrected ".into()),
            last_check: Some(failed_check("timedOut")),
        }]
    };
    assert_eq!(svc.bulk_import(items(), &mut rng).unwrap().skipped_duplicates, 1);
    assert_eq!(
        ProxyVault::get(&vault, &saved.id).unwrap().password.as_deref(),
        Some("wrong")
    );
    let result = svc.import_list(items(), true, &mut rng).unwrap();
    assert_eq!(result.updated, vec![saved.clone()]);
    assert_eq!(
        ProxyVault::get(&vault, &saved.id).unwrap().password.as_deref(),
        Some(" corrected ")
    );
}

#[test]
fn an_old_endpoint_snapshot_cannot_read_the_replacement_password() {
    let (proxies, profiles, vault) = (FakeProxies::default(), FakeStore::default(), FakeVault::default());
    let svc = ProxyLibraryService {
        proxies: &proxies,
        profiles: &profiles,
        vault: &vault,
    };
    let mut rng = StdRng::seed_from_u64(11);
    let (old, _) = svc
        .save_or_find(input("old.example", 1080, Some("user"), Some("old")), &mut rng)
        .unwrap();
    let new = svc
        .update(&old.id, input("new.example", 1080, Some("user"), Some("new")))
        .unwrap();
    assert!(crate::stored::saved_secrets(&old, &vault, &proxies).is_err());
    assert_eq!(
        crate::stored::saved_secrets(&new, &vault, &proxies)
            .unwrap()
            .password
            .as_deref(),
        Some("new")
    );
}

#[test]
fn failed_batch_restores_passwords_and_keeps_checks_for_the_old_credentials() {
    let (proxies, profiles, vault) = (FakeProxies::default(), FakeStore::default(), FakeVault::default());
    let svc = ProxyLibraryService {
        proxies: &proxies,
        profiles: &profiles,
        vault: &vault,
    };
    let mut rng = StdRng::seed_from_u64(12);
    let items = |password: &str| {
        ["a.example", "b.example"]
            .map(|host| BulkImportItem {
                name: None,
                kind: ProxyKind::Socks5,
                host: host.into(),
                port: 1080,
                user: Some("user".into()),
                password: Some(password.into()),
                last_check: Some(failed_check("timedOut")),
            })
            .to_vec()
    };
    let saved = svc.bulk_import(items("old"), &mut rng).unwrap().added;
    *vault.fail_proxy.borrow_mut() = Some(saved[1].id.clone());
    let mut replacements = items("new");
    replacements[0].last_check = None;
    assert!(svc.import_list(replacements, true, &mut rng).is_err());
    assert_eq!(svc.list().unwrap(), saved);
    for proxy in saved {
        assert_eq!(
            ProxyVault::get(&vault, &proxy.id).unwrap().password.as_deref(),
            Some("old")
        );
    }
}

#[test]
fn replace_passwords_deduplicates_duplicate_keys_in_one_batch() {
    let (proxies, profiles, vault) = (FakeProxies::default(), FakeStore::default(), FakeVault::default());
    let svc = ProxyLibraryService {
        proxies: &proxies,
        profiles: &profiles,
        vault: &vault,
    };
    let mut rng = StdRng::seed_from_u64(13);
    let (saved, _) = svc
        .save_or_find(input("dup.example", 1080, Some("user"), Some("old")), &mut rng)
        .unwrap();
    let make = |pw: &str| BulkImportItem {
        name: None,
        kind: ProxyKind::Socks5,
        host: "dup.example".into(),
        port: 1080,
        user: Some("user".into()),
        password: Some(pw.into()),
        last_check: None,
    };
    let report = svc
        .import_list(vec![make("first"), make("second")], true, &mut rng)
        .unwrap();
    assert_eq!(report.updated.len(), 1);
    assert_eq!(report.skipped_duplicates, 1);
    assert_eq!(
        ProxyVault::get(&vault, &saved.id).unwrap().password.as_deref(),
        Some("first")
    );
}
