#![allow(clippy::panic, reason = "a test fails by panicking")]

use anclav_domain::{BrowserChange, BrowserFinding, ClearKind, CookieFormat, Finding, SCREENS, Setting};
use rand::SeedableRng;
use rand::rngs::StdRng;

use super::*;
use crate::fakes::{FakeDisks, FakeHost, FakeImages, FakeKeys, FakeRuntime, FakeStore, FakeVault, running};
use crate::machines::MachineService;
use crate::ports::BaseImage;
use crate::profiles::ProfileService;

/// A new profile with the browser installed.
pub(crate) fn made(store: &FakeStore) -> Profile {
    let p = ProfileService::new(store, &FakeHost, &FakeVault::default())
        .create("Work", &mut StdRng::seed_from_u64(1))
        .unwrap();
    BrowserService::new(store, &FakeRuntime::default(), &FakeImages)
        .set_installed(&p.id, true, false)
        .unwrap()
}

#[test]
fn a_machine_on_an_older_vmm_is_restarted_before_its_browser_opens() {
    let (store, runtime) = (FakeStore::default(), FakeRuntime::default());
    let p = made(&store);
    runtime.set_ready(&p.id);
    *runtime.outdated.borrow_mut() = true;
    let svc = BrowserService::new(&store, &runtime, &FakeImages);
    let err = svc.open(&p.id, None, &mut StdRng::seed_from_u64(2)).unwrap_err();
    assert!(matches!(err, AppError::MachineOutdated(_)), "{err}");
    assert_eq!(runtime.last_browser(&p.id), None, "nothing was asked of it");
}

#[test]
fn a_stopped_machine_has_no_browser_to_open() {
    let (store, runtime) = (FakeStore::default(), FakeRuntime::default());
    let p = made(&store);
    let svc = BrowserService::new(&store, &runtime, &FakeImages);
    let err = svc.open(&p.id, None, &mut StdRng::seed_from_u64(2)).unwrap_err();
    assert!(matches!(err, AppError::NotRunning(_)), "{err}");
}

#[test]
fn the_browser_opens_with_the_profiles_device_and_an_old_profile_gets_one_once() {
    let (store, runtime) = (FakeStore::default(), FakeRuntime::default());
    let mut p = made(&store);
    p.browser = None;
    store.save(&p).unwrap();
    runtime.set_ready(&p.id);
    let svc = BrowserService::new(&store, &runtime, &FakeImages);
    let url = BrowserPage::Web(BrowserUrl::try_from("https://claude.ai/login".to_owned()).unwrap());
    svc.open(&p.id, Some(url.clone()), &mut StdRng::seed_from_u64(2))
        .unwrap();
    let kept = store.load(&p.id).unwrap().unwrap().browser.unwrap();
    let Some(BrowserRequest::Open {
        config,
        prefs,
        screen,
        url: asked,
        fonts,
        font_disk,
        udp,
        tab_discard_minutes,
        ..
    }) = runtime.last_browser(&p.id)
    else {
        panic!("no open");
    };
    let g = kept.geometry();
    assert!(!udp, "default profile has no WireGuard exit");
    assert_eq!(tab_discard_minutes, 0);
    assert_eq!((screen, asked), (g.outer, Some(url)));
    assert!(screen.0 <= g.avail.0 && screen.1 <= g.avail.1);
    assert_eq!((fonts, font_disk), (None, false), "Linux: the layer's fonts");
    assert!(config.contains("\"navigator.hardwareConcurrency\""));
    assert!(
        prefs.contains("user_pref(\"browser.startup.page\", 3);"),
        "{prefs}"
    );
    assert!(
        prefs.contains("user_pref(\"browser.tabs.closeWindowWithLastTab\", false);"),
        "{prefs}"
    );
    assert_eq!(
        store.state(&p.id).unwrap().browser,
        Some(kept.clone()),
        "what it started with"
    );
    svc.open(&p.id, None, &mut StdRng::seed_from_u64(3)).unwrap();
    assert_eq!(
        store.load(&p.id).unwrap().unwrap().browser,
        Some(kept),
        "drawn once"
    );
    svc.close(&p.id).unwrap();
    assert_eq!(runtime.last_browser(&p.id), Some(BrowserRequest::Close));
}

#[test]
fn a_setting_is_kept_and_waits_for_the_browsers_next_start() {
    let (store, runtime) = (FakeStore::default(), FakeRuntime::default());
    let p = made(&store);
    runtime.set_ready(&p.id);
    let svc = BrowserService::new(&store, &runtime, &FakeImages);
    let mut rng = StdRng::seed_from_u64(2);
    svc.open(&p.id, None, &mut rng).unwrap();
    runtime.set_browser(Some(running(1)));
    assert!(!svc.changed_since_start(&p.id).unwrap());
    let before = p.browser.clone().unwrap();
    let other = *SCREENS.iter().find(|s| **s != before.screen()).unwrap();
    let changed = svc.change(&p.id, BrowserChange::Screen(other), &mut rng).unwrap();
    assert_eq!(changed.browser.as_ref().unwrap().screen(), other);
    assert!(svc.changed_since_start(&p.id).unwrap());
    assert_eq!(
        svc.open(&p.id, None, &mut rng).unwrap(),
        before.geometry(),
        "a running browser's window is the one it started with"
    );
    let renewed = svc.new_fingerprint(&p.id, &mut rng).unwrap().browser.unwrap();
    assert_ne!(renewed.seed(), changed.browser.unwrap().seed());
    assert!(
        svc.change(&p.id, BrowserChange::Screen((1000, 1000)), &mut rng)
            .is_err()
    );
}

#[test]
fn more_cores_than_the_machine_has_are_refused_and_nothing_is_saved() {
    let (store, runtime) = (FakeStore::default(), FakeRuntime::default());
    let p = made(&store);
    let svc = BrowserService::new(&store, &runtime, &FakeImages);
    let mut rng = StdRng::seed_from_u64(2);
    let too_many = Setting::Custom(p.resources.cores + 1);
    let err = svc
        .change(&p.id, BrowserChange::Cores(too_many), &mut rng)
        .unwrap_err();
    let AppError::BrowserBlocked(BrowserFinding { finding, .. }) = err else {
        panic!("{err}");
    };
    assert_eq!(
        finding,
        Finding::CoresAboveMachine {
            machine: p.resources.cores
        }
    );
    assert_eq!(store.load(&p.id).unwrap().unwrap().browser, p.browser);
    svc.change(&p.id, BrowserChange::Dnt(true), &mut rng).unwrap();
}

#[test]
fn cookies_go_out_to_a_file_and_back_in_and_only_with_the_browser_closed() {
    let (store, runtime) = (FakeStore::default(), FakeRuntime::default());
    let p = made(&store);
    let svc = BrowserService::new(&store, &runtime, &FakeImages);
    let file = ".example.com\tTRUE\t/\tTRUE\t1893456000\tsid\tsecret\nbad\n";
    assert!(matches!(
        svc.import_cookies(&p.id, file),
        Err(AppError::NotRunning(_))
    ));
    runtime.set_ready(&p.id);
    let imported = svc.import_cookies(&p.id, file).unwrap();
    assert_eq!((imported.cookies, imported.dropped), (1, 1));
    let out = svc.export_cookies(&p.id, CookieFormat::Netscape).unwrap();
    assert_eq!(out.cookies, 1);
    assert!(out.text.contains("\tsid\tsecret"));
    assert!(!format!("{out:?}").contains("secret"), "never shown");
    svc.clear_data(&p.id, &ClearKind::ALL).unwrap();
    assert_eq!(svc.export_cookies(&p.id, CookieFormat::Json).unwrap().cookies, 0);
    svc.import_cookies(&p.id, file).unwrap();
    runtime.set_browser(Some(running(1)));
    assert_eq!(
        svc.export_cookies(&p.id, CookieFormat::Json).unwrap().cookies,
        1,
        "read-only cookie export works even while the browser is running"
    );
    assert!(matches!(
        svc.clear_data(&p.id, &[ClearKind::Cache]),
        Err(AppError::BrowserOpen(_))
    ));
    assert!(matches!(
        svc.import_cookies(&p.id, "nothing"),
        Err(AppError::Cookies(_))
    ));
}

/// Images from before the browser: none carries its layer.
struct ImagesWithoutBrowser;

impl ImageCatalog for ImagesWithoutBrowser {
    fn current(&self) -> crate::ports::PortResult<Option<BaseImage>> {
        let mut image = FakeImages.current()?;
        if let Some(i) = image.as_mut() {
            i.browser_layer = None;
        }
        Ok(image)
    }
    fn get(&self, _: &str) -> crate::ports::PortResult<BaseImage> {
        Ok(self.current()?.unwrap())
    }
}

/// The image a machine was made from, before images had a system or a
/// browser, and a current one that has both.
struct OldDiskNewImage;

impl ImageCatalog for OldDiskNewImage {
    fn current(&self) -> crate::ports::PortResult<Option<BaseImage>> {
        FakeImages.current()
    }
    fn get(&self, id: &str) -> crate::ports::PortResult<BaseImage> {
        let image = FakeImages.get(id)?;
        Ok(if id == "old" {
            BaseImage {
                system_layer: None,
                browser_layer: None,
                guest_protocol: None,
                ..image
            }
        } else {
            image
        })
    }
}

#[test]
fn a_stopped_machine_made_from_an_old_image_starts_on_the_current_one_and_its_browser_opens() {
    let (store, disks, vault) = (FakeStore::default(), FakeDisks::default(), FakeVault::default());
    let runtime = FakeRuntime::on(&disks);
    let p = made(&store);
    let mut state = store.state(&p.id).unwrap();
    state.image = Some("old".into());
    store.set_state(&p.id, &state).unwrap();
    let browser = BrowserService::new(&store, &runtime, &OldDiskNewImage);
    browser.check(&p.id).unwrap();
    let machines = MachineService {
        store: &store,
        images: &OldDiskNewImage,
        disks: &disks,
        keys: &FakeKeys,
        runtime: &runtime,
        vault: &vault,
        proxies: &crate::NoProxies,
        crypt: &crate::NoopLocalCrypt,
        idle: crate::IdlePolicy::default(),
    };
    machines.start(&p.id).unwrap();
    browser.open(&p.id, None, &mut StdRng::seed_from_u64(2)).unwrap();
    assert!(matches!(
        runtime.last_browser(&p.id),
        Some(BrowserRequest::Open { .. })
    ));
}

#[test]
fn a_machine_from_an_image_without_the_browser_says_so_before_it_starts() {
    let (store, runtime) = (FakeStore::default(), FakeRuntime::default());
    let p = made(&store);
    let old = BrowserService::new(&store, &runtime, &ImagesWithoutBrowser);
    assert!(matches!(old.check(&p.id), Err(AppError::NoBrowser(_))));
    runtime.set_ready(&p.id);
    let err = old.open(&p.id, None, &mut StdRng::seed_from_u64(2)).unwrap_err();
    assert!(matches!(err, AppError::NoBrowser(_)), "{err}");
    assert_eq!(runtime.last_browser(&p.id), None, "nothing asked of the machine");
    let new = BrowserService::new(&store, &runtime, &FakeImages);
    new.check(&p.id).unwrap();
}

#[test]
fn browser_cap_matches_every_location_layer_component_and_boot_state() {
    let store = FakeStore::default();
    let mut p = ProfileService::new(&store, &FakeHost, &FakeVault::default())
        .create("Work", &mut StdRng::seed_from_u64(9))
        .unwrap();
    let empty = Components::default();
    let mut with_browser = Components::default();
    with_browser.set(Component::Browser, true);

    // Local profile without browser component.
    assert_eq!(browser_cap(&p, false, None, true), BrowserCap::NotInstalled);
    assert_eq!(
        browser_cap(&p, true, Some(&empty), true),
        BrowserCap::NotInstalled
    );
    assert_eq!(browser_cap(&p, false, None, false), BrowserCap::NoLayer);

    // Browser component enabled.
    p.components.set(Component::Browser, true);
    assert_eq!(browser_cap(&p, false, None, true), BrowserCap::Ready);
    assert_eq!(browser_cap(&p, false, None, false), BrowserCap::NoLayer);
    assert_eq!(
        browser_cap(&p, true, Some(&empty), true),
        BrowserCap::NeedsRestart
    );
    assert_eq!(
        browser_cap(&p, true, Some(&with_browser), true),
        BrowserCap::Ready
    );
    // Pre-components boot state (components = None) already had the browser.
    assert_eq!(browser_cap(&p, true, None, true), BrowserCap::Ready);

    // Remote server profile follows the exact same layer/component/boot rules.
    p.location =
        anclav_domain::Location::Server(anclav_domain::ServerId::generate(&mut StdRng::seed_from_u64(11)));
    assert_eq!(
        browser_cap(&p, true, Some(&with_browser), true),
        BrowserCap::Ready
    );
    assert_eq!(
        browser_cap(&p, true, Some(&empty), true),
        BrowserCap::NeedsRestart
    );
    assert_eq!(browser_cap(&p, false, None, false), BrowserCap::NoLayer);
    p.components.set(Component::Browser, false);
    assert_eq!(browser_cap(&p, false, None, true), BrowserCap::NotInstalled);
}

#[test]
fn capability_service_reads_booted_state_and_image_layers() {
    let (store, runtime) = (FakeStore::default(), FakeRuntime::default());
    let p = ProfileService::new(&store, &FakeHost, &FakeVault::default())
        .create("Work", &mut StdRng::seed_from_u64(10))
        .unwrap();
    let svc = BrowserService::new(&store, &runtime, &FakeImages);
    let stopped = runtime.status(&p.id).unwrap();
    assert_eq!(svc.capability(&p, &stopped), BrowserCap::NotInstalled);

    let p = svc.set_installed(&p.id, true, false).unwrap();
    assert_eq!(svc.capability(&p, &stopped), BrowserCap::Ready);

    // Running machine booted without browser component needs a restart.
    let mut state = store.state(&p.id).unwrap();
    state.components = Some(Components::default());
    store.set_state(&p.id, &state).unwrap();
    runtime.set_ready(&p.id);
    let running = runtime.status(&p.id).unwrap();
    assert_eq!(svc.capability(&p, &running), BrowserCap::NeedsRestart);

    // Image without browser layer reports NoLayer.
    let old = BrowserService::new(&store, &runtime, &ImagesWithoutBrowser);
    assert_eq!(old.capability(&p, &running), BrowserCap::NoLayer);
}

#[test]
fn server_profile_supports_install_capability_open_without_host_fonts_and_close() {
    let (store, runtime, vault) = (FakeStore::default(), FakeRuntime::default(), FakeVault::default());
    let mut rng = StdRng::seed_from_u64(12);
    let profiles = ProfileService::new(&store, &FakeHost, &vault);
    let device = profiles.draw(&mut rng);
    let server = anclav_domain::Location::Server(anclav_domain::ServerId::generate(&mut rng));
    let p = profiles
        .create_with("Remote", device, profiles.new_resources(), server)
        .unwrap();
    let svc = BrowserService::new(&store, &runtime, &FakeImages);
    let stopped = runtime.status(&p.id).unwrap();
    assert_eq!(svc.capability(&p, &stopped), BrowserCap::NotInstalled);
    assert!(matches!(svc.check(&p.id), Err(AppError::BrowserNotInstalled(_))));

    let p = svc.set_installed(&p.id, true, false).unwrap();
    assert!(p.has_browser());
    assert_eq!(svc.capability(&p, &stopped), BrowserCap::Ready);
    svc.check(&p.id).unwrap();

    // Running server machine booted without browser component needs restart; with it, ready.
    let mut state = store.state(&p.id).unwrap();
    state.components = Some(Components::default());
    store.set_state(&p.id, &state).unwrap();
    runtime.set_ready(&p.id);
    let running = runtime.status(&p.id).unwrap();
    assert_eq!(svc.capability(&p, &running), BrowserCap::NeedsRestart);

    let old = BrowserService::new(&store, &runtime, &ImagesWithoutBrowser);
    assert_eq!(old.capability(&p, &running), BrowserCap::NoLayer);

    state.components = Some(p.components.clone());
    // Even if state.fonts were populated, server profiles must never request a host font disk.
    state.fonts = Some(FontSystem::MacOs);
    store.set_state(&p.id, &state).unwrap();
    assert_eq!(svc.capability(&p, &running), BrowserCap::Ready);

    svc.change(
        &p.id,
        BrowserChange::Os(Setting::Custom(anclav_domain::BrowserOs::MacOs)),
        &mut rng,
    )
    .unwrap();
    svc.open(&p.id, None, &mut rng).unwrap();
    let Some(BrowserRequest::Open { fonts, font_disk, .. }) = runtime.last_browser(&p.id) else {
        panic!("expected BrowserRequest::Open");
    };
    assert_eq!(fonts, Some(FontSystem::MacOs));
    assert!(!font_disk, "server profiles must never attach host fonts");

    svc.close(&p.id).unwrap();
    assert_eq!(runtime.last_browser(&p.id), Some(BrowserRequest::Close));
}
