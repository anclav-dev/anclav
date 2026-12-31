use anclav_domain::{Provider, VAULT_ENTRIES_MAX, VaultSecret};
use rand::SeedableRng;
use rand::rngs::StdRng;

use super::*;
use crate::fakes::{FakeHost, FakeRuntime, FakeStore, FakeVault};
use crate::ports::HostInfo;
use crate::profiles::ProfileService;
use crate::providers::ProviderService;

#[test]
fn vault_entries_are_strictly_per_profile_and_preserve_other_secrets() {
    let store = FakeStore::default();
    let host = FakeHost;
    let vault = FakeVault::default();
    let runtime = FakeRuntime::default();
    let mut rng = StdRng::seed_from_u64(7);

    let profiles = ProfileService::new(&store, &host, &vault);
    let p1 = profiles.create("Profile One", &mut rng).unwrap();
    let p2 = profiles.create("Profile Two", &mut rng).unwrap();

    let svc = ProfileVaultService {
        store: &store,
        vault: &vault,
    };
    let created = svc
        .add(
            &p1.id,
            VaultEntryInput {
                label: "GitHub".into(),
                username: "alice".into(),
                url: Some("https://github.com".into()),
                secret: VaultSecret::new("hunter2".into()),
                totp_secret: Some(VaultSecret::new("GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ".into())),
                notes: Some(VaultSecret::new("backup-123".into())),
            },
            1_750_000_000,
        )
        .unwrap();

    assert_eq!(svc.list(&p1.id).unwrap().len(), 1);
    assert!(svc.list(&p2.id).unwrap().is_empty());

    let revealed = svc.reveal(&p1.id, &created.id).unwrap();
    assert_eq!(revealed.secret.as_str(), "hunter2");
    assert_eq!(revealed.notes.as_ref().unwrap().as_str(), "backup-123");

    let totp = svc.totp_code(&p1.id, &created.id, 59).unwrap();
    assert_eq!(totp.code, "287082");

    // Saving a provider key on p1 must never erase its vault entries, and vault
    // entries must never appear in session environment variables.
    let prov = ProviderService {
        store: &store,
        runtime: &runtime,
        vault: &vault,
    };
    prov.set(
        &p1.id,
        Provider::Anthropic,
        anclav_domain::ApiKey::try_from("sk-ant-test-1234".to_owned()).unwrap(),
    )
    .unwrap();
    assert_eq!(svc.list(&p1.id).unwrap().len(), 1);
    let kept = vault.get(p1.vault_id.as_ref().unwrap()).unwrap();
    assert!(kept.sessions().iter().all(|v| v.value.expose() != "hunter2"));

    svc.remove(&p1.id, &created.id).unwrap();
    assert!(svc.list(&p1.id).unwrap().is_empty());
}

#[test]
fn portable_bundle_carries_vault_entries_only_when_include_secrets_is_true() {
    let store = FakeStore::default();
    let host = FakeHost;
    let vault = FakeVault::default();
    let mut rng = StdRng::seed_from_u64(9);
    let profiles = ProfileService::new(&store, &host, &vault);
    let p = profiles
        .create_in_folder_with_options(
            "SafeBox",
            profiles.draw(&mut rng),
            profiles.new_resources(),
            anclav_domain::Location::Local,
            None,
            crate::NewProfileOptions {
                persona_enabled: true,
                agents_enabled: false,
                vault_enabled: true,
                ..crate::NewProfileOptions::default()
            },
        )
        .unwrap();
    let svc = ProfileVaultService {
        store: &store,
        vault: &vault,
    };
    let added = svc
        .add(
            &p.id,
            VaultEntryInput {
                label: "Mail".into(),
                username: "bob@example.com".into(),
                url: None,
                secret: VaultSecret::new("mail-secret".into()),
                totp_secret: None,
                notes: None,
            },
            1_750_000_000,
        )
        .unwrap();
    let exported_secrets = vault.get(p.vault_id.as_ref().unwrap()).unwrap();
    assert_eq!(anclav_domain::count_portable_secrets(&exported_secrets), 1);

    let portable = anclav_domain::PortableProfile::from_profile(&p, p.exit.clone(), true, false);
    assert!(portable.vault_enabled);
    assert!(anclav_domain::module_labels(&portable).contains(&"vault".to_owned()));

    let (mat_with, secs_with) = portable
        .clone()
        .into_profile(
            Some(exported_secrets),
            ProfileId::try_from("imported-1").unwrap(),
            "Imported 1".into(),
            Some(anclav_domain::VaultId::generate(&mut rng)),
            host.limits(),
            None,
        )
        .unwrap();
    assert!(mat_with.vault_enabled);
    assert_eq!(secs_with.vault.len(), 1);
    assert_eq!(secs_with.vault[0].id, added.id);

    let (_, secs_without) = portable
        .into_profile(
            None,
            ProfileId::try_from("imported-2").unwrap(),
            "Imported 2".into(),
            Some(anclav_domain::VaultId::generate(&mut rng)),
            host.limits(),
            None,
        )
        .unwrap();
    assert!(secs_without.vault.is_empty());
}

#[test]
fn export_info_reports_has_secrets_even_when_vault_module_is_disabled() {
    use std::path::Path;

    use anclav_domain::{BundleError, BundleManifest};

    use crate::bundle::{
        DiskFileInfo, ProfileBundlePort, ProfileBundleService, StagedDisk, UnpackedBundle, WriteBundleRequest,
    };
    use crate::fakes::FakeProxies;
    use crate::ports::PortResult;

    struct StubBundles;
    impl ProfileBundlePort for StubBundles {
        fn now_unix(&self) -> u64 {
            1_750_000_000
        }
        fn disk_info(&self, _id: &ProfileId) -> PortResult<Option<DiskFileInfo>> {
            Ok(None)
        }
        fn write_bundle(&self, _req: WriteBundleRequest<'_>) -> PortResult<u64> {
            Ok(0)
        }
        fn inspect_bundle(&self, _p: &Path, _pw: &str) -> PortResult<BundleManifest> {
            Err(Box::new(BundleError::InvalidFormat))
        }
        fn unpack_bundle(&self, _p: &Path, _pw: &str, _: u64) -> PortResult<UnpackedBundle> {
            Err(Box::new(BundleError::InvalidFormat))
        }
        fn commit_disk(&self, _id: &ProfileId, _s: StagedDisk) -> PortResult<()> {
            Ok(())
        }
    }

    let store = FakeStore::default();
    let host = FakeHost;
    let vault = FakeVault::default();
    let runtime = FakeRuntime::default();
    let proxies = FakeProxies::default();
    let bundles = StubBundles;
    let mut rng = StdRng::seed_from_u64(31);
    let profiles = ProfileService::new(&store, &host, &vault);
    let p = profiles.create("VaultHidden", &mut rng).unwrap();
    let svc = ProfileVaultService {
        store: &store,
        vault: &vault,
    };
    svc.add(
        &p.id,
        VaultEntryInput {
            label: "Token".into(),
            username: String::new(),
            url: None,
            secret: VaultSecret::new("tok-123".into()),
            totp_secret: None,
            notes: None,
        },
        1_750_000_000,
    )
    .unwrap();
    profiles.set_vault_enabled(&p.id, false).unwrap();

    let bundle_svc = ProfileBundleService {
        profiles: &store,
        host: &host,
        vault: &vault,
        runtime: &runtime,
        proxies: &proxies,
        bundles: &bundles,
    };
    let info = bundle_svc.export_info(&p.id).unwrap();
    assert!(info.has_secrets);
}

fn sample_input(label: &str, username: &str, url: Option<&str>, secret: &str) -> VaultEntryInput {
    VaultEntryInput {
        label: label.to_owned(),
        username: username.to_owned(),
        url: url.map(str::to_owned),
        secret: VaultSecret::new(secret.to_owned()),
        totp_secret: None,
        notes: None,
    }
}

#[test]
fn bulk_import_deduplicates_case_insensitively_by_label_or_host_and_username() {
    let store = FakeStore::default();
    let host = FakeHost;
    let vault = FakeVault::default();
    let mut rng = StdRng::seed_from_u64(41);
    let profiles = ProfileService::new(&store, &host, &vault);
    let p = profiles.create("BulkBox", &mut rng).unwrap();
    let svc = ProfileVaultService {
        store: &store,
        vault: &vault,
    };

    // Existing manual entry for github.com + alice (custom label "GitHub").
    svc.add(
        &p.id,
        sample_input("GitHub", "Alice", Some("https://www.github.com/login"), "pw-0"),
        1_750_000_000,
    )
    .unwrap();
    // Existing entry matching normalized label directly.
    svc.add(
        &p.id,
        sample_input("example.org", "bob", Some("https://example.org"), "pw-1"),
        1_750_000_000,
    )
    .unwrap();

    let batch = vec![
        // Duplicate of GitHub via normalized URL host + case-insensitive username.
        sample_input("github.com", "alice", Some("https://github.com"), "pw-dup-1"),
        // Duplicate of example.org via label + case-insensitive username.
        sample_input("EXAMPLE.ORG", "BOB", Some("https://example.org"), "pw-dup-2"),
        // Same site, DIFFERENT username -> imported!
        sample_input("github.com", "carol", Some("https://github.com"), "pw-new-1"),
        // Duplicate within the same incoming batch -> skipped!
        sample_input("github.com", "CAROL", Some("https://github.com"), "pw-dup-3"),
        // Brand new site -> imported!
        sample_input(
            "news.ycombinator.com",
            "dave",
            Some("https://news.ycombinator.com"),
            "pw-new-2",
        ),
    ];

    let outcome = svc.add_many_dedup(&p.id, batch, 1_750_000_100).unwrap();
    assert_eq!(outcome.imported, 2);
    assert_eq!(outcome.duplicates, 3);
    assert_eq!(outcome.limit_reached, 0);
    assert!(!outcome.primary_password_protected);
    assert_eq!(outcome.entries.len(), 4);
    assert!(
        outcome
            .entries
            .iter()
            .any(|e| e.label == "github.com" && e.username == "carol")
    );
    assert!(
        outcome
            .entries
            .iter()
            .any(|e| e.label == "news.ycombinator.com" && e.username == "dave")
    );

    // Re-running the same batch skips all entries cleanly.
    let rerun = svc
        .add_many_dedup(
            &p.id,
            vec![sample_input(
                "news.ycombinator.com",
                "dave",
                Some("https://news.ycombinator.com"),
                "pw-new-2",
            )],
            1_750_000_200,
        )
        .unwrap();
    assert_eq!(rerun.imported, 0);
    assert_eq!(rerun.duplicates, 1);
    assert_eq!(rerun.limit_reached, 0);
    assert_eq!(rerun.entries.len(), 4);
}

#[test]
fn bulk_import_respects_vault_entries_max_without_failing_batch() {
    let store = FakeStore::default();
    let host = FakeHost;
    let vault = FakeVault::default();
    let mut rng = StdRng::seed_from_u64(43);
    let profiles = ProfileService::new(&store, &host, &vault);
    let p = profiles.create("CapBox", &mut rng).unwrap();
    let svc = ProfileVaultService {
        store: &store,
        vault: &vault,
    };

    // Pre-fill up to VAULT_ENTRIES_MAX - 2 in one batch.
    let seed_count = VAULT_ENTRIES_MAX - 2;
    let initial: Vec<VaultEntryInput> = (0..seed_count)
        .map(|i| {
            sample_input(
                &format!("site-{i}.test"),
                "user",
                Some(&format!("https://site-{i}.test")),
                "pw",
            )
        })
        .collect();
    let seeded = svc.add_many_dedup(&p.id, initial, 1_750_000_000).unwrap();
    assert_eq!(seeded.imported, seed_count);
    assert_eq!(seeded.duplicates, 0);
    assert_eq!(seeded.limit_reached, 0);

    // Attempt to import 5 more distinct entries -> only 2 fit, 3 hit limit gracefully.
    let overflow: Vec<VaultEntryInput> = (0..5)
        .map(|i| {
            sample_input(
                &format!("extra-{i}.test"),
                "user",
                Some(&format!("https://extra-{i}.test")),
                "pw",
            )
        })
        .collect();
    let outcome = svc.add_many_dedup(&p.id, overflow, 1_750_000_001).unwrap();
    assert_eq!(outcome.imported, 2);
    assert_eq!(outcome.duplicates, 0);
    assert_eq!(outcome.limit_reached, 3);
    assert_eq!(outcome.entries.len(), VAULT_ENTRIES_MAX);
}
