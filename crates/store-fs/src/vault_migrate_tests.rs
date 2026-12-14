use std::collections::BTreeMap;
use std::io;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

use anclav_app::{SecretVault, ServerVault};
use anclav_domain::{Exit, PrivateKey, ProfileSecrets, ServerId, ServerSecrets, VaultId};
use rand::SeedableRng;

use super::*;
use crate::local_vault::tests::MockKeys;
use crate::local_vault::{LocalVault, VAULT_FILE};

#[derive(Debug, Default)]
struct MockLegacy {
    profiles: Mutex<BTreeMap<(&'static str, String), ProfileSecrets>>,
    servers: Mutex<BTreeMap<(&'static str, String), ServerSecrets>>,
    deleted: Mutex<Vec<(&'static str, String)>>,
    fail_read_account: Mutex<Option<String>>,
}

impl LegacySource for MockLegacy {
    fn accounts(&self, service: &'static str) -> PortResult<Vec<String>> {
        let mut out: Vec<String> = self
            .profiles
            .lock()
            .unwrap()
            .keys()
            .filter(|(s, _)| *s == service)
            .map(|(_, a)| a.clone())
            .collect();
        out.extend(
            self.servers
                .lock()
                .unwrap()
                .keys()
                .filter(|(s, _)| *s == service)
                .map(|(_, a)| a.clone()),
        );
        Ok(out)
    }

    fn read_profile(&self, service: &'static str, account: &str) -> PortResult<ProfileSecrets> {
        if self.fail_read_account.lock().unwrap().as_deref() == Some(account) {
            return Err("user cancelled keychain prompt".into());
        }
        Ok(self
            .profiles
            .lock()
            .unwrap()
            .get(&(service, account.to_owned()))
            .cloned()
            .unwrap_or_default())
    }

    fn read_server(&self, service: &'static str, account: &str) -> PortResult<ServerSecrets> {
        if self.fail_read_account.lock().unwrap().as_deref() == Some(account) {
            return Err("user cancelled keychain prompt".into());
        }
        Ok(self
            .servers
            .lock()
            .unwrap()
            .get(&(service, account.to_owned()))
            .cloned()
            .unwrap_or_default())
    }

    fn delete(&self, service: &'static str, account: &str) -> PortResult<()> {
        self.profiles
            .lock()
            .unwrap()
            .remove(&(service, account.to_owned()));
        self.servers
            .lock()
            .unwrap()
            .remove(&(service, account.to_owned()));
        self.deleted.lock().unwrap().push((service, account.to_owned()));
        Ok(())
    }
}

fn profile_secret(pw: &str) -> ProfileSecrets {
    let exit = format!("socks5://alice:{pw}@127.0.0.1:1080")
        .parse::<Exit>()
        .unwrap()
        .split()
        .1;
    ProfileSecrets {
        exit,
        ..ProfileSecrets::default()
    }
}

fn server_secret(key: &str) -> ServerSecrets {
    ServerSecrets {
        key: Some(PrivateKey(key.to_owned())),
        ..ServerSecrets::default()
    }
}

fn vault_id(seed: u64) -> VaultId {
    VaultId::generate(&mut rand::rngs::StdRng::seed_from_u64(seed))
}

fn server_id(seed: u64) -> ServerId {
    ServerId::generate(&mut rand::rngs::StdRng::seed_from_u64(seed))
}

#[test]
fn lazy_migration_cleans_anclav_only_and_never_deletes_enclave_items() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Arc::new(MockKeys::default());
    let legacy = Arc::new(MockLegacy::default());
    let (scope, other_scope) = ("aaaa1111bbbb2222", "cccc3333dddd4444");
    let (p_new, p_old, p_both) = (vault_id(10), vault_id(11), vault_id(12));
    let (s_new, s_old) = (server_id(13), server_id(14));
    {
        let mut p = legacy.profiles.lock().unwrap();
        for (svc, acct, pw) in [
            (KEYCHAIN_SERVICE, format!("{scope}.{p_new}"), "anclav-pw"),
            ("enclave.exit", format!("{scope}.{p_old}"), "enclave-pw"),
            ("enclave.exit", format!("{scope}.{p_both}"), "stale-pw"),
            (KEYCHAIN_SERVICE, format!("{scope}.{p_both}"), "fresh-pw"),
            (KEYCHAIN_SERVICE, format!("{other_scope}.{p_new}"), "other-pw"),
        ] {
            p.insert((svc, acct), profile_secret(pw));
        }
        let mut s = legacy.servers.lock().unwrap();
        for (svc, id, key) in [
            (SERVER_SERVICE, &s_new, "srv-key"),
            ("enclave.server", &s_old, "old-srv-key"),
        ] {
            s.insert((svc, format!("{scope}.{id}")), server_secret(key));
        }
    }

    let vault = LocalVault::with_backends(
        dir.path().to_owned(),
        scope.into(),
        false,
        keys.clone(),
        legacy.clone(),
    );
    for (id, pw) in [
        (&p_new, "anclav-pw"),
        (&p_old, "enclave-pw"),
        (&p_both, "fresh-pw"),
    ] {
        assert_eq!(SecretVault::get(&vault, id).unwrap(), profile_secret(pw));
    }
    for (id, key) in [(&s_new, "srv-key"), (&s_old, "old-srv-key")] {
        assert_eq!(ServerVault::get(&vault, id).unwrap(), server_secret(key));
    }

    assert!(dir.path().join(VAULT_FILE).is_file() && keys.has(&master_account(scope)));

    // `anclav.*` for this scope were deleted; `enclave.*` and other scopes MUST stay untouched.
    let remaining_profiles: Vec<_> = legacy.profiles.lock().unwrap().keys().cloned().collect();
    for kept in [
        ("enclave.exit", format!("{scope}.{p_old}")),
        ("enclave.exit", format!("{scope}.{p_both}")),
        (KEYCHAIN_SERVICE, format!("{other_scope}.{p_new}")),
    ] {
        assert!(remaining_profiles.contains(&kept), "missing {kept:?}");
    }
    assert_eq!(remaining_profiles.len(), 3);

    let remaining_servers: Vec<_> = legacy.servers.lock().unwrap().keys().cloned().collect();
    assert!(remaining_servers.contains(&("enclave.server", format!("{scope}.{s_old}"))));
    assert_eq!(remaining_servers.len(), 1);
}

#[test]
fn migration_failure_leaves_legacy_items_and_disk_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Arc::new(MockKeys::default());
    let legacy = Arc::new(MockLegacy::default());
    let scope = "eeee1111ffff2222";
    let (p1, p2) = (vault_id(20), vault_id(21));
    let acct1 = format!("{scope}.{p1}");
    let acct2 = format!("{scope}.{p2}");
    {
        let mut p = legacy.profiles.lock().unwrap();
        p.insert((KEYCHAIN_SERVICE, acct1), profile_secret("one"));
        p.insert((KEYCHAIN_SERVICE, acct2.clone()), profile_secret("two"));
    }
    *legacy.fail_read_account.lock().unwrap() = Some(acct2);

    let vault = LocalVault::with_backends(
        dir.path().to_owned(),
        scope.into(),
        false,
        keys.clone(),
        legacy.clone(),
    );
    assert!(SecretVault::get(&vault, &p1).is_err());
    assert!(!dir.path().join(VAULT_FILE).exists());
    assert!(legacy.deleted.lock().unwrap().is_empty());
    assert_eq!(legacy.profiles.lock().unwrap().len(), 2);

    *legacy.fail_read_account.lock().unwrap() = None;
    keys.fail_store.store(true, Ordering::SeqCst);
    assert!(SecretVault::get(&vault, &p1).is_err());
    assert!(!dir.path().join(VAULT_FILE).exists());
    assert!(legacy.deleted.lock().unwrap().is_empty());
    assert_eq!(legacy.profiles.lock().unwrap().len(), 2);
}

#[test]
fn copied_dir_shared_scope_keeps_legacy_items_and_rekey_is_strictly_readonly_on_old_scope() {
    let dir_migrate = tempfile::tempdir().unwrap();
    let dir_rekey = tempfile::tempdir().unwrap();
    let keys = Arc::new(MockKeys::default());
    let legacy = Arc::new(MockLegacy::default());
    let old_scope = "1234abcd5678ef00";
    let new_scope = "fedcba9876543210";
    let (p1, s1) = (vault_id(30), server_id(31));
    {
        legacy.profiles.lock().unwrap().insert(
            (KEYCHAIN_SERVICE, format!("{old_scope}.{p1}")),
            profile_secret("orig"),
        );
        legacy.servers.lock().unwrap().insert(
            (SERVER_SERVICE, format!("{old_scope}.{s1}")),
            server_secret("orig-k"),
        );
    }

    // Rekeying a copied dir BEFORE `vault.enc` exists reads legacy items strictly read-only:
    // never creates `old_scope.master`, never deletes legacy items, and removes `vault.enc`
    // cleanly if `commit_scope` fails.
    let copy_rekey = LocalVault::with_backends(
        dir_rekey.path().to_owned(),
        old_scope.into(),
        true,
        keys.clone(),
        legacy.clone(),
    );
    assert!(
        copy_rekey
            .rekey(new_scope, || Err(io::Error::other("scope write failed")))
            .is_err()
    );
    assert!(!dir_rekey.path().join(VAULT_FILE).exists());
    assert!(!keys.has(&master_account(old_scope)));
    assert!(!keys.has(&master_account(new_scope)));
    assert!(legacy.deleted.lock().unwrap().is_empty());

    let owned = copy_rekey.rekey(new_scope, || Ok(())).unwrap();
    assert!(!keys.has(&master_account(old_scope)));
    assert!(keys.has(&master_account(new_scope)));
    assert!(legacy.deleted.lock().unwrap().is_empty());
    assert_eq!(SecretVault::get(&owned, &p1).unwrap(), profile_secret("orig"));
    assert_eq!(ServerVault::get(&owned, &s1).unwrap(), server_secret("orig-k"));

    // Accessing a copied dir directly (`shared_scope = true`) migrates into its own `vault.enc`
    // without deleting the original directory's legacy items.
    let copy_mig = LocalVault::with_backends(
        dir_migrate.path().to_owned(),
        old_scope.into(),
        true,
        keys.clone(),
        legacy.clone(),
    );
    assert_eq!(SecretVault::get(&copy_mig, &p1).unwrap(), profile_secret("orig"));
    assert!(legacy.deleted.lock().unwrap().is_empty());
    assert_eq!(legacy.profiles.lock().unwrap().len(), 1);
    assert_eq!(legacy.servers.lock().unwrap().len(), 1);
}

#[test]
fn default_entry_secrets_live_in_local_vault_migrate_rekey_and_move() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Arc::new(MockKeys::default());
    let legacy = Arc::new(MockLegacy::default());
    let scope = "abcd1234abcd1234";
    let new_scope = "5678ef005678ef00";
    let default_key = VaultId::default_entry();
    let entry_secret = ProfileSecrets {
        entry: anclav_domain::ExitSecrets {
            proxy_password: Some("entry-hop-pw".into()),
            ..anclav_domain::ExitSecrets::default()
        },
        ..ProfileSecrets::default()
    };
    legacy.profiles.lock().unwrap().insert(
        (KEYCHAIN_SERVICE, format!("{scope}.{default_key}")),
        entry_secret.clone(),
    );

    // Migrates legacy default-entry secret into `vault.enc`.
    let vault = LocalVault::with_backends(
        dir.path().to_owned(),
        scope.into(),
        false,
        keys.clone(),
        legacy.clone(),
    );
    assert_eq!(SecretVault::get(&vault, &default_key).unwrap(), entry_secret);
    assert!(SecretVault::keys(&vault).unwrap().contains(&default_key));
    assert!(legacy.profiles.lock().unwrap().is_empty());

    // `secrets_to_move` lists `VaultId::default_entry()` with a clear label.
    let items = anclav_app::secrets_to_move(
        &crate::FsProfiles::new(crate::Layout::new(dir.path().to_owned())),
        &crate::FsServers::new(crate::Layout::new(dir.path().to_owned())),
        &crate::FsProxyStore::new(crate::Layout::new(dir.path().to_owned())),
        &vault,
    )
    .unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].key, anclav_app::MoveKey::Profile(default_key.clone()));
    assert_eq!(items[0].name.as_deref(), Some("Default entry hop"));

    // Rekey preserves `VaultId::default_entry()` under the new scope.
    let rekeyed = vault.rekey(new_scope, || Ok(())).unwrap();
    assert_eq!(SecretVault::get(&rekeyed, &default_key).unwrap(), entry_secret);
}
