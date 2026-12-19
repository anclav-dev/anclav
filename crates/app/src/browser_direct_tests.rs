//! Unit tests for `DirectHost` VPS browser capability probing.

use anclav_domain::{BrowserFault, Component, Location, ServerId, ServerMode};
use rand::SeedableRng;
use rand::rngs::StdRng;

use super::*;
use crate::fakes::{FakeHost, FakeImages, FakeRuntime, FakeStore, FakeVault};
use crate::profiles::ProfileService;

#[test]
fn direct_host_capability_reports_no_layer_when_runtime_probe_finds_missing_deps() {
    let (store, runtime, vault) = (FakeStore::default(), FakeRuntime::default(), FakeVault::default());
    let mut rng = StdRng::seed_from_u64(44);
    let profiles = ProfileService::new(&store, &FakeHost, &vault);
    let mut direct = profiles
        .create_with(
            "DirectVps",
            profiles.draw(&mut rng),
            profiles.new_resources(),
            Location::Server(ServerId::generate(&mut rng)),
        )
        .unwrap();
    direct.runtime_mode = ServerMode::DirectHost;
    store.save(&direct).unwrap();

    let svc = BrowserService::new(&store, &runtime, &FakeImages);
    runtime.set_ready(&direct.id);
    runtime.set_browser(Some(BrowserStatus::Failed {
        error: "Camoufox and Xvnc are not installed on this VPS.".into(),
        why: BrowserFault::NotInstalled,
    }));
    let missing_status = runtime.status(&direct.id).unwrap();

    // Browser component disabled on profile -> NotInstalled takes precedence.
    assert_eq!(
        svc.capability_with(&direct, &missing_status, None, None),
        BrowserCap::NotInstalled
    );

    // Browser component enabled + runtime probe NotInstalled -> NoLayer before launch.
    direct.components.set(Component::Browser, true);
    store.save(&direct).unwrap();
    assert_eq!(
        svc.capability_with(&direct, &missing_status, None, None),
        BrowserCap::NoLayer
    );
    // `check()` stays consistent with `capability_with()` so preflight/1-click install runs first.
    assert!(matches!(
        svc.check(&direct.id),
        Err(AppError::NoBrowser(ref pid)) if pid == &direct.id
    ));

    // Once runtime probe clears to Stopped (or fails for a runtime reason), capability is Ready.
    runtime.set_browser(Some(BrowserStatus::Stopped { closed_unused: None }));
    let ready_status = runtime.status(&direct.id).unwrap();
    assert_eq!(
        svc.capability_with(&direct, &ready_status, None, None),
        BrowserCap::Ready
    );
    svc.check(&direct.id).unwrap();
    runtime.set_browser(Some(BrowserStatus::Failed {
        error: "Xvnc exited early".into(),
        why: BrowserFault::Failed,
    }));
    let failed_status = runtime.status(&direct.id).unwrap();
    assert_eq!(
        svc.capability_with(&direct, &failed_status, None, None),
        BrowserCap::Ready
    );
}
