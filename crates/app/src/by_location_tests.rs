use super::*;
use crate::error::AppError;
use crate::fakes::{
    FAKE_PROTOCOL, FakeDisks, FakeHost, FakeImages, FakeKeys, FakeRuntime, FakeStore, FakeVault,
};
use crate::machines::MachineService;
use crate::profiles::ProfileService;
use crate::server_pending::ServerPending;
use anclav_domain::{Location, Profile, ServerId};
use rand::SeedableRng;
use rand::rngs::StdRng;

type Routed = ByLocation<FakeRuntime, ServerPending, FakeStore>;

fn routed() -> Routed {
    ByLocation::new(
        FakeRuntime::default(),
        ServerPending::new(FAKE_PROTOCOL),
        FakeStore::default(),
    )
}

fn server() -> ServerId {
    ServerId::generate(&mut StdRng::seed_from_u64(9))
}

fn make(store: &FakeStore, name: &str, location: Location) -> Profile {
    let vault = FakeVault::default();
    let svc = ProfileService::new(store, &FakeHost, &vault);
    let device = svc.draw(&mut StdRng::seed_from_u64(1));
    svc.create_with(name, device, svc.new_resources(), location)
        .unwrap()
}

fn start(by: &Routed, id: &ProfileId) -> Result<crate::machines::StartOutcome, AppError> {
    let vault = FakeVault::default();
    MachineService {
        store: &by.store,
        images: &FakeImages,
        disks: &FakeDisks::default(),
        keys: &FakeKeys,
        runtime: by,
        vault: &vault,
        proxies: &crate::NoProxies,
        crypt: &crate::NoopLocalCrypt,
        idle: IdlePolicy::default(),
    }
    .start(id)
}

#[test]
fn a_profile_here_runs_here_and_one_on_a_server_says_not_yet() {
    let by = routed();
    let here = make(&by.store, "Here", Location::Local);
    let there = make(&by.store, "There", Location::Server(server()));
    assert!(start(&by, &here.id).is_ok());
    assert!(matches!(
        by.status(&here.id).unwrap(),
        RuntimeStatus::Running { .. }
    ));
    assert!(
        matches!(start(&by, &there.id), Err(AppError::OnServer(id)) if id == there.id),
        "a server profile cannot start yet"
    );
    assert!(matches!(
        by.status(&there.id).unwrap(),
        RuntimeStatus::Stopped { error: None, .. }
    ));
    assert_eq!(by.guest_protocol(), FAKE_PROTOCOL);
}

#[test]
fn a_server_profile_gets_no_disk_here() {
    let disks = ByLocation::new(
        FakeDisks::default(),
        ServerPending::new(FAKE_PROTOCOL),
        FakeStore::default(),
    );
    let here = make(&disks.store, "Here", Location::Local);
    let there = make(&disks.store, "There", Location::Server(server()));
    let image = crate::fakes::fake_image("i1");
    assert!(disks.ensure(&here.id, &image, 8).is_ok());
    let refused = disks.ensure(&there.id, &image, 8).unwrap_err();
    assert!(refused.downcast_ref::<crate::error::NotYetOnServer>().is_some());
    assert_eq!(disks.used_bytes(&there.id).unwrap(), None);
    assert!(disks.delete(&there.id).is_ok());
}

#[test]
fn a_profile_that_is_gone_is_asked_of_this_computer() {
    let by = routed();
    let gone = ProfileId::try_from("gone").unwrap();
    assert!(matches!(by.status(&gone).unwrap(), RuntimeStatus::Stopped { .. }));
    assert!(by.remove(&gone).is_ok());
}

#[test]
fn projects_and_browser_install_work_on_a_server_profile_with_guard_and_overlap_checks() {
    let by = routed();
    let here = make(&by.store, "Here", Location::Local);
    let there = make(&by.store, "There", Location::Server(server()));
    let vault = FakeVault::default();
    let profiles = ProfileService::new(&by.store, &FakeHost, &vault);
    let guard = anclav_domain::FolderGuard {
        home: "/Users/me".into(),
        data_dir: "/Users/me/.anclav".into(),
        personal: Vec::new(),
        extra_forbidden: Vec::new(),
    };
    let options = || crate::profiles::ProjectOptions {
        name: None,
        ignore: vec![],
        allow_private_keys: false,
        keep_git_identity: false,
        guard: &guard,
    };
    let mut rng = StdRng::seed_from_u64(3);

    // FolderGuard still rejects forbidden paths on a server profile.
    assert!(matches!(
        profiles.add_project(&there.id, "/Users/me".into(), options(), &mut rng),
        Err(AppError::Project(_))
    ));
    assert!(matches!(
        profiles.add_project(&there.id, "/Users/me/.anclav/sub".into(), options(), &mut rng),
        Err(AppError::Project(_))
    ));

    // A normal host folder binds cleanly to a server profile.
    let updated = profiles
        .add_project(&there.id, "/Users/me/app".into(), options(), &mut rng)
        .unwrap();
    assert_eq!(updated.projects.len(), 1);
    assert_eq!(updated.projects[0].name.as_str(), "app");

    // Overlap with another profile's project is still rejected.
    assert!(matches!(
        profiles.add_project(&here.id, "/Users/me/app/sub".into(), options(), &mut rng),
        Err(AppError::Project(anclav_domain::ProjectError::Overlaps(..)))
    ));

    let browser = crate::browser::BrowserService::new(&by.store, &by, &FakeImages);
    assert!(matches!(
        browser.check(&there.id),
        Err(AppError::BrowserNotInstalled(id)) if id == there.id
    ));
    let installed = browser.set_installed(&there.id, true, false).unwrap();
    assert!(installed.has_browser());
    browser.check(&there.id).unwrap();
}

#[test]
fn location_aware_helpers_route_without_loading_from_store() {
    struct FixedDisks(u64);
    impl MachineDisks for FixedDisks {
        fn ensure(&self, _: &ProfileId, _: &BaseImage, _: u32) -> PortResult<PathBuf> {
            Ok(PathBuf::new())
        }
        fn root_fs_uuid(&self, _: &ProfileId) -> PortResult<Option<String>> {
            Ok(None)
        }
        fn used_bytes(&self, _: &ProfileId) -> PortResult<Option<u64>> {
            Ok(Some(self.0))
        }
        fn delete(&self, _: &ProfileId) -> PortResult<()> {
            Ok(())
        }
        fn fonts(&self, _: FontSystem) -> PortResult<Option<FontDisk>> {
            Ok(None)
        }
        fn take_fonts(
            &self,
            _: FontSystem,
            _: &[PathBuf],
            _: &dyn Fn(&str) -> bool,
        ) -> PortResult<Option<FontDisk>> {
            Ok(None)
        }
    }

    let local_runtime = FakeRuntime::default();
    let empty_store = FakeStore::default();
    let temp_store = FakeStore::default();
    let here = make(&temp_store, "Here", Location::Local);
    let there = make(&temp_store, "There", Location::Server(server()));
    local_runtime.set_ready(&here.id);

    // Neither profile exists in `empty_store`, proving zero store.load() calls.
    let runtime = ByLocation::new(local_runtime, ServerPending::new(FAKE_PROTOCOL), empty_store);
    assert!(matches!(
        runtime.reported_status_for(&here).unwrap(),
        RuntimeStatus::Running { .. }
    ));
    assert!(matches!(
        runtime.status_for(&here).unwrap(),
        RuntimeStatus::Running { .. }
    ));
    assert!(matches!(
        runtime.reported_status_for(&there).unwrap(),
        RuntimeStatus::Stopped { .. }
    ));
    assert!(
        runtime
            .ssh_socket_for(&here)
            .to_string_lossy()
            .contains(here.id.as_str())
    );

    let disks = ByLocation::new(
        FixedDisks(4096),
        ServerPending::new(FAKE_PROTOCOL),
        FakeStore::default(),
    );
    assert_eq!(disks.used_bytes_for(&here).unwrap(), Some(4096));
    assert_eq!(disks.used_bytes_for(&there).unwrap(), None);
}
