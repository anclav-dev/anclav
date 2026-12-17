//! Which storage holds the master key, whichever session opens the vault, and
//! no key made anew when an existing one only could not be read (A-02).

use std::sync::atomic::Ordering;

use super::*;
use crate::local_vault::LocalVault;
use crate::local_vault::tests::{MockKeys, NoLegacy};
use crate::vault_crypto::{WithFallback, generate_master_key};

const SCOPE: &str = "abcdefabcdef0123";

#[test]
fn linux_auto_keeps_an_existing_keyfile_whichever_session_opens_the_vault() {
    let dir = tempfile::tempdir().unwrap();
    let key_dir = dir.path().join("keys");
    // Fresh: a desktop session (keyring reachable) or an ssh one (not).
    assert_eq!(
        resolve_linux_auto_in(Some(&key_dir), SCOPE, || true),
        MasterKeyBackend::Keychain
    );
    assert_eq!(
        resolve_linux_auto_in(Some(&key_dir), SCOPE, || false),
        MasterKeyBackend::Keyfile
    );
    // The key was made over ssh: the desktop session keeps to it.
    KeyfileMasterKey::in_dir(key_dir.clone())
        .store(&master_account(SCOPE), &generate_master_key())
        .unwrap();
    let asked = || -> bool { unreachable!("an existing keyfile settles it") };
    assert_eq!(
        resolve_linux_auto_in(Some(&key_dir), SCOPE, asked),
        MasterKeyBackend::Keyfile
    );
}

#[test]
fn linux_auto_keeps_to_the_keyring_once_it_holds_the_key_even_where_it_cannot_be_reached() {
    let dir = tempfile::tempdir().unwrap();
    let key_dir = dir.path().join("keys");
    // The desktop session stored the key in the Secret Service and noted it.
    crate::keyfile::write_keyfile(
        &key_dir,
        &crate::keyfile::key_file_path(&key_dir, KEYRING_MARK_SERVICE, &master_account(SCOPE)).unwrap(),
        "noted",
    )
    .unwrap();
    // An ssh session (no keyring) still chooses it, so it fails instead of
    // making a second key in a file.
    assert_eq!(
        resolve_linux_auto_in(Some(&key_dir), SCOPE, || false),
        MasterKeyBackend::Keychain
    );
    // A key file the person chose since still wins.
    KeyfileMasterKey::in_dir(key_dir.clone())
        .store(&master_account(SCOPE), &generate_master_key())
        .unwrap();
    assert_eq!(
        resolve_linux_auto_in(Some(&key_dir), SCOPE, || true),
        MasterKeyBackend::Keyfile
    );
}

/// A keyring that cannot be asked right now (locked, its prompt dismissed).
#[derive(Debug, Default)]
struct Unreadable;

impl MasterKeyProvider for Unreadable {
    fn load(&self, _: &str) -> PortResult<Option<crate::vault_crypto::MasterKey>> {
        Err("the keyring is locked".into())
    }
    fn store(&self, _: &str, _: &crate::vault_crypto::MasterKey) -> PortResult<()> {
        Err("the keyring is locked".into())
    }
    fn delete(&self, _: &str) -> PortResult<()> {
        Err("the keyring is locked".into())
    }
}

#[test]
fn a_key_the_chosen_storage_cannot_read_is_an_error_never_a_new_key() {
    let dir = tempfile::tempdir().unwrap();
    let keyfile = Arc::new(MockKeys::default());
    // The chosen keyring may hold the key but cannot answer.
    let keys = Arc::new(WithFallback {
        primary: Arc::new(Unreadable),
        other: keyfile.clone(),
    });
    let vault = LocalVault::with_backends(
        dir.path().to_owned(),
        SCOPE.into(),
        false,
        keys,
        Arc::new(NoLegacy),
    );
    assert!(vault.master_key().is_err());
    assert!(!keyfile.has(&master_account(SCOPE)));
    assert!(!dir.path().join(VAULT_FILE).exists());
    assert_eq!(keyfile.stores.load(Ordering::SeqCst), 0);
}

#[test]
fn a_keyring_that_fails_never_stops_a_key_file_vault() {
    let dir = tempfile::tempdir().unwrap();
    let keyfile = Arc::new(MockKeys::default());
    // A server with `secret-tool` and a session bus but no keyring service: the
    // other storage errors, the chosen key file works (as in 0.3.7).
    let keys = Arc::new(WithFallback {
        primary: keyfile.clone(),
        other: Arc::new(Unreadable),
    });
    let vault = LocalVault::with_backends(
        dir.path().to_owned(),
        SCOPE.into(),
        false,
        keys,
        Arc::new(NoLegacy),
    );
    let key = vault.master_key().unwrap();
    assert_eq!(keyfile.load(&master_account(SCOPE)).unwrap(), Some(key));
    assert!(dir.path().join(VAULT_FILE).exists());
}
