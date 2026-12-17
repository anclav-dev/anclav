use std::os::unix::fs::PermissionsExt;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use anclav_app::{SecretVault, ServerVault};
use anclav_domain::ProfileSecrets;

use super::super::*;
use super::{MockKeys, NoLegacy, profile_secret, server_id, server_secret, vault_id};
use crate::vault_crypto::{VAULT_MAGIC, VAULT_VERSION, decrypt_blob, encrypt_blob, generate_master_key};

#[test]
fn encrypt_decrypt_round_trip_scope_aad_and_tamper_rejection() {
    let key = generate_master_key();
    let scope = "aabbccdd00112233";
    let mut blob = VaultBlob::default();
    blob.profiles.insert(vault_id(1), profile_secret("s3cret"));
    blob.servers.insert(server_id(2), server_secret("ssh-priv"));

    let enc1 = encrypt_blob(&key, scope, &blob).unwrap();
    let enc2 = encrypt_blob(&key, scope, &blob).unwrap();
    assert_eq!(&enc1[..VAULT_MAGIC.len()], &VAULT_MAGIC);
    assert_eq!(enc1[VAULT_MAGIC.len()], VAULT_VERSION);
    assert_ne!(enc1, enc2, "fresh CSPRNG nonce on every encryption");
    assert_eq!(decrypt_blob(&key, scope, &enc1).unwrap(), blob);

    // Wrong scope (AAD mismatch) must be rejected.
    assert!(decrypt_blob(&key, "ffff000011112222", &enc1).is_err());

    // Wrong key must be rejected.
    let other_key = generate_master_key();
    assert!(decrypt_blob(&other_key, scope, &enc1).is_err());

    // Tampering with ciphertext, nonce, version, magic, or truncating must fail.
    for idx in [0, 8, 12, enc1.len() - 1] {
        let mut tampered = enc1.clone();
        tampered[idx] ^= 0x01;
        assert!(decrypt_blob(&key, scope, &tampered).is_err(), "byte {idx}");
    }
    assert!(decrypt_blob(&key, scope, &enc1[..10]).is_err());
}

#[test]
fn master_key_is_cached_once_per_process_and_cleared_on_switch() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Arc::new(MockKeys::default());
    let legacy = Arc::new(NoLegacy);
    let scope = "1111222233334444".to_owned();

    let v1 = LocalVault::with_backends(
        dir.path().to_owned(),
        scope.clone(),
        false,
        keys.clone(),
        legacy.clone(),
    );
    let (k1, k2, s1) = (vault_id(1), vault_id(2), server_id(3));
    SecretVault::set(&v1, &k1, &profile_secret("pw_one_1")).unwrap();
    SecretVault::set(&v1, &k2, &profile_secret("pw_two_2")).unwrap();
    ServerVault::set(&v1, &s1, &server_secret("sk_one_1")).unwrap();
    assert_eq!(SecretVault::get(&v1, &k1).unwrap(), profile_secret("pw_one_1"));
    assert_eq!(ServerVault::get(&v1, &s1).unwrap(), server_secret("sk_one_1"));
    // Initial migrate_or_init checked load once + stored once; subsequent ops hit cache.
    assert_eq!(keys.stores.load(Ordering::SeqCst), 1);
    assert_eq!(keys.loads.load(Ordering::SeqCst), 1);

    // Simulate a new process opening the existing `vault.enc`: loads master key ONCE.
    let v2 = LocalVault::with_backends(dir.path().to_owned(), scope, false, keys.clone(), legacy);
    let loads_before = keys.loads.load(Ordering::SeqCst);
    assert_eq!(SecretVault::get(&v2, &k1).unwrap(), profile_secret("pw_one_1"));
    assert_eq!(SecretVault::get(&v2, &k2).unwrap(), profile_secret("pw_two_2"));
    assert_eq!(ServerVault::get(&v2, &s1).unwrap(), server_secret("sk_one_1"));
    assert_eq!(keys.loads.load(Ordering::SeqCst), loads_before + 1);

    // Clearing the cache forces a fresh Keychain load on next access.
    v2.clear_cache();
    assert_eq!(SecretVault::get(&v2, &k1).unwrap(), profile_secret("pw_one_1"));
    assert_eq!(keys.loads.load(Ordering::SeqCst), loads_before + 2);

    // Debug output must never leak secret values.
    let dbg = format!("{v2:?}");
    assert!(!dbg.contains("pw_one_1") && !dbg.contains("sk_one_1"), "{dbg}");

    // `vault.enc` mode must be 0600.
    let mode = fs::metadata(dir.path().join(VAULT_FILE))
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode, 0o600);
}

#[test]
fn concurrent_cli_and_desktop_instances_never_clobber_each_other() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Arc::new(MockKeys::default());
    let legacy = Arc::new(NoLegacy);
    let scope = "5555666677778888".to_owned();
    let count = 16usize;

    let ids: Vec<VaultId> = (0..count).map(|i| vault_id(100 + i as u64)).collect();
    std::thread::scope(|s| {
        for (i, id) in ids.iter().enumerate() {
            let home = dir.path().to_owned();
            let scope = scope.clone();
            let keys = keys.clone();
            let legacy = legacy.clone();
            let id = id.clone();
            s.spawn(move || {
                // Separate `LocalVault` per thread simulates concurrent CLI & Desktop processes.
                let vault = LocalVault::with_backends(home, scope, false, keys, legacy);
                SecretVault::set(&vault, &id, &profile_secret(&format!("pw-{i}"))).unwrap();
            });
        }
    });

    let reader = LocalVault::with_backends(dir.path().to_owned(), scope, false, keys, legacy);
    assert_eq!(SecretVault::keys(&reader).unwrap().len(), count);
    for (i, id) in ids.iter().enumerate() {
        assert_eq!(
            SecretVault::get(&reader, id).unwrap(),
            profile_secret(&format!("pw-{i}"))
        );
    }
}

#[test]
fn cached_vault_reloads_rotated_master_key_after_external_round_trip() {
    let (dir, keys, legacy) = (
        tempfile::tempdir().unwrap(),
        Arc::new(MockKeys::default()),
        Arc::new(NoLegacy),
    );
    let (scope, k) = ("0f1e2d3c4b5a6978", vault_id(60));
    let desktop = LocalVault::with_backends(
        dir.path().to_owned(),
        scope.into(),
        false,
        keys.clone(),
        legacy.clone(),
    );
    SecretVault::set(&desktop, &k, &profile_secret("v1")).unwrap();
    assert_eq!(SecretVault::get(&desktop, &k).unwrap(), profile_secret("v1"));
    let cli = LocalVault::with_backends(dir.path().to_owned(), scope.into(), false, keys.clone(), legacy);
    SecretVault::set(&cli, &k, &ProfileSecrets::default()).unwrap();
    cli.finish_move_out().unwrap();
    // The master key outlives a move out (copies need it): rotate it by hand.
    keys.delete(&master_account(scope)).unwrap();
    SecretVault::set(&cli, &k, &profile_secret("v2")).unwrap();
    let loads_before = keys.loads.load(Ordering::SeqCst);
    assert_eq!(SecretVault::get(&desktop, &k).unwrap(), profile_secret("v2"));
    assert_eq!(keys.loads.load(Ordering::SeqCst), loads_before + 1);
    assert_eq!(SecretVault::get(&desktop, &k).unwrap(), profile_secret("v2"));
    assert_eq!(keys.loads.load(Ordering::SeqCst), loads_before + 1);
}

#[test]
fn unlocks_vault_with_legacy_master_key_and_copies_it_readonly() {
    let dir = tempfile::tempdir().unwrap();
    let scope = "feed1234cafe5678";
    let k = vault_id(99);
    let legacy_key = generate_master_key();

    let mut blob = VaultBlob::default();
    blob.profiles.insert(k.clone(), profile_secret("from-legacy"));
    let file_bytes = encrypt_blob(&legacy_key, scope, &blob).unwrap();
    write_vault_atomic(&dir.path().join(VAULT_FILE), &file_bytes).unwrap();

    // Master key lives ONLY in legacy Keychain service, NOT in `anclav.vault` yet.
    let keys = Arc::new(MockKeys::default());
    keys.legacy_items
        .lock()
        .unwrap()
        .insert(master_account(scope), legacy_key.clone());

    let vault = LocalVault::with_backends(
        dir.path().to_owned(),
        scope.into(),
        false,
        keys.clone(),
        Arc::new(NoLegacy),
    );
    assert_eq!(
        SecretVault::get(&vault, &k).unwrap(),
        profile_secret("from-legacy")
    );
    // Master key was copied into `anclav.vault` while legacy item stays untouched.
    assert!(keys.has(&master_account(scope)));
    assert_eq!(
        keys.legacy_items.lock().unwrap().get(&master_account(scope)),
        Some(&legacy_key)
    );
}
