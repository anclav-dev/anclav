//! The person's fonts of the system a profile's browser claims, as a machine
//! boots with them (ADR 0013).

use anclav_domain::{
    BrowserChange, BrowserOs, BrowserPersona, Component, FontSystem, HostBuildMode, Setting,
};

use crate::FontsService;
use crate::boot::IdlePolicy;
use crate::fakes::{FakeDisks, FakeHost, FakeImages, FakeKeys, FakeRuntime, FakeStore, FakeVault};
use crate::machines::MachineService;
use crate::ports::{MachineRuntime, ProfileStore};
use crate::profiles::ProfileService;
use rand::SeedableRng;
use rand::rngs::StdRng;

#[test]
fn a_windows_persona_boots_with_the_taken_fonts_and_a_change_waits_for_a_restart() {
    let (store, disks, vault) = (FakeStore::default(), FakeDisks::default(), FakeVault::default());
    let runtime = FakeRuntime::on(&disks);
    let svc = MachineService {
        store: &store,
        images: &FakeImages,
        disks: &disks,
        keys: &FakeKeys,
        runtime: &runtime,
        vault: &vault,
        proxies: &crate::NoProxies,
        crypt: &crate::NoopLocalCrypt,
        idle: IdlePolicy::default(),
    };
    let mut p = ProfileService::new(&store, &FakeHost, &vault)
        .create("Work", &mut StdRng::seed_from_u64(10))
        .unwrap();
    p.components.set(Component::Browser, true);
    let windows = BrowserChange::Os(Setting::Custom(BrowserOs::Windows));
    p.browser = Some(
        BrowserPersona::new((1920, 1080), 1)
            .unwrap()
            .changed(windows)
            .unwrap(),
    );
    store.save(&p).unwrap();
    // No fonts taken: none attached.
    svc.start(&p.id).unwrap();
    assert_eq!(runtime.plans().last().unwrap().browser_fonts, None);
    assert_eq!(store.state(&p.id).unwrap().fonts, None);
    // Taken while it runs: they wait for the next boot.
    disks
        .font_files
        .borrow_mut()
        .push(("segoeui.ttf".into(), vec!["Segoe UI".into()]));
    FontsService::new(&disks)
        .take(FontSystem::Windows, &["/f".into()])
        .unwrap();
    let running = runtime.status(&p.id).unwrap();
    assert!(svc.since_boot(&p, &running).unwrap().fonts);
    runtime.stop(&p.id, std::time::Duration::from_secs(10)).unwrap();
    svc.start(&p.id).unwrap();
    let plan = runtime.plans().pop().unwrap();
    assert_eq!(plan.browser_fonts, Some("/fonts/windows.iso".into()));
    assert_eq!(store.state(&p.id).unwrap().fonts, Some(FontSystem::Windows));
    let running = runtime.status(&p.id).unwrap();
    assert!(!svc.since_boot(&p, &running).unwrap().any());
}

fn sample_host_build_plan(profile: &anclav_domain::Profile) -> crate::boot::HostBuildPlan {
    crate::boot::HostBuildPlan {
        enabled: profile.host_build_mode.is_enabled(),
        mode: profile.host_build_mode,
        profile_id: profile.id.to_string(),
        enabled_tools: Vec::new(),
        read_roots: Vec::new(),
        permissions_path: "/tmp/anclav-test/permissions.json".into(),
        projects: std::collections::BTreeMap::new(),
        trust_store_path: "/tmp/anclav-test/host-build-trust.json".into(),
        anclav_home: "/tmp/anclav-test".into(),
        scratch_root: "/tmp/anclav-host-build-test".into(),
        host_home: "/Users/test".into(),
        host_username: "test".into(),
        host_hostname: "test-host".into(),
        extra_readonly_roots: Vec::new(),
        developer_dir: None,
        cargo_home_readonly: None,
        rustup_home_readonly: None,
        tool_search_path: None,
    }
}

#[test]
fn set_host_build_enabled_persists_for_local_and_server_profiles() {
    let (store, vault) = (FakeStore::default(), FakeVault::default());
    let profiles = ProfileService::new(&store, &FakeHost, &vault);
    let mut rng = StdRng::seed_from_u64(42);
    let local = profiles.create("Local", &mut rng).unwrap();
    assert_eq!(local.host_build_mode, HostBuildMode::Off);

    let restricted = profiles.set_host_build_enabled(&local.id, true).unwrap();
    assert_eq!(restricted.host_build_mode, HostBuildMode::Restricted);
    assert_eq!(
        profiles.get(&local.id).unwrap().host_build_mode,
        HostBuildMode::Restricted
    );

    let full = profiles
        .set_host_build_mode(&local.id, HostBuildMode::Full)
        .unwrap();
    assert_eq!(full.host_build_mode, HostBuildMode::Full);
    assert_eq!(
        profiles.get(&local.id).unwrap().host_build_mode,
        HostBuildMode::Full
    );

    let disabled = profiles.set_host_build_enabled(&local.id, false).unwrap();
    assert_eq!(disabled.host_build_mode, HostBuildMode::Off);
    assert_eq!(
        profiles.get(&local.id).unwrap().host_build_mode,
        HostBuildMode::Off
    );

    let server_id = anclav_domain::ServerId::generate(&mut rng);
    let device = profiles.draw(&mut rng);
    let remote = profiles
        .create_with(
            "Remote",
            device,
            profiles.new_resources(),
            anclav_domain::Location::Server(server_id),
        )
        .unwrap();
    let remote_enabled = profiles.set_host_build_enabled(&remote.id, true).unwrap();
    assert_eq!(remote_enabled.host_build_mode, HostBuildMode::Restricted);
}

#[test]
fn host_build_plan_attaches_only_for_enabled_local_run_boots_and_tracks_since_boot() {
    let (store, disks, vault) = (FakeStore::default(), FakeDisks::default(), FakeVault::default());
    let runtime = FakeRuntime::on(&disks);
    let svc = MachineService {
        store: &store,
        images: &FakeImages,
        disks: &disks,
        keys: &FakeKeys,
        runtime: &runtime,
        vault: &vault,
        proxies: &crate::NoProxies,
        crypt: &crate::NoopLocalCrypt,
        idle: IdlePolicy::default(),
    };
    let profiles = ProfileService::new(&store, &FakeHost, &vault);
    let mut rng = StdRng::seed_from_u64(77);
    let p = profiles.create("Builder", &mut rng).unwrap();
    let provider = |prof: &anclav_domain::Profile| Ok(Some(sample_host_build_plan(prof)));
    let start = |id: &anclav_domain::ProfileId| {
        svc.start_with_host_build(
            id,
            &anclav_domain::EntryRoute::Off,
            &crate::NoEntryTunnel,
            Some(&provider),
        )
        .unwrap()
    };

    // Disabled by default: neither Provision nor Run carries a HostBuildPlan.
    start(&p.id);
    assert!(runtime.plans().iter().all(|plan| plan.host_build.is_none()));
    assert_eq!(
        store.state(&p.id).unwrap().host_build_mode,
        Some(HostBuildMode::Off)
    );

    // Switching Off -> Restricted while running surfaces SinceBoot::host_build and SinceBoot::any().
    let updated = profiles.set_host_build_enabled(&p.id, true).unwrap();
    let running = runtime.status(&p.id).unwrap();
    let since = svc.since_boot(&updated, &running).unwrap();
    assert!(since.host_build && since.any());

    // Restarting attaches HostBuildPlan on BootMode::Run and clears SinceBoot.
    runtime.stop(&p.id, std::time::Duration::from_secs(10)).unwrap();
    start(&p.id);
    let run_plan = runtime.plans().pop().unwrap();
    assert_eq!(run_plan.mode, crate::BootMode::Run);
    assert_eq!(
        run_plan.host_build.as_ref().map(|h| h.mode),
        Some(HostBuildMode::Restricted)
    );
    assert_eq!(
        store.state(&p.id).unwrap().host_build_mode,
        Some(HostBuildMode::Restricted)
    );
    let running = runtime.status(&p.id).unwrap();
    assert!(!svc.since_boot(&updated, &running).unwrap().any());

    // Switching Restricted -> Full and back to Off while running surfaces SinceBoot::host_build.
    let full = profiles.set_host_build_mode(&p.id, HostBuildMode::Full).unwrap();
    let since_full = svc.since_boot(&full, &running).unwrap();
    assert!(since_full.host_build && since_full.any());
    let disabled = profiles.set_host_build_enabled(&p.id, false).unwrap();
    let since = svc.since_boot(&disabled, &running).unwrap();
    assert!(since.host_build && since.any());

    // Fresh profile with host_build_mode = Full before first boot: Provision never gets it, Run does.
    runtime.stop(&p.id, std::time::Duration::from_secs(10)).unwrap();
    let fresh = profiles.create("FreshBuilder", &mut rng).unwrap();
    profiles
        .set_host_build_mode(&fresh.id, HostBuildMode::Full)
        .unwrap();
    let before_count = runtime.plans().len();
    start(&fresh.id);
    let fresh_plans = runtime.plans();
    let new_plans = &fresh_plans[before_count..];
    assert_eq!(new_plans.len(), 2);
    assert_eq!(new_plans[0].mode, crate::BootMode::Provision);
    assert!(new_plans[0].host_build.is_none());
    assert_eq!(new_plans[1].mode, crate::BootMode::Run);
    assert_eq!(
        new_plans[1].host_build.as_ref().map(|h| h.mode),
        Some(HostBuildMode::Full)
    );

    // Remote profile with enabled host_build_mode attaches HostBuildPlan on Run boots (ADR 0038).
    runtime
        .stop(&fresh.id, std::time::Duration::from_secs(10))
        .unwrap();
    let server_id = anclav_domain::ServerId::generate(&mut rng);
    let remote = profiles
        .create_with(
            "RemoteBuilder",
            profiles.draw(&mut rng),
            profiles.new_resources(),
            anclav_domain::Location::Server(server_id),
        )
        .unwrap();
    profiles
        .set_host_build_mode(&remote.id, HostBuildMode::Full)
        .unwrap();
    start(&remote.id);
    let last_hb = runtime.plans().pop().unwrap().host_build.map(|h| h.mode);
    assert_eq!(last_hb, Some(HostBuildMode::Full));
}

struct DynamicOverrideImages {
    browser_version: std::cell::RefCell<Option<String>>,
    override_state: std::cell::RefCell<Option<crate::BrowserOverride>>,
}

impl crate::ports::ImageCatalog for DynamicOverrideImages {
    fn current(&self) -> crate::ports::PortResult<Option<crate::ports::BaseImage>> {
        Ok(Some(crate::fakes::fake_image("img-browser")))
    }

    fn get(&self, id: &str) -> crate::ports::PortResult<crate::ports::BaseImage> {
        Ok(crate::fakes::fake_image(id))
    }

    fn current_browser_version(&self) -> crate::ports::PortResult<Option<String>> {
        Ok(self.browser_version.borrow().clone())
    }

    fn browser_override(&self) -> crate::ports::PortResult<Option<crate::BrowserOverride>> {
        Ok(self.override_state.borrow().clone())
    }
}

#[test]
fn browser_override_attaches_only_when_newer_and_tracks_since_boot() {
    let (store, disks, vault) = (FakeStore::default(), FakeDisks::default(), FakeVault::default());
    let runtime = FakeRuntime::on(&disks);
    let images = DynamicOverrideImages {
        browser_version: std::cell::RefCell::new(Some("v159.0-beta.43".into())),
        override_state: std::cell::RefCell::new(None),
    };
    let svc = MachineService {
        store: &store,
        images: &images,
        disks: &disks,
        keys: &FakeKeys,
        runtime: &runtime,
        vault: &vault,
        proxies: &crate::NoProxies,
        crypt: &crate::NoopLocalCrypt,
        idle: IdlePolicy::default(),
    };
    let profiles = ProfileService::new(&store, &FakeHost, &vault);
    let mut rng = StdRng::seed_from_u64(99);

    let mut with_browser = profiles.create("WithBrowser", &mut rng).unwrap();
    with_browser.components.set(Component::Browser, true);
    store.save(&with_browser).unwrap();

    let no_browser = profiles.create("NoBrowser", &mut rng).unwrap();

    let server_id = anclav_domain::ServerId::generate(&mut rng);
    let mut remote_browser = profiles
        .create_with(
            "RemoteBrowser",
            profiles.draw(&mut rng),
            profiles.new_resources(),
            anclav_domain::Location::Server(server_id),
        )
        .unwrap();
    remote_browser.components.set(Component::Browser, true);
    store.save(&remote_browser).unwrap();

    // Start all three with no override installed.
    for p in [&with_browser, &no_browser, &remote_browser] {
        svc.start(&p.id).unwrap();
        assert_eq!(runtime.plans().last().unwrap().browser_override, None);
        assert_eq!(store.state(&p.id).unwrap().browser_override, None);
    }

    // Equal/older override never activates and never triggers SinceBoot.
    *images.override_state.borrow_mut() = Some(crate::BrowserOverride {
        tag: "v159.0-beta.43".into(),
        sha256: "0".repeat(64),
        disk: "/override/old.iso".into(),
    });
    let browser_status = runtime.status(&with_browser.id).unwrap();
    assert!(
        !svc.since_boot(&with_browser, &browser_status)
            .unwrap()
            .browser_override
    );

    // Strictly newer override triggers SinceBoot ONLY on the local browser VM.
    let sha_v44 = "a".repeat(64);
    *images.override_state.borrow_mut() = Some(crate::BrowserOverride {
        tag: "v159.0-beta.44".into(),
        sha256: sha_v44.clone(),
        disk: "/override/camoufox-override.iso".into(),
    });
    let sb = svc.since_boot(&with_browser, &browser_status).unwrap();
    assert!(sb.browser_override);
    assert!(sb.any());
    let plain_status = runtime.status(&no_browser.id).unwrap();
    assert!(
        !svc.since_boot(&no_browser, &plain_status)
            .unwrap()
            .browser_override
    );
    let remote_status = runtime.status(&remote_browser.id).unwrap();
    assert!(
        !svc.since_boot(&remote_browser, &remote_status)
            .unwrap()
            .browser_override
    );

    // Restarting local browser VM attaches the ISO, records sha256, and clears SinceBoot.
    runtime
        .stop(&with_browser.id, std::time::Duration::from_secs(10))
        .unwrap();
    svc.start(&with_browser.id).unwrap();
    assert_eq!(
        runtime.plans().last().unwrap().browser_override,
        Some("/override/camoufox-override.iso".into())
    );
    assert_eq!(
        store.state(&with_browser.id).unwrap().browser_override.as_deref(),
        Some(sha_v44.as_str())
    );
    let browser_status = runtime.status(&with_browser.id).unwrap();
    assert!(!svc.since_boot(&with_browser, &browser_status).unwrap().any());

    // Installing an even newer override while running flips SinceBoot::browser_override again.
    *images.override_state.borrow_mut() = Some(crate::BrowserOverride {
        tag: "v159.0-beta.45".into(),
        sha256: "b".repeat(64),
        disk: "/override/camoufox-override.iso".into(),
    });
    assert!(
        svc.since_boot(&with_browser, &browser_status)
            .unwrap()
            .browser_override
    );
}

#[test]
fn direct_host_profile_never_reports_changed_since_boot_without_state_json() {
    let (store, vault) = (FakeStore::default(), FakeVault::default());
    let profiles = ProfileService::new(&store, &FakeHost, &vault);
    let mut rng = StdRng::seed_from_u64(123);
    let server_id = anclav_domain::ServerId::generate(&mut rng);
    let mut direct = profiles
        .create_with(
            "DirectVps",
            profiles.draw(&mut rng),
            profiles.new_resources(),
            anclav_domain::Location::Server(server_id),
        )
        .unwrap();
    direct.runtime_mode = anclav_domain::ServerMode::DirectHost;
    direct.persona_enabled = false;
    let runtime = FakeRuntime::default();
    runtime.set_ready(&direct.id);
    let running = runtime.status(&direct.id).unwrap();
    let changed = crate::SinceBoot::of(&direct, &running, &crate::ports::MachineState::default());
    assert!(!changed.any(), "DirectHost must never report stale: {changed:?}");
}
