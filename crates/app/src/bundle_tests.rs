use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::Path;

use anclav_domain::{
    ApiKey, BundleError, BundleExportOptions, BundleImportOptions, BundleManifest, PortableProfile,
    ProfileId, ProfileSecrets, Provider, ProxyKind, PublicExit,
};
use rand::SeedableRng;

use super::*;
use crate::fakes::{FakeHost, FakeProxies, FakeRuntime, FakeStore, FakeVault};
use crate::ports::{PortResult, ProxyVault, SecretVault};
use crate::profiles::ProfileService;
use crate::proxies::{ProxyLibraryService, SaveProxyInput};

struct StoredBundle {
    passphrase: String,
    manifest: BundleManifest,
    profile: PortableProfile,
    secrets: Option<ProfileSecrets>,
    disk: Option<Vec<u8>>,
}

#[derive(Default)]
struct FakeBundlePort {
    disks: RefCell<BTreeMap<ProfileId, Vec<u8>>>,
    stored: RefCell<Option<StoredBundle>>,
    fail_commit: RefCell<bool>,
}

impl ProfileBundlePort for FakeBundlePort {
    fn now_unix(&self) -> u64 {
        1_750_000_000
    }

    fn disk_info(&self, id: &ProfileId) -> PortResult<Option<DiskFileInfo>> {
        Ok(self.disks.borrow().get(id).map(|b| DiskFileInfo {
            logical_bytes: b.len() as u64,
            allocated_bytes: b.len() as u64,
        }))
    }

    fn write_bundle(&self, req: WriteBundleRequest<'_>) -> PortResult<u64> {
        let disk = if req.include_disk {
            self.disks.borrow().get(req.profile_id).cloned()
        } else {
            None
        };
        *self.stored.borrow_mut() = Some(StoredBundle {
            passphrase: req.passphrase.to_owned(),
            manifest: req.manifest.clone(),
            profile: req.profile.clone(),
            secrets: req.secrets.cloned(),
            disk,
        });
        Ok(4096)
    }

    fn inspect_bundle(&self, _in_path: &Path, passphrase: &str) -> PortResult<BundleManifest> {
        let guard = self.stored.borrow();
        let stored = guard
            .as_ref()
            .ok_or_else(|| Box::new(BundleError::InvalidFormat) as crate::error::AdapterError)?;
        if stored.passphrase != passphrase {
            return Err(Box::new(BundleError::InvalidPassphraseOrCorrupt));
        }
        Ok(stored.manifest.clone())
    }

    fn unpack_bundle(&self, _in_path: &Path, passphrase: &str, _: u64) -> PortResult<UnpackedBundle> {
        let guard = self.stored.borrow();
        let stored = guard
            .as_ref()
            .ok_or_else(|| Box::new(BundleError::InvalidFormat) as crate::error::AdapterError)?;
        if stored.passphrase != passphrase {
            return Err(Box::new(BundleError::InvalidPassphraseOrCorrupt));
        }
        Ok(UnpackedBundle {
            manifest: stored.manifest.clone(),
            profile: stored.profile.clone(),
            secrets: stored.secrets.clone(),
            disk: stored.disk.clone().map(|d| {
                let len = d.len() as u64;
                StagedDisk::new(d, len)
            }),
        })
    }

    fn commit_disk(&self, id: &ProfileId, staged: StagedDisk) -> PortResult<()> {
        if *self.fail_commit.borrow() {
            return Err("disk full".into());
        }
        let bytes = staged
            .into_inner::<Vec<u8>>()
            .map_err(|_| "unexpected staged disk type")?;
        self.disks.borrow_mut().insert(id.clone(), bytes);
        Ok(())
    }
}

struct Harness {
    store: FakeStore,
    host: FakeHost,
    vault: FakeVault,
    runtime: FakeRuntime,
    proxies: FakeProxies,
    bundles: FakeBundlePort,
}

impl Harness {
    fn new() -> Self {
        Self {
            store: FakeStore::default(),
            host: FakeHost,
            vault: FakeVault::default(),
            runtime: FakeRuntime::default(),
            proxies: FakeProxies::default(),
            bundles: FakeBundlePort::default(),
        }
    }

    fn profiles(&self) -> ProfileService<'_, FakeStore, FakeHost, FakeVault> {
        ProfileService::new(&self.store, &self.host, &self.vault)
    }

    fn bundle_svc(
        &self,
    ) -> ProfileBundleService<'_, FakeStore, FakeHost, FakeVault, FakeRuntime, FakeProxies, FakeBundlePort>
    {
        ProfileBundleService {
            profiles: &self.store,
            host: &self.host,
            vault: &self.vault,
            runtime: &self.runtime,
            proxies: &self.proxies,
            bundles: &self.bundles,
        }
    }
}

#[test]
fn export_refuses_running_machine_only_when_disk_is_included() {
    let h = Harness::new();
    let mut rng = rand::rngs::StdRng::seed_from_u64(1);
    let p = h.profiles().create("Work", &mut rng).unwrap();
    h.bundles
        .disks
        .borrow_mut()
        .insert(p.id.clone(), vec![1, 2, 3, 4]);
    h.runtime.set_ready(&p.id);

    let err = h
        .bundle_svc()
        .export(
            &p.id,
            Path::new("/tmp/out.anclav"),
            "correct-horse-battery",
            BundleExportOptions {
                include_secrets: true,
                include_disk: true,
            },
            "0.1.0",
        )
        .unwrap_err();
    assert!(matches!(err, AppError::Running(id) if id == p.id));

    let report = h
        .bundle_svc()
        .export(
            &p.id,
            Path::new("/tmp/out.anclav"),
            "correct-horse-battery",
            BundleExportOptions {
                include_secrets: true,
                include_disk: false,
            },
            "0.1.0",
        )
        .unwrap();
    assert!(!report.manifest.includes_disk);
}

#[test]
fn export_resolves_saved_proxy_and_import_creates_fresh_profile_and_deduplicates_name() {
    let h = Harness::new();
    let mut rng = rand::rngs::StdRng::seed_from_u64(2);
    let p = h.profiles().create("Client A", &mut rng).unwrap();
    let proxy_lib = ProxyLibraryService {
        proxies: &h.proxies,
        profiles: &h.store,
        vault: &h.vault,
    };
    let (saved_proxy, _) = proxy_lib
        .save_or_find(
            SaveProxyInput {
                name: Some("DE Proxy".into()),
                kind: ProxyKind::Socks5,
                host: "de.proxy.example".into(),
                port: 1080,
                user: Some("alice".into()),
                password: Some("s3cret".into()),
                names: anclav_domain::ProxyNames::Proxy,
                last_check: None,
            },
            &mut rng,
        )
        .unwrap();
    h.profiles()
        .set_saved_exit(&p.id, &saved_proxy.id, &h.proxies)
        .unwrap();

    // Also store a provider key on the profile.
    let mut loaded = h.profiles().get(&p.id).unwrap();
    let vid = loaded.vault_id.clone().unwrap();
    loaded.providers.insert(Provider::Anthropic);
    h.store.save(&loaded).unwrap();
    let mut secs = SecretVault::get(&h.vault, &vid).unwrap();
    secs.providers.insert(
        Provider::Anthropic,
        ApiKey::try_from("sk-ant-test-12345678".to_owned()).unwrap(),
    );
    SecretVault::set(&h.vault, &vid, &secs).unwrap();
    h.bundles.disks.borrow_mut().insert(p.id.clone(), vec![0xaa; 32]);

    let report = h
        .bundle_svc()
        .export(
            &p.id,
            Path::new("/tmp/client.anclav"),
            "strong-passphrase",
            BundleExportOptions {
                include_secrets: true,
                include_disk: true,
            },
            "0.1.0",
        )
        .unwrap();
    assert!(report.manifest.includes_secrets);
    assert_eq!(report.manifest.secret_count, 2);
    assert!(report.manifest.includes_disk);
    assert_eq!(report.manifest.exit_kind, "socks5");

    // Wrong passphrase fails cleanly and creates nothing.
    let wrong = h
        .bundle_svc()
        .import(
            Path::new("/tmp/client.anclav"),
            "wrong-passphrase",
            &BundleImportOptions::default(),
        )
        .unwrap_err();
    assert!(matches!(
        wrong,
        AppError::Bundle(BundleError::InvalidPassphraseOrCorrupt)
    ));
    assert_eq!(h.profiles().list().unwrap().len(), 1);

    // Import generates a fresh ID, fresh VaultId, deduplicated name, inline proxy, and restores disk.
    let (imported, manifest) = h
        .bundle_svc()
        .import(
            Path::new("/tmp/client.anclav"),
            "strong-passphrase",
            &BundleImportOptions::default(),
        )
        .unwrap();
    assert_eq!(manifest.profile_name, "Client A");
    assert_ne!(imported.id, p.id);
    assert_eq!(imported.name, "Client A (2)");
    assert_ne!(imported.vault_id, loaded.vault_id);
    assert!(matches!(imported.exit, PublicExit::Socks5(_)));
    let imported_secrets = SecretVault::get(&h.vault, imported.vault_id.as_ref().unwrap()).unwrap();
    assert_eq!(imported_secrets.exit.proxy_password.as_deref(), Some("s3cret"));
    assert!(imported_secrets.providers.contains_key(&Provider::Anthropic));
    assert_eq!(h.bundles.disks.borrow().get(&imported.id).map(Vec::len), Some(32));
    // Original saved proxy password in ProxyVault untouched.
    assert_eq!(
        ProxyVault::get(&h.vault, &saved_proxy.id)
            .unwrap()
            .password
            .as_deref(),
        Some("s3cret")
    );
}

#[test]
fn failed_disk_commit_rolls_back_profile_and_vault_secrets() {
    let h = Harness::new();
    let mut rng = rand::rngs::StdRng::seed_from_u64(3);
    let p = h.profiles().create("Rollback", &mut rng).unwrap();
    let vid = p.vault_id.clone().unwrap();
    let mut secs = ProfileSecrets::default();
    secs.providers.insert(
        Provider::OpenAi,
        ApiKey::try_from("sk-openai-12345678".to_owned()).unwrap(),
    );
    SecretVault::set(&h.vault, &vid, &secs).unwrap();
    let mut updated = p.clone();
    updated.providers.insert(Provider::OpenAi);
    h.store.save(&updated).unwrap();
    h.bundles.disks.borrow_mut().insert(p.id.clone(), vec![7; 16]);

    h.bundle_svc()
        .export(
            &p.id,
            Path::new("/tmp/rb.anclav"),
            "strong-passphrase",
            BundleExportOptions {
                include_secrets: true,
                include_disk: true,
            },
            "0.1.0",
        )
        .unwrap();

    *h.bundles.fail_commit.borrow_mut() = true;
    let err = h
        .bundle_svc()
        .import(
            Path::new("/tmp/rb.anclav"),
            "strong-passphrase",
            &BundleImportOptions::default(),
        )
        .unwrap_err();
    assert!(matches!(err, AppError::Adapter { .. }));
    assert_eq!(h.profiles().list().unwrap().len(), 1);
    assert_eq!(SecretVault::keys(&h.vault).unwrap().len(), 1);
}

#[test]
fn export_prunes_stale_exit_and_entry_secrets_from_vault() {
    let h = Harness::new();
    let mut rng = rand::rngs::StdRng::seed_from_u64(4);
    let p = h.profiles().create("CleanSecrets", &mut rng).unwrap();
    let proxy_lib = ProxyLibraryService {
        proxies: &h.proxies,
        profiles: &h.store,
        vault: &h.vault,
    };
    let (saved_proxy, _) = proxy_lib
        .save_or_find(
            SaveProxyInput {
                name: Some("NoAuth".into()),
                kind: ProxyKind::Http,
                host: "plain.proxy.example".into(),
                port: 8080,
                user: None,
                password: None,
                names: anclav_domain::ProxyNames::Proxy,
                last_check: None,
            },
            &mut rng,
        )
        .unwrap();
    h.profiles()
        .set_saved_exit(&p.id, &saved_proxy.id, &h.proxies)
        .unwrap();

    let loaded = h.profiles().get(&p.id).unwrap();
    let vid = loaded.vault_id.clone().unwrap();
    let stale_key =
        anclav_domain::WgKey::try_from("yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBmk=".to_owned()).unwrap();
    let stale_exit = ExitSecrets {
        proxy_password: Some("stale-old-pw".into()),
        wg_private_key: Some(stale_key),
        ..ExitSecrets::default()
    };
    SecretVault::set(
        &h.vault,
        &vid,
        &ProfileSecrets {
            exit: stale_exit.clone(),
            entry: stale_exit,
            ..ProfileSecrets::default()
        },
    )
    .unwrap();

    let report = h
        .bundle_svc()
        .export(
            &p.id,
            Path::new("/tmp/clean.anclav"),
            "strong-passphrase",
            BundleExportOptions {
                include_secrets: true,
                include_disk: false,
            },
            "0.1.0",
        )
        .unwrap();
    assert!(!report.manifest.includes_secrets);
    assert_eq!(report.manifest.secret_count, 0);
    let stored = h.bundles.stored.borrow();
    assert!(stored.as_ref().unwrap().secrets.is_none());
}
