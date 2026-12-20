use std::path::Path;

use anclav_app::SecretVault;

use super::*;
use crate::local_vault::tests::{MockKeys, NoLegacy, profile_secret, vault_id};
use crate::local_vault::{VAULT_FILE, VAULT_PENDING_FILE};
use crate::vault_crypto::MasterKeyProvider;

const OLD: &str = "0a0b0c0d0e0f1011";
const NEW: &str = "1213141516171819";

fn vault(home: &Path, scope: &str, keys: &Arc<MockKeys>) -> LocalVault {
    LocalVault::with_backends(
        home.to_owned(),
        scope.into(),
        false,
        keys.clone(),
        Arc::new(NoLegacy),
    )
}

/// A data directory with one secret under `OLD`, then a rekey to `NEW` that
/// stopped right after staging (the process died before committing).
fn staged(home: &Path, keys: &Arc<MockKeys>) {
    let old = vault(home, OLD, keys);
    SecretVault::set(&old, &vault_id(1), &profile_secret("kept")).unwrap();
    old.stage_rekey_locked(NEW).unwrap();
    assert!(home.join(VAULT_PENDING_FILE).is_file());
}

#[test]
fn a_rekey_stopped_before_its_scope_commits_leaves_the_old_vault_readable() {
    let (d, keys) = (tempfile::tempdir().unwrap(), Arc::new(MockKeys::default()));
    staged(d.path(), &keys);
    // The scope never changed: the old vault is the truth, the pending one goes.
    let reopened = vault(d.path(), OLD, &keys);
    assert_eq!(
        SecretVault::get(&reopened, &vault_id(1)).unwrap(),
        profile_secret("kept")
    );
    assert!(!d.path().join(VAULT_PENDING_FILE).exists());
    assert!(keys.has(&master_account(OLD)));
}

#[test]
fn a_rekey_stopped_after_its_scope_committed_finishes_when_next_opened() {
    let (d, keys) = (tempfile::tempdir().unwrap(), Arc::new(MockKeys::default()));
    staged(d.path(), &keys);
    // The scope was committed, then the process died before the rename.
    let reopened = vault(d.path(), NEW, &keys);
    assert_eq!(
        SecretVault::get(&reopened, &vault_id(1)).unwrap(),
        profile_secret("kept")
    );
    assert!(!d.path().join(VAULT_PENDING_FILE).exists());
    let on_disk = fs::read(d.path().join(VAULT_FILE)).unwrap();
    let key = keys.load(&master_account(NEW)).unwrap().unwrap();
    assert!(decrypt_blob(&key, NEW, &on_disk).is_ok());
    // The original data directory's key is never touched.
    assert!(keys.has(&master_account(OLD)));
}

#[test]
fn a_scope_written_before_its_commit_failed_is_followed_not_rolled_back() {
    let (d, keys) = (tempfile::tempdir().unwrap(), Arc::new(MockKeys::default()));
    let home = d.path();
    crate::scope::set_scope(home, OLD).unwrap();
    let old = vault(home, OLD, &keys);
    SecretVault::set(&old, &vault_id(2), &profile_secret("moved")).unwrap();
    let failed = old.rekey(NEW, || {
        json::write_text(&home.join("vault-scope"), NEW)?;
        Err(io::Error::other("origin file could not be written"))
    });
    assert!(failed.is_err());
    // `vault-scope` names NEW, so `vault.enc` must be NEW's already.
    let reopened = vault(home, NEW, &keys);
    assert_eq!(
        SecretVault::get(&reopened, &vault_id(2)).unwrap(),
        profile_secret("moved")
    );
    assert!(!home.join(VAULT_PENDING_FILE).exists());
}

#[test]
fn a_vault_that_waited_on_the_old_scope_never_settles_a_committed_rekey() {
    let (d, keys) = (tempfile::tempdir().unwrap(), Arc::new(MockKeys::default()));
    let home = d.path();
    crate::scope::set_scope(home, OLD).unwrap();
    // The app opened the vault for OLD and waits for the lock while the command
    // line stages NEW, commits it, and is killed before the rename.
    let waiting = vault(home, OLD, &keys);
    staged(home, &keys);
    crate::scope::set_scope(home, NEW).unwrap();
    let err = SecretVault::get(&waiting, &vault_id(1)).unwrap_err();
    assert!(err.is::<ScopeChanged>(), "{err}");
    assert!(
        home.join(VAULT_PENDING_FILE).is_file(),
        "the committed vault stays"
    );
    // Following the scope, it reads the secret.
    let followed = vault(home, NEW, &keys);
    assert_eq!(
        SecretVault::get(&followed, &vault_id(1)).unwrap(),
        profile_secret("kept")
    );
}

#[test]
fn a_leftover_that_cannot_be_settled_is_an_error_and_never_a_new_key() {
    let (d, keys) = (tempfile::tempdir().unwrap(), Arc::new(MockKeys::default()));
    staged(d.path(), &keys);
    fs::remove_file(d.path().join(VAULT_FILE)).unwrap();
    // A session that cannot reach the scope's key (another storage, locked).
    let none = Arc::new(MockKeys::default());
    let blind = vault(d.path(), OLD, &none);
    let err = SecretVault::get(&blind, &vault_id(1)).unwrap_err();
    assert!(err.is::<PendingUndecided>(), "{err}");
    assert!(err.to_string().contains("vault.enc.next"), "{err}");
    assert!(!none.has(&master_account(OLD)), "no key was made");
    assert!(d.path().join(VAULT_PENDING_FILE).is_file());
    // Its own key opens neither file (vault.enc is gone): still kept.
    let keyed = vault(d.path(), OLD, &keys);
    let stuck = SecretVault::get(&keyed, &vault_id(1)).unwrap_err();
    assert!(stuck.is::<PendingUndecided>());
    assert!(d.path().join(VAULT_PENDING_FILE).is_file());
    // The error says the way out: it is an unfinished copy; move it, run again.
    let said = stuck.to_string();
    assert!(
        said.contains("move vault.enc.next out of the data folder") && said.contains("--new-scope"),
        "{said}"
    );
    assert!(
        err.to_string().contains("where this scope's master key is kept"),
        "{err}"
    );
}

#[test]
fn a_damaged_leftover_is_named_and_kept_never_vault_enc() {
    let (d, keys) = (tempfile::tempdir().unwrap(), Arc::new(MockKeys::default()));
    let old = vault(d.path(), OLD, &keys);
    SecretVault::set(&old, &vault_id(3), &profile_secret("safe")).unwrap();
    // Something outside (a sync tool) left garbage under the pending name.
    fs::write(d.path().join(VAULT_PENDING_FILE), b"not a vault").unwrap();
    let reopened = vault(d.path(), OLD, &keys);
    assert_eq!(
        SecretVault::get(&reopened, &vault_id(3)).unwrap(),
        profile_secret("safe")
    );
    assert!(!d.path().join(VAULT_PENDING_FILE).exists());
    assert!(d.path().join(DAMAGED_PENDING_FILE).is_file(), "kept aside");

    // When vault.enc does not open either, the error names the pending file.
    fs::write(d.path().join(VAULT_PENDING_FILE), b"not a vault").unwrap();
    fs::write(d.path().join(VAULT_FILE), b"also damaged").unwrap();
    let err = SecretVault::get(&vault(d.path(), OLD, &keys), &vault_id(3)).unwrap_err();
    let said = err.to_string();
    assert!(
        said.contains("vault.enc.next") && said.contains("do not delete"),
        "{said}"
    );
}

#[test]
fn a_stale_local_vault_gets_scope_changed_after_a_completed_rekey() {
    let (d, keys) = (tempfile::tempdir().unwrap(), Arc::new(MockKeys::default()));
    let home = d.path();
    crate::scope::set_scope(home, OLD).unwrap();
    let old = vault(home, OLD, &keys);
    let stale = vault(home, OLD, &keys);
    SecretVault::set(&old, &vault_id(1), &profile_secret("kept")).unwrap();
    // Warm `stale`'s in-process master-key cache before the rekey runs.
    assert_eq!(
        SecretVault::get(&stale, &vault_id(1)).unwrap(),
        profile_secret("kept")
    );

    // Another process completes `rekey()`: `vault-scope` is `NEW` and `vault.enc.next` is gone.
    let fresh = old
        .rekey(NEW, || crate::scope::set_scope(home, NEW))
        .unwrap();
    assert!(!home.join(VAULT_PENDING_FILE).exists());

    // Both reads (`read_settled`) and writes (`settle_pending_locked`) must report `ScopeChanged`,
    // never `VaultError::Decrypt`.
    let read_err = SecretVault::get(&stale, &vault_id(1)).unwrap_err();
    assert!(read_err.is::<ScopeChanged>(), "{read_err}");
    let write_err = SecretVault::set(&stale, &vault_id(2), &profile_secret("stale")).unwrap_err();
    assert!(write_err.is::<ScopeChanged>(), "{write_err}");

    assert_eq!(
        SecretVault::get(&fresh, &vault_id(1)).unwrap(),
        profile_secret("kept")
    );
    assert!(SecretVault::get(&fresh, &vault_id(2)).unwrap().is_empty());
}

#[test]
fn a_vault_reloads_new_scope_after_a_completed_rekey() {
    let (d, keys) = (tempfile::tempdir().unwrap(), Arc::new(MockKeys::default()));
    let layout = crate::layout::Layout::new(d.path());
    let app = crate::vault_choice::Vault::local_for_tests(&layout, keys.clone()).unwrap();
    let cli = crate::vault_choice::Vault::local_for_tests(&layout, keys).unwrap();
    SecretVault::set(&app, &vault_id(1), &profile_secret("kept")).unwrap();
    // Hold onto the pre-rekey `Store` (as if `current()` returned right before `cli` rekeyed).
    let stale_store = app.current().unwrap();

    cli.new_scope(&layout, &[vault_id(1)], &[], &[]).unwrap();
    assert!(!d.path().join(VAULT_PENDING_FILE).exists());

    // The pre-rekey store signals `ScopeChanged` on both read and write...
    let read_err = SecretVault::get(&*stale_store, &vault_id(1)).unwrap_err();
    assert!(read_err.is::<ScopeChanged>(), "{read_err}");
    let write_err = SecretVault::set(&*stale_store, &vault_id(2), &profile_secret("stale")).unwrap_err();
    assert!(write_err.is::<ScopeChanged>(), "{write_err}");

    // ...and `Vault` seamlessly follows the new scope on subsequent reads and writes.
    assert_eq!(
        SecretVault::get(&app, &vault_id(1)).unwrap(),
        profile_secret("kept")
    );
    assert_eq!(app.scope(), cli.scope());
    SecretVault::set(&app, &vault_id(2), &profile_secret("after-rekey")).unwrap();
    assert_eq!(
        SecretVault::get(&cli, &vault_id(2)).unwrap(),
        profile_secret("after-rekey")
    );
}
