use anclav_domain::{BROWSER_OPENER, Component};
use rand::SeedableRng;
use rand::rngs::StdRng;

use super::*;
use crate::boot::BootPlan;
use crate::browser::{BrowserRequest, BrowserStatus};
use crate::fakes::{FakeDisks, FakeHost, FakeImages, FakeKeys, FakeRuntime, FakeStore, FakeVault, OldImages};
use crate::machines::MachineService;
use crate::ports::BaseImage;
use crate::profiles::ProfileService;

const DATA: &str = "/home/dev/.local/share/browser";

fn machines<'a>(
    store: &'a FakeStore,
    disks: &'a FakeDisks,
    runtime: &'a FakeRuntime,
    vault: &'a FakeVault,
) -> MachineService<'a, FakeStore, FakeImages, FakeDisks, FakeKeys, FakeRuntime, FakeVault, crate::NoProxies>
{
    MachineService {
        store,
        images: &FakeImages,
        disks,
        keys: &FakeKeys,
        runtime,
        vault,
        proxies: &crate::NoProxies,
        crypt: &crate::NoopLocalCrypt,
        idle: crate::IdlePolicy::default(),
    }
}

fn last_plan(runtime: &FakeRuntime) -> BootPlan {
    runtime.plans().pop().unwrap()
}

fn has_opener(plan: &BootPlan) -> bool {
    plan.guest.environment.iter().any(|v| v.value() == BROWSER_OPENER)
}

#[test]
fn a_new_profile_boots_without_the_browser_and_gets_it_once_installed_and_restarted() {
    let (store, disks, vault) = (FakeStore::default(), FakeDisks::default(), FakeVault::default());
    let runtime = FakeRuntime::on(&disks);
    let p = ProfileService::new(&store, &FakeHost, &vault)
        .create("Work", &mut StdRng::seed_from_u64(1))
        .unwrap();
    assert!(!p.components.has(Component::Browser), "off for a new profile");
    let browser = BrowserService::new(&store, &runtime, &FakeImages);
    assert!(matches!(
        browser.check(&p.id),
        Err(AppError::BrowserNotInstalled(_))
    ));
    let m = machines(&store, &disks, &runtime, &vault);
    m.start(&p.id).unwrap();
    let plan = last_plan(&runtime);
    assert_eq!(plan.browser_layer, None, "no layer attached");
    assert!(
        has_opener(&plan),
        "BROWSER is always set so sign-in URLs reach the host prompt"
    );
    let err = browser
        .open(&p.id, None, &mut StdRng::seed_from_u64(2))
        .unwrap_err();
    assert!(matches!(err, AppError::BrowserNotInstalled(_)), "{err}");
    assert_eq!(runtime.last_browser(&p.id), None, "nothing asked of the machine");

    // Installed while it runs: it has the browser from its next start.
    let now = browser.set_installed(&p.id, true, false).unwrap();
    assert!(now.has_browser());
    assert!(matches!(
        browser.check(&p.id),
        Err(AppError::BrowserAfterRestart(_))
    ));
    assert!(
        m.since_boot(&now, &runtime.status(&p.id).unwrap())
            .unwrap()
            .components
    );
    m.stop(&p.id).unwrap();
    m.start(&p.id).unwrap();
    let plan = last_plan(&runtime);
    assert_eq!(
        plan.browser_layer,
        FakeImages.current().unwrap().unwrap().browser_layer
    );
    assert!(has_opener(&plan));
    browser.open(&p.id, None, &mut StdRng::seed_from_u64(2)).unwrap();
}

#[test]
fn an_image_without_the_layer_says_so_for_a_profile_with_the_browser() {
    let (store, runtime) = (FakeStore::default(), FakeRuntime::default());
    let p = crate::browser::tests::made(&store);
    let images = NoLayer;
    let browser = BrowserService::new(&store, &runtime, &images);
    assert!(matches!(browser.check(&p.id), Err(AppError::NoBrowser(_))));
}

struct NoLayer;

impl ImageCatalog for NoLayer {
    fn current(&self) -> crate::ports::PortResult<Option<BaseImage>> {
        Ok(FakeImages.current()?.map(|i| BaseImage {
            browser_layer: None,
            ..i
        }))
    }
    fn get(&self, _: &str) -> crate::ports::PortResult<BaseImage> {
        Ok(self.current()?.unwrap())
    }
}

#[test]
fn removing_it_from_a_running_machine_closes_it_and_deletes_its_data_when_asked() {
    let (store, runtime) = (FakeStore::default(), FakeRuntime::default());
    let p = crate::browser::tests::made(&store);
    runtime.set_ready(&p.id);
    runtime.files.borrow_mut().files.insert(DATA.into(), Vec::new());
    let browser = BrowserService::new(&store, &runtime, &FakeImages);
    browser.set_installed(&p.id, false, false).unwrap();
    assert!(runtime.files.borrow().files.contains_key(DATA), "kept");
    browser.set_installed(&p.id, true, false).unwrap();
    runtime.set_browser(Some(BrowserStatus::Running {
        opened: 0,
        run: 1,
        limited: false,
        dialog: false,
        tabs: 0,
    }));
    let off = browser.set_installed(&p.id, false, true).unwrap();
    assert!(!off.has_browser());
    assert_eq!(runtime.last_browser(&p.id), Some(BrowserRequest::Close));
    assert!(!runtime.files.borrow().files.contains_key(DATA), "deleted");
    assert!(!store.state(&p.id).unwrap().forget_browser_data);
    // Nothing there to delete is fine.
    browser.set_installed(&p.id, false, true).unwrap();
}

struct NoImage;

impl ImageCatalog for NoImage {
    fn current(&self) -> crate::ports::PortResult<Option<BaseImage>> {
        Ok(None)
    }
    fn get(&self, _: &str) -> crate::ports::PortResult<BaseImage> {
        Err("no image".into())
    }
}

#[test]
fn installing_without_a_guest_image_is_refused_while_removing_still_succeeds() {
    let (store, runtime) = (FakeStore::default(), FakeRuntime::default());
    let p = ProfileService::new(&store, &FakeHost, &FakeVault::default())
        .create("Fresh", &mut StdRng::seed_from_u64(3))
        .unwrap();
    let browser = BrowserService::new(&store, &runtime, &NoImage);
    assert!(matches!(
        browser.set_installed(&p.id, true, false),
        Err(AppError::NoImage)
    ));
    assert!(!store.load(&p.id).unwrap().unwrap().has_browser());

    // Removing the flag still succeeds even when no image is installed.
    let installed = crate::browser::tests::made(&store);
    assert!(installed.has_browser());
    let removed = browser.set_installed(&installed.id, false, false).unwrap();
    assert!(!removed.has_browser());
}

#[test]
fn installing_without_a_browser_layer_is_refused_while_removing_still_succeeds() {
    let (store, runtime) = (FakeStore::default(), FakeRuntime::default());
    let p = ProfileService::new(&store, &FakeHost, &FakeVault::default())
        .create("Fresh", &mut StdRng::seed_from_u64(4))
        .unwrap();
    let browser = BrowserService::new(&store, &runtime, &NoLayer);
    assert!(matches!(
        browser.set_installed(&p.id, true, false),
        Err(AppError::NoBrowser(id)) if id == p.id
    ));
    assert!(!store.load(&p.id).unwrap().unwrap().has_browser());

    // Removing the flag still succeeds even when the image has no browser layer.
    let installed = crate::browser::tests::made(&store);
    assert!(installed.has_browser());
    let removed = browser.set_installed(&installed.id, false, false).unwrap();
    assert!(!removed.has_browser());
}

#[test]
fn installing_with_an_outdated_guest_image_is_refused() {
    let (store, runtime) = (FakeStore::default(), FakeRuntime::default());
    let p = ProfileService::new(&store, &FakeHost, &FakeVault::default())
        .create("Work", &mut StdRng::seed_from_u64(5))
        .unwrap();
    let browser = BrowserService::new(&store, &runtime, &OldImages);
    assert!(matches!(
        browser.set_installed(&p.id, true, false),
        Err(AppError::ImageOutdated)
    ));
    assert!(!store.load(&p.id).unwrap().unwrap().has_browser());
}

#[test]
fn data_removed_with_the_machine_stopped_goes_at_its_next_start() {
    let (store, disks, vault) = (FakeStore::default(), FakeDisks::default(), FakeVault::default());
    let runtime = FakeRuntime::on(&disks);
    let p = crate::browser::tests::made(&store);
    let browser = BrowserService::new(&store, &runtime, &FakeImages);
    browser.set_installed(&p.id, false, true).unwrap();
    assert!(
        store.state(&p.id).unwrap().forget_browser_data,
        "asked for the next start"
    );
    runtime.files.borrow_mut().files.insert(DATA.into(), Vec::new());
    machines(&store, &disks, &runtime, &vault).start(&p.id).unwrap();
    assert!(!runtime.files.borrow().files.contains_key(DATA));
    assert!(!store.state(&p.id).unwrap().forget_browser_data, "done once");
}
