//! A data directory and its copies share one master key (ADR 0021): nothing
//! the original does may take away a key a copy still needs (A-04).

use std::fs;
use std::sync::Arc;

use anclav_app::{MoveItem, MoveKey, SecretVault, move_secrets};

use super::super::*;
use super::{MockKeys, NoLegacy, StoreWrap, profile_secret, vault_id};
use crate::vault_crypto::{WithFallback, generate_master_key};

const SCOPE: &str = "c0c1c2c3c4c5c6c7";

fn local(home: &std::path::Path, shared: bool, keys: Arc<dyn MasterKeyProvider>) -> LocalVault {
    LocalVault::with_backends(home.to_owned(), SCOPE.into(), shared, keys, Arc::new(NoLegacy))
}

#[test]
fn a_copy_still_decrypts_after_its_original_moved_its_secrets_out() {
    let (original_dir, copy_dir, manager_dir) = (
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
    );
    let keys = Arc::new(MockKeys::default());
    let original = StoreWrap {
        vault: local(original_dir.path(), false, keys.clone()),
        place: "original".into(),
    };
    let k = vault_id(70);
    SecretVault::set(&original, &k, &profile_secret("shared")).unwrap();
    // `cp -a` of the data directory: same scope, its own `vault.enc`.
    fs::copy(
        original_dir.path().join(VAULT_FILE),
        copy_dir.path().join(VAULT_FILE),
    )
    .unwrap();

    // The original moves its secrets to a password manager (stood in for here).
    let manager = StoreWrap {
        vault: LocalVault::with_backends(
            manager_dir.path().to_owned(),
            "d0d1d2d3d4d5d6d7".into(),
            false,
            keys.clone(),
            Arc::new(NoLegacy),
        ),
        place: "manager".into(),
    };
    let items = [MoveItem {
        key: MoveKey::Profile(k.clone()),
        name: None,
    }];
    move_secrets(&original, &manager, &items, || Ok(()), |_, _| {}).unwrap();
    assert!(!original_dir.path().join(VAULT_FILE).exists());

    let copy = local(copy_dir.path(), true, keys);
    assert_eq!(SecretVault::get(&copy, &k).unwrap(), profile_secret("shared"));
}

#[test]
fn a_key_kept_by_the_other_storage_is_found_and_never_overwrites_the_chosen_one() {
    let dir = tempfile::tempdir().unwrap();
    let (chosen, other) = (Arc::new(MockKeys::default()), Arc::new(MockKeys::default()));
    let k = vault_id(71);
    // Written while the original kept its key in `other` (before a switch).
    let writer = local(dir.path(), false, other.clone());
    SecretVault::set(&writer, &k, &profile_secret("before-switch")).unwrap();

    // The chosen storage has no key: the other's is found and copied over.
    let both = || -> Arc<dyn MasterKeyProvider> {
        Arc::new(WithFallback {
            primary: chosen.clone(),
            other: other.clone(),
        })
    };
    let reader = local(dir.path(), true, both());
    assert_eq!(
        SecretVault::get(&reader, &k).unwrap(),
        profile_secret("before-switch")
    );
    assert_eq!(
        chosen.load(&master_account(SCOPE)).unwrap(),
        other.load(&master_account(SCOPE)).unwrap()
    );

    // The chosen storage holds another key (another directory's): authenticated
    // decryption picks the vault's own, and the chosen one is left as it was.
    let unrelated = generate_master_key();
    chosen.store(&master_account(SCOPE), &unrelated).unwrap();
    let reader = local(dir.path(), true, both());
    assert_eq!(
        SecretVault::get(&reader, &k).unwrap(),
        profile_secret("before-switch")
    );
    assert_eq!(chosen.load(&master_account(SCOPE)).unwrap(), Some(unrelated));
}
