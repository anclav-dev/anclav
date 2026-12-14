//! The password managers' adapters against fake `op` and `bw` (`manager_fakes`).

use std::path::Path;

use anclav_app::{
    AdapterError, AppError, MoveItem, MoveKey, SecretStore, SecretVault, ServerVault, StoreError, StoreKind,
    StoreState, move_secrets,
};
use anclav_domain::{Exit, ProfileSecrets, ServerId, ServerSecrets, VaultId};
use rand::SeedableRng;

use crate::layout::Layout;
use crate::manager_fakes::{self, Fake};
use crate::manager_program::{ProgramDirs, dirs_of};
use crate::store_settings::SecretStoreSettings;
use crate::vault_choice::Vault;

const SECRET: &str = "s3cret-pw";

fn secrets() -> ProfileSecrets {
    let exit = format!("socks5://alice:{SECRET}@127.0.0.1:1080")
        .parse::<Exit>()
        .unwrap()
        .split()
        .1;
    ProfileSecrets {
        exit,
        ..ProfileSecrets::default()
    }
}

fn key(seed: u64) -> VaultId {
    VaultId::generate(&mut rand::rngs::StdRng::seed_from_u64(seed))
}

fn profile_items(keys: &[&VaultId]) -> Vec<MoveItem> {
    keys.iter()
        .map(|k| MoveItem {
            key: MoveKey::Profile((*k).clone()),
            name: None,
        })
        .collect()
}

fn chosen(kind: StoreKind) -> SecretStoreSettings {
    SecretStoreSettings {
        kind,
        ..SecretStoreSettings::default()
    }
}

fn vault(dir: &Path, fake: &Fake) -> Vault {
    Vault::for_tests(&Layout::new(dir), dirs_of(&fake.bin))
}

/// A profile's secrets, by name (stores keep servers' too).
trait Profiles {
    fn profile(&self, key: &VaultId) -> Result<ProfileSecrets, AdapterError>;
    fn keep(&self, key: &VaultId, secrets: &ProfileSecrets) -> Result<(), AdapterError>;
}

impl<T: SecretVault + ?Sized> Profiles for T {
    fn profile(&self, key: &VaultId) -> Result<ProfileSecrets, AdapterError> {
        SecretVault::get(self, key)
    }
    fn keep(&self, key: &VaultId, secrets: &ProfileSecrets) -> Result<(), AdapterError> {
        SecretVault::set(self, key, secrets)
    }
}

fn store_error(e: &AdapterError) -> Option<&StoreError> {
    e.downcast_ref::<StoreError>()
}

#[test]
fn one_password_keeps_secrets_without_ever_passing_one_as_an_argument() {
    let dir = tempfile::tempdir().unwrap();
    let fake = manager_fakes::op(dir.path());
    let store = vault(dir.path(), &fake).open(&chosen(StoreKind::OnePassword));
    let k = key(1);
    assert_eq!(store.status().state, StoreState::Ready);
    assert_eq!(store.status().version.as_deref(), Some("2.30.0"));
    assert!(store.profile(&k).unwrap().is_empty());
    store.keep(&k, &secrets()).unwrap();
    store.keep(&k, &secrets()).unwrap(); // the second time edits it
    assert_eq!(store.profile(&k).unwrap(), secrets());
    assert_eq!(store.keys().unwrap(), vec![k.clone()]);
    store.keep(&k, &ProfileSecrets::default()).unwrap();
    assert!(store.keys().unwrap().is_empty());
    assert!(fake.stdin().contains(SECRET), "the secret went through stdin");
    assert!(!fake.argv().contains(SECRET), "never as an argument");
}

#[test]
fn one_password_locked_signed_out_or_missing_says_so_in_types() {
    let dir = tempfile::tempdir().unwrap();
    let fake = manager_fakes::op(dir.path());
    let store = vault(dir.path(), &fake).open(&chosen(StoreKind::OnePassword));
    fake.flag("locked", true);
    assert_eq!(store.status().state, StoreState::Locked);
    let e = store.profile(&key(1)).unwrap_err();
    assert_eq!(store_error(&e), Some(&StoreError::Locked(StoreKind::OnePassword)));
    store.unlock(None).unwrap();
    assert_eq!(store.status().state, StoreState::Ready);
    fake.flag("signedout", true);
    assert_eq!(store.status().state, StoreState::SignedOut);

    let none = Vault::for_tests(&Layout::new(dir.path()), ProgramDirs::only(vec![]))
        .open(&chosen(StoreKind::OnePassword));
    assert_eq!(none.status().state, StoreState::NoProgram);
    let e = none.profile(&key(1)).unwrap_err();
    assert_eq!(
        store_error(&e),
        Some(&StoreError::NoProgram(StoreKind::OnePassword))
    );
}

#[test]
fn bitwarden_unlocks_once_with_the_password_on_stdin_and_keeps_secrets() {
    let dir = tempfile::tempdir().unwrap();
    let fake = manager_fakes::bw(dir.path());
    let store = vault(dir.path(), &fake).open(&chosen(StoreKind::Bitwarden));
    let k = key(2);
    assert_eq!(store.status().state, StoreState::Locked);
    let e = store.profile(&k).unwrap_err();
    assert_eq!(store_error(&e), Some(&StoreError::Locked(StoreKind::Bitwarden)));
    let e = store.unlock(Some("wrong")).unwrap_err();
    assert_eq!(
        store_error(&e),
        Some(&StoreError::WrongPassword(StoreKind::Bitwarden))
    );
    store.unlock(Some("hunter2")).unwrap();
    assert_eq!(store.status().state, StoreState::Ready);
    store.keep(&k, &secrets()).unwrap();
    store.keep(&k, &secrets()).unwrap();
    assert_eq!(store.profile(&k).unwrap(), secrets());
    assert_eq!(store.keys().unwrap(), vec![k.clone()]);
    store.keep(&k, &ProfileSecrets::default()).unwrap();
    assert!(store.keys().unwrap().is_empty());
    let argv = fake.argv();
    for secret in [SECRET, "hunter2", "sess-123"] {
        assert!(!argv.contains(secret), "{secret} went as an argument");
    }
    assert!(fake.stdin().contains("hunter2"));
    fake.flag("signedout", true);
    assert_eq!(store.status().state, StoreState::SignedOut);
}

#[test]
fn moving_to_a_manager_moves_everything_then_switches() {
    let dir = tempfile::tempdir().unwrap();
    let fake = manager_fakes::op(dir.path());
    let vault = vault(dir.path(), &fake);
    let (a, b) = (key(1), key(2));
    vault.keep(&a, &secrets()).unwrap();
    vault.keep(&b, &secrets()).unwrap();
    let to = std::sync::Arc::new(vault.open(&chosen(StoreKind::OnePassword)));
    let from = vault.current().unwrap();
    let server = ServerId::generate(&mut rand::rngs::StdRng::seed_from_u64(9));
    let made = ServerSecrets {
        route: secrets().exit,
        ..ServerSecrets::default()
    };
    ServerVault::set(&*from, &server, &made).unwrap();
    let mut items = profile_items(&[&a, &b]);
    items.push(MoveItem {
        key: MoveKey::Server(server.clone()),
        name: None,
    });
    let done = move_secrets(&*from, &*to, &items, || Ok(()), |_, _| {}).unwrap();
    assert_eq!(done.moved, 3);
    assert_eq!(
        ServerVault::get(&*to, &server).unwrap(),
        made,
        "a server's secrets move too"
    );
    assert!(ServerVault::get(&*from, &server).unwrap().is_empty());
    assert!(from.keys().unwrap().is_empty());
    let mut kept = to.keys().unwrap();
    kept.sort();
    let mut want = vec![a, b];
    want.sort();
    assert_eq!(kept, want);
    assert!(!fake.argv().contains(SECRET));
}

#[test]
fn a_move_that_fails_half_way_rolls_back_and_loses_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let fake = manager_fakes::bw(dir.path());
    let vault = vault(dir.path(), &fake);
    let (a, b) = (key(1), key(2));
    vault.keep(&a, &secrets()).unwrap();
    vault.keep(&b, &secrets()).unwrap();
    let to = vault.open(&chosen(StoreKind::Bitwarden));
    to.unlock(Some("hunter2")).unwrap();
    let from = vault.current().unwrap();
    let mut items = profile_items(&[&a, &b]);
    items.sort_by(|x, y| x.key.cmp(&y.key));
    // The first is copied; the second fails to be made.
    let first = items[0].key.clone();
    let switched = std::cell::Cell::new(false);
    let e = move_secrets(
        &*from,
        &to,
        &items,
        || {
            switched.set(true);
            Ok(())
        },
        |k, step| {
            if *k == first && step == anclav_app::MoveStep::Copied {
                fake.flag("fail", true);
            }
        },
    )
    .unwrap_err();
    assert!(
        matches!(e, AppError::NotMoved { ref unrestored, .. } if unrestored.is_empty()),
        "{e:?}"
    );
    assert!(!switched.get());
    assert!(to.keys().unwrap().is_empty(), "the copy was taken back");
    assert_eq!(
        (from.profile(&a).unwrap(), from.profile(&b).unwrap()),
        (secrets(), secrets())
    );
}
