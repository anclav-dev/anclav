//! Tests verifying fail-closed disk export behavior for encrypted local profiles.

use std::path::Path;

use anclav_domain::{BundleError, BundleExportOptions, BundleManifest, ProfileId};
use rand::SeedableRng;

use super::*;
use crate::fakes::{FakeHost, FakeProxies, FakeRuntime, FakeStore, FakeVault};
use crate::ports::{PortResult, ProfileStore};
use crate::profiles::ProfileService;

#[derive(Default)]
struct MinimalBundlePort;

impl ProfileBundlePort for MinimalBundlePort {
    fn now_unix(&self) -> u64 {
        1_750_000_000
    }
    fn disk_info(&self, _: &ProfileId) -> PortResult<Option<DiskFileInfo>> {
        Ok(Some(DiskFileInfo {
            logical_bytes: 1024,
            allocated_bytes: 512,
        }))
    }
    fn write_bundle(&self, _: WriteBundleRequest<'_>) -> PortResult<u64> {
        Ok(2048)
    }
    fn inspect_bundle(&self, _: &Path, _: &str) -> PortResult<BundleManifest> {
        Err(Box::new(BundleError::InvalidFormat))
    }
    fn unpack_bundle(&self, _: &Path, _: &str, _: u64) -> PortResult<UnpackedBundle> {
        Err(Box::new(BundleError::InvalidFormat))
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
    let bundles = MinimalBundlePort;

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
                include_secrets: true,
                include_disk: true,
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
            BundleExportOptions {
                include_secrets: true,
                include_disk: false,
            },
            "0.1.0",
        )
        .unwrap();
    assert!(!report.manifest.includes_disk);
}
