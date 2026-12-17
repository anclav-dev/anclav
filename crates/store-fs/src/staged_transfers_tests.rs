use std::collections::HashMap;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use anclav_app::{
    AdapterError, DeviceHints, STAGED_TRANSFER_TTL_SECS, STAGED_TRANSFERS_MAX, TransferCookie,
    summarize_staged_domains,
};
use anclav_domain::{ProfileSecrets, SameSite, ServerSecrets};

use super::*;
use crate::local_vault::LocalVault;
use crate::staged_transfers_crypto::{STAGED_TRANSFER_MAGIC, StagedTransferKey, StagedTransferKeyProvider};
use crate::vault_crypto::{MasterKey, MasterKeyProvider};
use crate::vault_migrate::LegacySource;

fn sample_transfer(id: &str, created_at_unix: u64) -> StagedTransfer {
    let cookies = vec![TransferCookie {
        domain: ".claude.ai".to_owned(),
        host_only: false,
        path: "/".to_owned(),
        name: "superSecretSessionKey".to_owned(),
        value: "sk-ant-sid01-very-secret-cookie".to_owned(),
        expiry: Some(1_900_000_000),
        session: false,
        secure: true,
        http_only: true,
        same_site: SameSite::Lax,
    }];
    StagedTransfer {
        id: id.to_owned(),
        created_at_unix,
        source_url: Some("https://claude.ai/chat/private-room".to_owned()),
        domains: summarize_staged_domains(&cookies),
        cookies,
        hints: DeviceHints {
            language: Some("en-US".to_owned()),
            timezone: Some("Europe/Berlin".to_owned()),
            screen: Some((1920, 1080)),
            cores: Some(8),
            os: Some("macos".to_owned()),
            user_agent: Some("Mozilla/5.0".to_owned()),
        },
        preferred_profile_id: Some("work-1".to_owned()),
    }
}

fn hex_id(n: u8) -> String {
    format!("{n:02x}").repeat(16)
}

fn test_key(seed: u8) -> StagedTransferKey {
    StagedTransferKey::derive_from_master(&[seed; 32], "test-scope-0001").unwrap()
}

#[derive(Debug)]
struct CountingKeyProvider {
    key: StagedTransferKey,
    calls: AtomicUsize,
}

impl StagedTransferKeyProvider for CountingKeyProvider {
    fn staged_transfer_key(&self) -> Result<StagedTransferKey, AdapterError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(self.key.clone())
    }
}

#[derive(Debug, Default)]
struct MemMasterKeys(Mutex<HashMap<String, MasterKey>>);

impl MasterKeyProvider for MemMasterKeys {
    fn load(&self, account: &str) -> Result<Option<MasterKey>, AdapterError> {
        Ok(self.0.lock().unwrap().get(account).cloned())
    }
    fn store(&self, account: &str, key: &MasterKey) -> Result<(), AdapterError> {
        self.0.lock().unwrap().insert(account.to_owned(), key.clone());
        Ok(())
    }
    fn delete(&self, account: &str) -> Result<(), AdapterError> {
        self.0.lock().unwrap().remove(account);
        Ok(())
    }
}

#[derive(Debug, Default)]
struct EmptyLegacy;

impl LegacySource for EmptyLegacy {
    fn accounts(&self, _: &'static str) -> Result<Vec<String>, AdapterError> {
        Ok(Vec::new())
    }
    fn read_profile(&self, _: &'static str, _: &str) -> Result<ProfileSecrets, AdapterError> {
        Ok(ProfileSecrets::default())
    }
    fn read_server(&self, _: &'static str, _: &str) -> Result<ServerSecrets, AdapterError> {
        Ok(ServerSecrets::default())
    }
    fn delete(&self, _: &'static str, _: &str) -> Result<(), AdapterError> {
        Ok(())
    }
}

#[test]
fn encrypted_at_rest_never_stores_plaintext_cookies_and_round_trips_across_instances() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("pending-transfers");
    let writer = FsStagedTransferStore::with_key(&dir, test_key(0x11));
    let reader = FsStagedTransferStore::with_key(&dir, test_key(0x11));
    let now = 10_000;
    let id1 = hex_id(1);
    let id2 = hex_id(2);

    writer.save_at(&sample_transfer(&id1, now - 10), now).unwrap();
    writer
        .save_at(&sample_transfer(&id2, now - STAGED_TRANSFER_TTL_SECS - 1), now)
        .unwrap();

    let dir_mode = fs::metadata(writer.dir()).unwrap().permissions().mode() & 0o777;
    assert_eq!(dir_mode, 0o700);
    let enc_path = dir.join(format!("{id1}.enc"));
    let file_mode = fs::metadata(&enc_path).unwrap().permissions().mode() & 0o777;
    assert_eq!(file_mode, 0o600);
    assert!(!dir.join(format!("{id1}.json")).exists());

    // Raw ciphertext on disk must start with magic and contain zero cookie names/values/URLs.
    let raw = fs::read(&enc_path).unwrap();
    assert!(raw.starts_with(&STAGED_TRANSFER_MAGIC));
    let lossy = String::from_utf8_lossy(&raw);
    for forbidden in [
        "superSecretSessionKey",
        "sk-ant-sid01-very-secret-cookie",
        "claude.ai",
        "private-room",
    ] {
        assert!(!lossy.contains(forbidden), "plaintext leaked {forbidden}");
    }

    // Separate reader instance prunes expired id2 and decrypts id1 cleanly.
    let list = reader.list_at(now).unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].id, id1);
    assert!(!dir.join(format!("{id2}.enc")).exists());

    let loaded = reader.get_at(&id1, now).unwrap().unwrap();
    assert_eq!(loaded.cookies[0].name, "superSecretSessionKey");
    assert_eq!(loaded.cookies[0].value, "sk-ant-sid01-very-secret-cookie");
    assert_eq!(loaded.hints.os.as_deref(), Some("macos"));
    assert_eq!(loaded.preferred_profile_id.as_deref(), Some("work-1"));

    // Deleting on consume removes immediately and is idempotent.
    reader.delete(&id1).unwrap();
    reader.delete(&id1).unwrap();
    assert!(!enc_path.exists());
    assert!(reader.get_at(&id1, now).unwrap().is_none());
}

#[test]
fn rejects_tampered_ciphertext_swapped_ids_wrong_key_and_purges_legacy_plaintext() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("pending-transfers");
    let store = FsStagedTransferStore::with_key(&dir, test_key(0x22));
    let other_key_store = FsStagedTransferStore::with_key(&dir, test_key(0x99));
    let now = 20_000;
    let id1 = hex_id(1);
    let id2 = hex_id(2);

    store.save_at(&sample_transfer(&id1, now), now).unwrap();
    let orig_bytes = fs::read(dir.join(format!("{id1}.enc"))).unwrap();

    // Swapping a valid ciphertext blob to another ID must fail AAD authentication.
    fs::write(dir.join(format!("{id2}.enc")), &orig_bytes).unwrap();
    assert!(matches!(
        store.get_at(&id2, now),
        Err(StagedTransferStoreError::Corrupt)
    ));
    store.delete(&id2).unwrap();

    // Wrong key must fail closed.
    assert!(matches!(
        other_key_store.get_at(&id1, now),
        Err(StagedTransferStoreError::Corrupt)
    ));

    // Flipping a single ciphertext bit must fail closed without leaking secrets.
    let mut tampered = orig_bytes;
    let last = tampered.len() - 1;
    tampered[last] ^= 0x01;
    fs::write(dir.join(format!("{id1}.enc")), &tampered).unwrap();
    let err = store.get_at(&id1, now).unwrap_err();
    assert!(matches!(err, StagedTransferStoreError::Corrupt));
    assert!(!err.to_string().contains("sk-ant-sid01-very-secret-cookie"));

    // Legacy plaintext .json files are refused and securely deleted on get and list.
    let legacy_id = hex_id(0xaa);
    let legacy_path = dir.join(format!("{legacy_id}.json"));
    fs::write(
        &legacy_path,
        r#"{"id":"legacy","cookies":[{"name":"sessionKey","value":"sk-legacy-secret"}]}"#,
    )
    .unwrap();
    assert!(store.get_at(&legacy_id, now).unwrap().is_none());
    assert!(!legacy_path.exists());

    let legacy_id2 = hex_id(0xab);
    let legacy_path2 = dir.join(format!("{legacy_id2}.json"));
    fs::write(&legacy_path2, r#"{"secret":"sk-legacy-secret"}"#).unwrap();
    let _ = store.list_at(now).unwrap();
    assert!(!legacy_path2.exists());

    // Unencrypted plaintext written with .enc suffix is rejected and deleted immediately.
    let plain_enc_id = hex_id(0xac);
    let plain_enc_path = dir.join(format!("{plain_enc_id}.enc"));
    fs::write(&plain_enc_path, r#"{"secret":"sk-secret-token-never-leak"}"#).unwrap();
    let err = store.get_at(&plain_enc_id, now).unwrap_err();
    assert!(matches!(err, StagedTransferStoreError::Corrupt));
    assert!(!err.to_string().contains("sk-secret-token-never-leak"));
    assert!(!plain_enc_path.exists());
}

#[test]
fn separate_local_vault_instances_share_same_derived_key_for_native_host_and_desktop() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    fs::create_dir_all(&home).unwrap();
    let pending = home.join("pending-transfers");
    let shared_keys = Arc::new(MemMasterKeys::default());
    let legacy = Arc::new(EmptyLegacy);

    let native_host_vault = Arc::new(LocalVault::with_backends(
        home.clone(),
        "scope-deadbeef01".to_owned(),
        false,
        Arc::clone(&shared_keys) as Arc<dyn MasterKeyProvider>,
        Arc::clone(&legacy) as Arc<dyn LegacySource>,
    ));
    let desktop_vault = Arc::new(LocalVault::with_backends(
        home,
        "scope-deadbeef01".to_owned(),
        false,
        shared_keys as Arc<dyn MasterKeyProvider>,
        legacy as Arc<dyn LegacySource>,
    ));

    let native_host_store = FsStagedTransferStore::new(&pending, native_host_vault);
    let desktop_store = FsStagedTransferStore::new(&pending, desktop_vault);

    let now = 30_000;
    let id = hex_id(0x55);
    native_host_store
        .save_at(&sample_transfer(&id, now), now)
        .unwrap();

    let consumed = desktop_store.get_at(&id, now).unwrap().unwrap();
    assert_eq!(consumed.id, id);
    assert_eq!(consumed.cookies[0].value, "sk-ant-sid01-very-secret-cookie");
    desktop_store.delete(&id).unwrap();
    assert!(desktop_store.list_at(now).unwrap().is_empty());
}

#[test]
fn enforces_max_pending_cap_rejects_symlinks_and_skips_key_load_when_empty() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("pending-transfers");
    let provider = Arc::new(CountingKeyProvider {
        key: test_key(0x33),
        calls: AtomicUsize::new(0),
    });
    let store = FsStagedTransferStore::new(&dir, Arc::clone(&provider) as Arc<dyn StagedTransferKeyProvider>);
    let now = 50_000;

    // Empty or non-existent dir never invokes the key provider.
    assert!(store.list_at(now).unwrap().is_empty());
    assert_eq!(provider.calls.load(Ordering::SeqCst), 0);

    for i in 0..=u8::try_from(STAGED_TRANSFERS_MAX + 2).unwrap() {
        let id = hex_id(i);
        store
            .save_at(&sample_transfer(&id, now + u64::from(i)), now + u64::from(i))
            .unwrap();
    }
    let list = store.list_at(now + 100).unwrap();
    assert_eq!(list.len(), STAGED_TRANSFERS_MAX);

    // Invalid IDs rejected.
    assert!(matches!(
        store.get("../escape"),
        Err(StagedTransferStoreError::InvalidId)
    ));
    assert!(matches!(
        store.delete("UPPERCASE00000000000000000000000"),
        Err(StagedTransferStoreError::InvalidId)
    ));

    // Symlinked file rejected via O_NOFOLLOW.
    let outside = tmp.path().join("outside.enc");
    fs::write(&outside, "{}").unwrap();
    let link_id = hex_id(0xfe);
    symlink(&outside, store.dir().join(format!("{link_id}.enc"))).unwrap();
    assert!(matches!(
        store.get_at(&link_id, now + 100),
        Err(StagedTransferStoreError::Symlink(_))
    ));
    assert!(matches!(
        store.delete(&link_id),
        Err(StagedTransferStoreError::Symlink(_))
    ));
}

#[derive(Debug)]
struct RotatingKeyProvider {
    cached: Mutex<StagedTransferKey>,
    fresh: StagedTransferKey,
    reloads: AtomicUsize,
}

impl StagedTransferKeyProvider for RotatingKeyProvider {
    fn staged_transfer_key(&self) -> Result<StagedTransferKey, AdapterError> {
        Ok(self.cached.lock().unwrap().clone())
    }

    fn reload_staged_transfer_key(&self) -> Result<Option<StagedTransferKey>, AdapterError> {
        self.reloads.fetch_add(1, Ordering::SeqCst);
        let mut slot = self.cached.lock().unwrap();
        *slot = self.fresh.clone();
        Ok(Some(self.fresh.clone()))
    }
}

#[test]
fn retries_master_key_reload_once_on_aead_failure_and_prunes_expired_undecryptable_blobs() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("pending-transfers");
    let old_key = test_key(0x41);
    let new_key = test_key(0x42);

    // Writer encrypts under `new_key`, while reader initially holds stale `old_key`.
    let writer = FsStagedTransferStore::with_key(&dir, new_key.clone());
    let now = now_unix();
    let id_ok = hex_id(0x71);
    let id_bad = hex_id(0x72);
    writer.save_at(&sample_transfer(&id_ok, now), now).unwrap();

    // Write an undecryptable `.enc` blob encrypted with an unrelated key.
    let foreign = FsStagedTransferStore::with_key(&dir, test_key(0x99));
    foreign.save_at(&sample_transfer(&id_bad, now), now).unwrap();

    let provider = Arc::new(RotatingKeyProvider {
        cached: Mutex::new(old_key),
        fresh: new_key,
        reloads: AtomicUsize::new(0),
    });
    let reader =
        FsStagedTransferStore::new(&dir, Arc::clone(&provider) as Arc<dyn StagedTransferKeyProvider>);

    // `get_at` reloads key once on AEAD failure and decrypts `id_ok`.
    let got = reader.get_at(&id_ok, now).unwrap().unwrap();
    assert_eq!(got.id, id_ok);
    assert_eq!(provider.reloads.load(Ordering::SeqCst), 1);

    // `get_at` on genuinely foreign blob reloads once and fails closed with `Corrupt`.
    assert!(matches!(
        reader.get_at(&id_bad, now),
        Err(StagedTransferStoreError::Corrupt)
    ));
    assert_eq!(provider.reloads.load(Ordering::SeqCst), 2);

    // Recent undecryptable `.enc` stays during `list_at(now)` (not yet expired).
    let listed = reader.list_at(now).unwrap();
    assert_eq!(listed.len(), 1);
    assert!(dir.join(format!("{id_bad}.enc")).exists());

    // Once `now` advances past `STAGED_TRANSFER_TTL_SECS` from file mtime,
    // `list_at` securely deletes the undecryptable `.enc` blob.
    let expired_now = now + STAGED_TRANSFER_TTL_SECS + 5;
    let listed_after = reader.list_at(expired_now).unwrap();
    assert!(listed_after.is_empty());
    assert!(!dir.join(format!("{id_bad}.enc")).exists());
    assert!(!dir.join(format!("{id_ok}.enc")).exists());
}
