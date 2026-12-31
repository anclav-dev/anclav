//! Tests verifying fail-closed disk export behavior for encrypted local profiles.

use std::cell::RefCell;
use std::path::Path;

use anclav_domain::{
    BundleError, BundleExportOptions, BundleImportOptions, BundleManifest, Location, ProfileId, ServerId,
    ServerMode, UserName,
};
use rand::SeedableRng;

use super::*;
use crate::fakes::{FakeHost, FakeProxies, FakeRuntime, FakeStore, FakeVault};
use crate::ports::{PortResult, ProfileStore};
use crate::profiles::ProfileService;

#[derive(Default)]
struct MinimalBundlePort {
    has_disk: bool,
    stored: RefCell<Option<(BundleManifest, PortableProfile)>>,
}

impl ProfileBundlePort for MinimalBundlePort {
    fn now_unix(&self) -> u64 {
        1_750_000_000
    }
    fn disk_info(&self, _: &ProfileId) -> PortResult<Option<DiskFileInfo>> {
        Ok(self.has_disk.then_some(DiskFileInfo {
            logical_bytes: 1024,
            allocated_bytes: 512,
        }))
    }
    fn write_bundle(&self, req: WriteBundleRequest<'_>) -> PortResult<u64> {
        *self.stored.borrow_mut() = Some((req.manifest.clone(), req.profile.clone()));
        Ok(2048)
    }
    fn inspect_bundle(&self, _: &Path, _: &str) -> PortResult<BundleManifest> {
        self.stored
            .borrow()
            .as_ref()
            .map(|(m, _)| m.clone())
            .ok_or_else(|| Box::new(BundleError::InvalidFormat) as crate::error::AdapterError)
    }
    fn unpack_bundle(&self, _: &Path, _: &str, _: u64) -> PortResult<UnpackedBundle> {
        let (manifest, profile) = self
            .stored
            .borrow()
            .clone()
            .ok_or_else(|| Box::new(BundleError::InvalidFormat) as crate::error::AdapterError)?;
        Ok(UnpackedBundle {
            manifest,
            profile,
            secrets: None,
            disk: None,
            user_data: None,
        })
    }
    fn commit_disk(&self, _: &ProfileId, _: StagedDisk) -> PortResult<()> {
        Ok(())
    }
}

#[test]
fn encrypted_local_profile_fails_closed_on_with_disk_and_reports_encrypted_in_export_info() {
    let store = FakeStore::default();
    let host = FakeHost;
    let vault = FakeVault::default();
    let runtime = FakeRuntime::default();
    let proxies = FakeProxies::default();
    let bundles = MinimalBundlePort {
        has_disk: true,
        stored: RefCell::new(None),
    };

    let profiles = ProfileService::new(&store, &host, &vault);
    let mut rng = rand::rngs::StdRng::seed_from_u64(77);
    let mut p = profiles.create("Vaulted", &mut rng).unwrap();
    p.encrypted = true;
    store.save(&p).unwrap();

    let svc = ProfileBundleService {
        profiles: &store,
        host: &host,
        vault: &vault,
        runtime: &runtime,
        proxies: &proxies,
        bundles: &bundles,
    };

    let info = svc.export_info(&p.id).unwrap();
    assert!(info.is_local);
    assert!(info.encrypted);
    assert!(!info.disk_exists);

    let err = svc
        .export(
            &p.id,
            Path::new("/tmp/vaulted.anclav"),
            "strong-passphrase",
            BundleExportOptions {
                disk_mode: BundleDiskMode::FullDisk,
                ..BundleExportOptions::default()
            },
            "0.1.0",
        )
        .unwrap_err();
    assert!(matches!(
        err,
        AppError::Bundle(BundleError::EncryptedDiskUnsupported)
    ));

    // Exporting settings without the disk still succeeds cleanly.
    let report = svc
        .export(
            &p.id,
            Path::new("/tmp/vaulted-nodisk.anclav"),
            "strong-passphrase",
            BundleExportOptions::default(),
            "0.1.0",
        )
        .unwrap();
    assert!(!report.manifest.includes_disk);
}

#[test]
fn full_disk_export_refuses_profile_without_disk_instead_of_silently_downgrading() {
    let store = FakeStore::default();
    let host = FakeHost;
    let vault = FakeVault::default();
    let runtime = FakeRuntime::default();
    let proxies = FakeProxies::default();
    let bundles = MinimalBundlePort::default();
    let profiles = ProfileService::new(&store, &host, &vault);
    let p = profiles
        .create("Unbooted", &mut rand::rngs::StdRng::seed_from_u64(78))
        .unwrap();
    let svc = ProfileBundleService {
        profiles: &store,
        host: &host,
        vault: &vault,
        runtime: &runtime,
        proxies: &proxies,
        bundles: &bundles,
    };

    let err = svc
        .export(
            &p.id,
            Path::new("/tmp/nodisk.anclav"),
            "strong-passphrase",
            BundleExportOptions {
                disk_mode: BundleDiskMode::FullDisk,
                ..BundleExportOptions::default()
            },
            "0.1.0",
        )
        .unwrap_err();
    assert!(matches!(err, AppError::Bundle(BundleError::NoUserData)), "{err:?}");
    assert!(bundles.stored.borrow().is_none());
}

#[test]
fn direct_vps_root_user_is_normalized_to_non_root_guest_user_on_export_and_imports_cleanly() {
    let store = FakeStore::default();
    let host = FakeHost;
    let vault = FakeVault::default();
    let runtime = FakeRuntime::default();
    let proxies = FakeProxies::default();
    let bundles = MinimalBundlePort::default();
    let profiles = ProfileService::new(&store, &host, &vault);
    let mut rng = rand::rngs::StdRng::seed_from_u64(79);
    let mut p = profiles.create("DirectRoot", &mut rng).unwrap();
    p.location = Location::Server(ServerId::generate(&mut rng));
    p.runtime_mode = ServerMode::DirectHost;
    p.device.user = UserName::direct_host_login("root").unwrap();
    store.save(&p).unwrap();

    let svc = ProfileBundleService {
        profiles: &store,
        host: &host,
        vault: &vault,
        runtime: &runtime,
        proxies: &proxies,
        bundles: &bundles,
    };

    svc.export(
        &p.id,
        Path::new("/tmp/direct-root.anclav"),
        "strong-passphrase",
        BundleExportOptions::default(),
        "0.1.0",
    )
    .unwrap();

    let exported = bundles.stored.borrow().as_ref().unwrap().1.clone();
    assert!(!exported.device.user.is_root(), "exported user must not be root");

    let (imported, _) = svc
        .import(
            Path::new("/tmp/direct-root.anclav"),
            "strong-passphrase",
            &BundleImportOptions::default(),
        )
        .unwrap();
    assert!(!imported.device.user.is_root());
    assert!(imported.device.validate_user(false).is_ok());
}
