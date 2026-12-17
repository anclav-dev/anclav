use anclav_domain::{Location, ServerId};
use rand::SeedableRng;
use rand::rngs::StdRng;

use super::*;
use crate::fakes::{FakeHost, FakeKeys, FakeRuntime, FakeStore, FakeVault};
use crate::stored::update;

/// A profile on a server, with a secret kept for it.
fn on_server(store: &FakeStore, vault: &FakeVault) -> anclav_domain::Profile {
    let svc = ProfileService::new(store, &FakeHost, vault);
    let p = svc.create("Work", &mut StdRng::seed_from_u64(3)).unwrap();
    let server = ServerId::generate(&mut StdRng::seed_from_u64(4));
    let (p, ()) = update(store, &p.id, |p| {
        p.location = Location::Server(server.clone());
        Ok(())
    })
    .unwrap();
    let key = p.vault_id.clone().unwrap();
    let secrets = ProfileSecrets {
        disk_key: Some(anclav_domain::DiskKey::generate(&mut StdRng::seed_from_u64(5))),
        ..ProfileSecrets::default()
    };
    vault.set(&key, &secrets).unwrap();
    p
}

#[test]
fn a_profile_whose_server_is_gone_is_forgotten_here_with_its_secrets() {
    let (store, vault, runtime) = (FakeStore::default(), FakeVault::default(), FakeRuntime::default());
    let p = on_server(&store, &vault);
    *runtime.status_fails.borrow_mut() = Some("the server cannot be reached".into());
    let svc = ProfileService::new(&store, &FakeHost, &vault);

    let left = svc.forget_here(&p.id, &runtime, &FakeKeys).unwrap();

    assert_eq!(Some(&left.server), p.location.server());
    assert!(!left.direct);
    assert!(store.load(&p.id).unwrap().is_none(), "gone from this computer");
    assert!(
        vault.get(p.vault_id.as_ref().unwrap()).unwrap().is_empty(),
        "its secrets went with it"
    );
}

#[test]
fn a_server_that_answers_or_a_profile_here_is_deleted_the_usual_way() {
    let (store, vault, runtime) = (FakeStore::default(), FakeVault::default(), FakeRuntime::default());
    let p = on_server(&store, &vault);
    let svc = ProfileService::new(&store, &FakeHost, &vault);
    let answers = svc.forget_here(&p.id, &runtime, &FakeKeys).unwrap_err();
    assert!(matches!(answers, AppError::ServerAnswers(_)), "{answers:?}");
    runtime.set_ready(&p.id);
    let running = svc.forget_here(&p.id, &runtime, &FakeKeys).unwrap_err();
    assert!(matches!(running, AppError::Running(_)), "{running:?}");
    assert!(store.load(&p.id).unwrap().is_some(), "nothing was removed");
    assert!(!vault.get(p.vault_id.as_ref().unwrap()).unwrap().is_empty());

    let here = svc.create("Here", &mut StdRng::seed_from_u64(6)).unwrap();
    *runtime.status_fails.borrow_mut() = Some("unreachable".into());
    let local = svc.forget_here(&here.id, &runtime, &FakeKeys).unwrap_err();
    assert!(matches!(local, AppError::NotOnServer(_)), "{local:?}");
}
