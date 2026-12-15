use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::PathBuf;
use std::sync::atomic::Ordering;

use anclav_app::{ProxyVault, SecretVault, ServerVault};
use anclav_domain::{
    Exit, PrivateKey, ProfileSecrets, ProxyId, ProxySecrets, ServerId, ServerSecrets, VaultId,
};
use rand::SeedableRng;

use super::*;
use crate::keyfile::{
    KEY_DIR_MODE, KEY_FILE_MODE, key_file_path, keyfile_exists_in, list_keyfile_accounts_in,
};
use crate::layout::Layout;
use crate::local_vault::LocalVault;
use crate::local_vault::tests::MockKeys;
use crate::manager_program::ProgramDirs;
use crate::settings::FsSettings;
use crate::vault_crypto::{NoopLegacySource, generate_master_key};

fn sample_profile(pw: &str) -> ProfileSecrets {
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

fn sample_server(key: &str) -> ServerSecrets {
    ServerSecrets {
        key: Some(PrivateKey(key.to_owned())),
        ..ServerSecrets::default()
    }
}

fn sample_proxy(pw: &str) -> ProxySecrets {
    ProxySecrets {
        password: Some(pw.into()),
    }
}

fn test_vault(home: PathBuf, scope: &str, keys: Arc<dyn MasterKeyProvider>) -> LocalVault {
    LocalVault::with_backends(home, scope.to_owned(), false, keys, Arc::new(NoopLegacySource))
}

#[test]
fn keyfile_master_key_enforces_perms_and_rejects_symlinks() {
    let dir = tempfile::tempdir().unwrap();
    let key_dir = dir.path().join("keys");
    let store = KeyfileMasterKey::in_dir(key_dir.clone());
    let acct = "0123456789abcdef.master";

    assert!(!keyfile_exists_in(&key_dir, VAULT_KEY_SERVICE, acct));
    assert!(store.load(acct).unwrap().is_none());

    let key = generate_master_key();
    store.store(acct, &key).unwrap();

    let dir_mode = fs::metadata(&key_dir).unwrap().permissions().mode() & 0o777;
    assert_eq!(dir_mode, KEY_DIR_MODE);

    let path = key_file_path(&key_dir, VAULT_KEY_SERVICE, acct).unwrap();
    let file_mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
    assert_eq!(file_mode, KEY_FILE_MODE);

    assert!(keyfile_exists_in(&key_dir, VAULT_KEY_SERVICE, acct));
    assert_eq!(
        list_keyfile_accounts_in(&key_dir, VAULT_KEY_SERVICE),
        vec![acct.to_owned()]
    );
    assert_eq!(store.load(acct).unwrap(), Some(key.clone()));

    store.delete(acct).unwrap();
    assert!(!keyfile_exists_in(&key_dir, VAULT_KEY_SERVICE, acct));
    assert!(store.load(acct).unwrap().is_none());

    // Symlink at keyfile path must be refused by O_NOFOLLOW and ignored by existence check.
    let target_file = dir.path().join("real.key");
    let target_store = KeyfileMasterKey::in_dir(dir.path().join("other"));
    target_store.store(acct, &key).unwrap();
    let other_path = key_file_path(&dir.path().join("other"), VAULT_KEY_SERVICE, acct).unwrap();
    fs::copy(&other_path, &target_file).unwrap();
    symlink(&target_file, &path).unwrap();

    assert!(!keyfile_exists_in(&key_dir, VAULT_KEY_SERVICE, acct));
    assert!(store.load(acct).is_err(), "O_NOFOLLOW must refuse symlinks");
    assert!(list_keyfile_accounts_in(&key_dir, VAULT_KEY_SERVICE).is_empty());

    for bad in ["", "../escape", "a/b", "has space"] {
        assert!(store.load(bad).is_err(), "{bad:?}");
    }
    let relative = KeyfileMasterKey::in_dir(PathBuf::from(".config/anclav/keys"));
    assert!(relative.load(acct).is_err());
    assert!(relative.store(acct, &key).is_err());

    let real_dir = dir.path().join("real-dir");
    fs::create_dir_all(&real_dir).unwrap();
    let link_dir = dir.path().join("link-dir");
    symlink(&real_dir, &link_dir).unwrap();
    assert!(KeyfileMasterKey::in_dir(link_dir).store(acct, &key).is_err());
}

#[test]
fn resolve_master_key_backend_respects_auto_and_explicit_overrides() {
    let dir = tempfile::tempdir().unwrap();
    let (home, key_dir) = (dir.path().join("home"), dir.path().join("keys"));
    fs::create_dir_all(&home).unwrap();
    let scope = "a1b2c3d4e5f60708";
    let account = master_account(scope);

    let auto = || resolve_macos_auto_in(Some(&key_dir), &home, scope);
    assert_eq!(
        resolve_master_key_backend(MasterKeyBackend::Keyfile, &home, scope),
        MasterKeyBackend::Keyfile
    );
    assert_eq!(
        resolve_master_key_backend(MasterKeyBackend::Keychain, &home, scope),
        MasterKeyBackend::Keychain
    );

    // Fresh macOS install (no vault.enc, no legacy data, no keyfile) -> Keyfile.
    fs::create_dir_all(home.join("profiles")).unwrap();
    assert_eq!(auto(), MasterKeyBackend::Keyfile);

    // Pre-vault.enc macOS upgrader with legacy profile dir -> Keychain.
    let legacy_profile = home.join("profiles/0123456789abcdef");
    fs::create_dir_all(&legacy_profile).unwrap();
    assert_eq!(auto(), MasterKeyBackend::Keychain);
    fs::remove_dir(&legacy_profile).unwrap();

    // Pre-vault.enc macOS upgrader with legacy servers.json -> Keychain.
    fs::write(home.join("servers.json"), b"[]").unwrap();
    assert_eq!(auto(), MasterKeyBackend::Keychain);
    fs::remove_file(home.join("servers.json")).unwrap();

    // Existing macOS install (vault.enc present, no keyfile) -> Keychain (no silent migration).
    fs::write(home.join(VAULT_FILE), b"existing-vault").unwrap();
    assert_eq!(auto(), MasterKeyBackend::Keychain);

    // Symlink at keyfile path must NOT flip existing vault.enc away from Keychain.
    fs::create_dir_all(&key_dir).unwrap();
    let decoy = dir.path().join("decoy");
    fs::write(&decoy, b"decoy").unwrap();
    let keyfile_path = key_file_path(&key_dir, VAULT_KEY_SERVICE, &account).unwrap();
    symlink(&decoy, &keyfile_path).unwrap();
    assert_eq!(auto(), MasterKeyBackend::Keychain);
    fs::remove_file(&keyfile_path).unwrap();

    // Once a real keyfile exists for this scope -> Keyfile even with vault.enc present.
    KeyfileMasterKey::in_dir(key_dir.clone())
        .store(&account, &generate_master_key())
        .unwrap();
    assert_eq!(auto(), MasterKeyBackend::Keyfile);
}

#[test]
fn migrate_master_key_roundtrip_between_keychain_and_keyfile() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let key_dir = dir.path().join("keys");
    fs::create_dir_all(&home).unwrap();
    let scope = "1122334455667788";
    let account = master_account(scope);

    let fake_keychain = Arc::new(MockKeys::default());
    let keyfile = Arc::new(KeyfileMasterKey::in_dir(key_dir.clone()));

    let mut rng = rand::rngs::StdRng::seed_from_u64(7);
    let vid = VaultId::generate(&mut rng);
    let sid = ServerId::generate(&mut rng);
    let pid = ProxyId::generate(&mut rng);
    let prof = sample_profile("secret-pw");
    let srv = sample_server("ssh-ed25519-body");
    let prx = sample_proxy("proxy-pw");

    // Populate vault.enc using fake Keychain.
    let keychain_vault = test_vault(home.clone(), scope, fake_keychain.clone());
    SecretVault::set(&keychain_vault, &vid, &prof).unwrap();
    ServerVault::set(&keychain_vault, &sid, &srv).unwrap();
    ProxyVault::set(&keychain_vault, &pid, &prx).unwrap();
    assert!(fake_keychain.has(&account));

    // Migrate Keychain -> Keyfile (owned scope: deletes source key after verified commit).
    let mut committed = false;
    migrate_master_key(
        &home.join(VAULT_FILE),
        scope,
        fake_keychain.as_ref(),
        keyfile.as_ref(),
        true,
        || {
            committed = true;
            Ok(())
        },
    )
    .unwrap();
    assert!(committed);
    assert!(!fake_keychain.has(&account));
    assert!(keyfile_exists_in(&key_dir, VAULT_KEY_SERVICE, &account));

    // Fresh LocalVault backed solely by Keyfile decrypts all secrets intact.
    let keyfile_vault = test_vault(home.clone(), scope, keyfile.clone());
    assert_eq!(SecretVault::get(&keyfile_vault, &vid).unwrap(), prof);
    assert_eq!(ServerVault::get(&keyfile_vault, &sid).unwrap(), srv);
    assert_eq!(ProxyVault::get(&keyfile_vault, &pid).unwrap(), prx);

    // Migrate back Keyfile -> Keychain with delete_source = false (shared scope preserves source).
    migrate_master_key(
        &home.join(VAULT_FILE),
        scope,
        keyfile.as_ref(),
        fake_keychain.as_ref(),
        false,
        || Ok(()),
    )
    .unwrap();
    assert!(fake_keychain.has(&account));
    assert!(
        keyfile_exists_in(&key_dir, VAULT_KEY_SERVICE, &account),
        "shared scope must preserve source key"
    );

    // Migrate back with delete_source = true removes keyfile and keeps vault readable via Keychain.
    migrate_master_key(
        &home.join(VAULT_FILE),
        scope,
        keyfile.as_ref(),
        fake_keychain.as_ref(),
        true,
        || Ok(()),
    )
    .unwrap();
    assert!(fake_keychain.has(&account));
    assert!(!keyfile_exists_in(&key_dir, VAULT_KEY_SERVICE, &account));

    let reopened_vault = test_vault(home, scope, fake_keychain);
    assert_eq!(SecretVault::get(&reopened_vault, &vid).unwrap(), prof);
}

#[test]
fn migrate_master_key_rolls_back_and_handles_edge_cases() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let key_dir = dir.path().join("keys");
    fs::create_dir_all(&home).unwrap();
    let scope = "fedcba9876543210";
    let account = master_account(scope);
    let vault_path = home.join(VAULT_FILE);

    let source = Arc::new(MockKeys::default());
    let target = Arc::new(MockKeys::default());

    // 1. Empty directory with no vault.enc and no key commits cleanly.
    let mut committed = false;
    migrate_master_key(&vault_path, scope, source.as_ref(), target.as_ref(), true, || {
        committed = true;
        Ok(())
    })
    .unwrap();
    assert!(committed);

    // Populate real vault.enc with source key.
    let vid = VaultId::generate(&mut rand::rngs::StdRng::seed_from_u64(99));
    let prof = sample_profile("keep-intact");
    let vault = test_vault(home.clone(), scope, source.clone());
    SecretVault::set(&vault, &vid, &prof).unwrap();
    let original_key = source.load(&account).unwrap().unwrap();

    // 2. Target store failure leaves source and settings untouched.
    target.fail_store.store(true, Ordering::SeqCst);
    let mut commit_called = false;
    assert!(
        migrate_master_key(&vault_path, scope, source.as_ref(), target.as_ref(), true, || {
            commit_called = true;
            Ok(())
        })
        .is_err()
    );
    assert!(!commit_called);
    assert_eq!(source.load(&account).unwrap(), Some(original_key.clone()));
    assert!(!target.has(&account));
    target.fail_store.store(false, Ordering::SeqCst);

    // 3. Settings commit failure cleans up newly written target key and preserves source.
    let keyfile = KeyfileMasterKey::in_dir(key_dir.clone());
    assert!(
        migrate_master_key(&vault_path, scope, source.as_ref(), &keyfile, true, || {
            Err("disk full".into())
        })
        .is_err()
    );
    assert_eq!(source.load(&account).unwrap(), Some(original_key.clone()));
    assert!(!keyfile_exists_in(&key_dir, VAULT_KEY_SERVICE, &account));

    // 4. Settings commit failure does NOT delete a pre-existing target key (shared_scope safety).
    keyfile.store(&account, &original_key).unwrap();
    assert!(
        migrate_master_key(&vault_path, scope, source.as_ref(), &keyfile, true, || {
            Err("disk full".into())
        })
        .is_err()
    );
    assert!(keyfile_exists_in(&key_dir, VAULT_KEY_SERVICE, &account));

    // 5. Missing key in both source and target fails cleanly with MissingMasterKey.
    let empty_source = MockKeys::default();
    let empty_target = MockKeys::default();
    let err =
        migrate_master_key(&vault_path, scope, &empty_source, &empty_target, true, || Ok(())).unwrap_err();
    assert!(matches!(
        err.downcast_ref::<VaultError>(),
        Some(VaultError::MissingMasterKey)
    ));

    // 6. Missing key in source succeeds if target ALREADY holds the valid key for vault.enc.
    target.store(&account, &original_key).unwrap();
    migrate_master_key(
        &vault_path,
        scope,
        &empty_source,
        target.as_ref(),
        true,
        || Ok(()),
    )
    .unwrap();
    assert_eq!(target.load(&account).unwrap(), Some(original_key));
}

#[test]
fn recovery_key_roundtrip_works_with_keyfile_master_key() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let key_dir = dir.path().join("keys");
    fs::create_dir_all(&home).unwrap();
    let scope = "0011aabbccddeeff";
    let account = master_account(scope);

    let keyfile = Arc::new(KeyfileMasterKey::in_dir(key_dir.clone()));
    let vault = test_vault(home, scope, keyfile.clone());
    let vid = VaultId::generate(&mut rand::rngs::StdRng::seed_from_u64(123));
    let prof = sample_profile("recoverable-pw");
    SecretVault::set(&vault, &vid, &prof).unwrap();

    let recovery = vault.export_recovery_key().unwrap();
    keyfile.delete(&account).unwrap();
    vault.clear_cache();
    assert!(!keyfile_exists_in(&key_dir, VAULT_KEY_SERVICE, &account));
    assert!(SecretVault::get(&vault, &vid).is_err());

    vault.restore_from_recovery_key(&recovery).unwrap();
    assert!(keyfile_exists_in(&key_dir, VAULT_KEY_SERVICE, &account));
    let path = key_file_path(&key_dir, VAULT_KEY_SERVICE, &account).unwrap();
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        KEY_FILE_MODE
    );
    assert_eq!(SecretVault::get(&vault, &vid).unwrap(), prof);
}

#[test]
fn vault_set_master_key_backend_updates_settings_and_validates_inputs() {
    let dir = tempfile::tempdir().unwrap();
    let layout = Layout::new(dir.path());
    let vault = Vault::for_tests(&layout, ProgramDirs::only(vec![]));

    assert_eq!(vault.local_backend_label(), "file vault (test)");
    assert!(vault.set_master_key_backend(MasterKeyBackend::Auto).is_err());

    vault.set_master_key_backend(MasterKeyBackend::Keyfile).unwrap();
    assert_eq!(vault.active_master_key_backend(), MasterKeyBackend::Keyfile);
    assert_eq!(
        FsSettings::new(layout.clone())
            .load()
            .unwrap()
            .secrets
            .master_key_backend,
        MasterKeyBackend::Keyfile
    );

    vault.set_master_key_backend(MasterKeyBackend::Keychain).unwrap();
    assert_eq!(vault.active_master_key_backend(), MasterKeyBackend::Keychain);

    // Switching master key backend fails when an external manager is active.
    FsSettings::new(layout)
        .update(|s| s.secrets.kind = StoreKind::OnePassword)
        .unwrap();
    assert!(vault.set_master_key_backend(MasterKeyBackend::Keyfile).is_err());
}
