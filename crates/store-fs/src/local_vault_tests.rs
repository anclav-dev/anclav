use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Barrier, Mutex};
use std::time::Duration;

use anclav_app::{
    MoveItem, MoveKey, ProxyVault, SecretStore, SecretVault, ServerVault, StoreKind, StoreState, StoreStatus,
    move_secrets,
};
use anclav_domain::{
    Exit, PrivateKey, ProfileSecrets, ProxyId, ProxySecrets, ServerId, ServerSecrets, VaultId,
};
use rand::SeedableRng;

use super::*;
use crate::vault_migrate::LegacySource;

#[path = "local_vault_copies_tests.rs"]
mod copies;
#[path = "local_vault_roundtrip_tests.rs"]
mod roundtrip;

#[derive(Debug, Default)]
pub(crate) struct MockKeys {
    items: Mutex<BTreeMap<String, MasterKey>>,
    pub(crate) legacy_items: Mutex<BTreeMap<String, MasterKey>>,
    pub(crate) loads: AtomicUsize,
    pub(crate) stores: AtomicUsize,
    pub(crate) fail_store: AtomicBool,
}

impl MockKeys {
    pub(crate) fn has(&self, account: &str) -> bool {
        self.items.lock().unwrap().contains_key(account)
    }
}

impl MasterKeyProvider for MockKeys {
    fn load(&self, account: &str) -> PortResult<Option<MasterKey>> {
        self.loads.fetch_add(1, Ordering::SeqCst);
        Ok(self.items.lock().unwrap().get(account).cloned())
    }

    fn load_legacy(&self, account: &str) -> PortResult<Option<MasterKey>> {
        Ok(self.legacy_items.lock().unwrap().get(account).cloned())
    }

    fn store(&self, account: &str, key: &MasterKey) -> PortResult<()> {
        if self.fail_store.load(Ordering::SeqCst) {
            return Err("mock keychain store denied".into());
        }
        self.stores.fetch_add(1, Ordering::SeqCst);
        self.items.lock().unwrap().insert(account.to_owned(), key.clone());
        Ok(())
    }

    fn delete(&self, account: &str) -> PortResult<()> {
        self.items.lock().unwrap().remove(account);
        Ok(())
    }
}

#[derive(Debug, Default)]
pub(crate) struct NoLegacy;

impl LegacySource for NoLegacy {
    fn accounts(&self, _: &'static str) -> PortResult<Vec<String>> {
        Ok(Vec::new())
    }
    fn read_profile(&self, _: &'static str, _: &str) -> PortResult<ProfileSecrets> {
        Ok(ProfileSecrets::default())
    }
    fn read_server(&self, _: &'static str, _: &str) -> PortResult<ServerSecrets> {
        Ok(ServerSecrets::default())
    }
    fn delete(&self, _: &'static str, _: &str) -> PortResult<()> {
        Ok(())
    }
}

pub(crate) fn profile_secret(pw: &str) -> ProfileSecrets {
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

pub(crate) fn vault_id(seed: u64) -> VaultId {
    VaultId::generate(&mut rand::rngs::StdRng::seed_from_u64(seed))
}

fn server_id(seed: u64) -> ServerId {
    ServerId::generate(&mut rand::rngs::StdRng::seed_from_u64(seed))
}

#[derive(Debug)]
struct StoreWrap {
    vault: LocalVault,
    place: String,
}

impl SecretVault for StoreWrap {
    fn get(&self, key: &VaultId) -> PortResult<ProfileSecrets> {
        SecretVault::get(&self.vault, key)
    }
    fn set(&self, key: &VaultId, secrets: &ProfileSecrets) -> PortResult<()> {
        SecretVault::set(&self.vault, key, secrets)
    }
    fn keys(&self) -> PortResult<Vec<VaultId>> {
        SecretVault::keys(&self.vault)
    }
}

impl ServerVault for StoreWrap {
    fn get(&self, id: &ServerId) -> PortResult<ServerSecrets> {
        ServerVault::get(&self.vault, id)
    }
    fn set(&self, id: &ServerId, secrets: &ServerSecrets) -> PortResult<()> {
        ServerVault::set(&self.vault, id, secrets)
    }
}

impl ProxyVault for StoreWrap {
    fn get(&self, id: &ProxyId) -> PortResult<ProxySecrets> {
        ProxyVault::get(&self.vault, id)
    }
    fn set(&self, id: &ProxyId, secrets: &ProxySecrets) -> PortResult<()> {
        ProxyVault::set(&self.vault, id, secrets)
    }
}

impl SecretStore for StoreWrap {
    fn kind(&self) -> StoreKind {
        StoreKind::Keychain
    }
    fn status(&self) -> StoreStatus {
        StoreStatus {
            kind: StoreKind::Keychain,
            version: None,
            state: StoreState::Ready,
        }
    }
    fn unlock(&self, _: Option<&str>) -> PortResult<()> {
        Ok(())
    }
    fn place(&self) -> PortResult<String> {
        Ok(self.place.clone())
    }
    fn finish_move_out(&self) -> PortResult<()> {
        self.vault.finish_move_out()
    }
}

#[test]
fn move_out_removes_vault_only_after_verified_move_and_keeps_master_key() {
    let dir_from = tempfile::tempdir().unwrap();
    let dir_to = tempfile::tempdir().unwrap();
    let keys = Arc::new(MockKeys::default());
    let legacy = Arc::new(NoLegacy);
    let scope_from = "1111aaaa2222bbbb";
    let scope_to = "3333cccc4444dddd";

    let from = StoreWrap {
        vault: LocalVault::with_backends(
            dir_from.path().to_owned(),
            scope_from.into(),
            false,
            keys.clone(),
            legacy.clone(),
        ),
        place: "from".into(),
    };
    let to = StoreWrap {
        vault: LocalVault::with_backends(
            dir_to.path().to_owned(),
            scope_to.into(),
            false,
            keys.clone(),
            legacy,
        ),
        place: "to".into(),
    };
    let k = vault_id(30);
    SecretVault::set(&from, &k, &profile_secret("moved-pw")).unwrap();

    // Non-empty vault refuses finish_move_out.
    from.finish_move_out().unwrap();
    assert!(dir_from.path().join(VAULT_FILE).exists());
    assert!(keys.has(&master_account(scope_from)));

    // Full move_secrets verifies read-back in `to`, empties `from` and deletes
    // `vault.enc`; the master key stays for copies of the data directory (A-04).
    let items = vec![MoveItem {
        key: MoveKey::Profile(k.clone()),
        name: Some("dev".into()),
    }];
    let done = move_secrets(&from, &to, &items, || Ok(()), |_, _| {}).unwrap();
    assert_eq!(done.moved, 1);
    assert_eq!(SecretVault::get(&to, &k).unwrap(), profile_secret("moved-pw"));
    assert!(!dir_from.path().join(VAULT_FILE).exists());
    assert!(keys.has(&master_account(scope_from)));
    assert!(keys.has(&master_account(scope_to)));
}

#[test]
fn rekey_migrates_copied_vault_to_new_scope_without_deleting_old_key() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Arc::new(MockKeys::default());
    let legacy = Arc::new(NoLegacy);
    let old_scope = "9999000011112222";
    let new_scope = "8888777766665555";
    let old = LocalVault::with_backends(
        dir.path().to_owned(),
        old_scope.into(),
        false,
        keys.clone(),
        legacy,
    );
    let k = vault_id(40);
    SecretVault::set(&old, &k, &profile_secret("keep-me")).unwrap();

    // Failed scope commit restores old ciphertext and deletes the unused new key.
    assert!(
        old.rekey(new_scope, || Err(io::Error::other("disk full")))
            .is_err()
    );
    assert!(!keys.has(&master_account(new_scope)));
    assert_eq!(SecretVault::get(&old, &k).unwrap(), profile_secret("keep-me"));

    // Successful rekey re-encrypts with new scope & master key while keeping old master key.
    let fresh = old.rekey(new_scope, || Ok(())).unwrap();
    assert!(keys.has(&master_account(old_scope)));
    assert!(keys.has(&master_account(new_scope)));
    assert_eq!(SecretVault::get(&fresh, &k).unwrap(), profile_secret("keep-me"));
    // Old vault can no longer decrypt the rekeyed file (scope AAD + key changed).
    assert!(SecretVault::get(&old, &k).is_err());
}

#[test]
fn shared_scope_finish_move_out_removes_vault_file_but_keeps_shared_master_key() {
    let (dir, keys) = (tempfile::tempdir().unwrap(), Arc::new(MockKeys::default()));
    let (scope, k) = ("a1b2c3d4e5f60708", vault_id(50));
    let vault = LocalVault::with_backends(
        dir.path().to_owned(),
        scope.into(),
        true,
        keys.clone(),
        Arc::new(NoLegacy),
    );
    SecretVault::set(&vault, &k, &profile_secret("tmp")).unwrap();
    SecretVault::set(&vault, &k, &ProfileSecrets::default()).unwrap();
    assert!(dir.path().join(VAULT_FILE).exists() && keys.has(&master_account(scope)));
    vault.finish_move_out().unwrap();
    assert!(!dir.path().join(VAULT_FILE).exists() && keys.has(&master_account(scope)));
}

#[derive(Debug)]
struct SlowKeys {
    inner: Arc<MockKeys>,
    delay: Duration,
}

impl MasterKeyProvider for SlowKeys {
    fn load(&self, account: &str) -> PortResult<Option<MasterKey>> {
        std::thread::sleep(self.delay);
        self.inner.load(account)
    }

    fn load_legacy(&self, account: &str) -> PortResult<Option<MasterKey>> {
        self.inner.load_legacy(account)
    }

    fn store(&self, account: &str, key: &MasterKey) -> PortResult<()> {
        self.inner.store(account, key)
    }

    fn delete(&self, account: &str) -> PortResult<()> {
        self.inner.delete(account)
    }
}

#[test]
fn concurrent_cold_and_rotated_reads_load_master_key_only_once() {
    const READERS: usize = 4;
    const LOAD_DELAY: Duration = Duration::from_millis(40);

    let dir = tempfile::tempdir().unwrap();
    let keys = Arc::new(MockKeys::default());
    let legacy = Arc::new(NoLegacy);
    let scope = "deadbeefcafebabe";
    let k = vault_id(70);

    let writer = LocalVault::with_backends(
        dir.path().to_owned(),
        scope.into(),
        false,
        keys.clone(),
        legacy.clone(),
    );
    SecretVault::set(&writer, &k, &profile_secret("cold-pw")).unwrap();

    let slow = Arc::new(SlowKeys {
        inner: keys.clone(),
        delay: LOAD_DELAY,
    });
    let cold = LocalVault::with_backends(dir.path().to_owned(), scope.into(), false, slow, legacy.clone());

    // Cold cache: 4 concurrent readers behind a barrier must trigger exactly 1 Keychain load.
    let loads_before_cold = keys.loads.load(Ordering::SeqCst);
    let barrier = Barrier::new(READERS);
    std::thread::scope(|s| {
        for _ in 0..READERS {
            s.spawn(|| {
                barrier.wait();
                assert_eq!(SecretVault::get(&cold, &k).unwrap(), profile_secret("cold-pw"));
            });
        }
    });
    assert_eq!(keys.loads.load(Ordering::SeqCst), loads_before_cold + 1);

    // External key rotation: 4 concurrent readers holding the stale cached key must reload only once.
    let cli = LocalVault::with_backends(dir.path().to_owned(), scope.into(), false, keys.clone(), legacy);
    SecretVault::set(&cli, &k, &ProfileSecrets::default()).unwrap();
    cli.finish_move_out().unwrap();
    // The master key outlives a move out (copies need it): rotate it by hand.
    keys.delete(&master_account(scope)).unwrap();
    SecretVault::set(&cli, &k, &profile_secret("rotated-pw")).unwrap();

    let loads_before_retry = keys.loads.load(Ordering::SeqCst);
    let retry_barrier = Barrier::new(READERS);
    std::thread::scope(|s| {
        for _ in 0..READERS {
            s.spawn(|| {
                retry_barrier.wait();
                assert_eq!(SecretVault::get(&cold, &k).unwrap(), profile_secret("rotated-pw"));
            });
        }
    });
    assert_eq!(keys.loads.load(Ordering::SeqCst), loads_before_retry + 1);
}
