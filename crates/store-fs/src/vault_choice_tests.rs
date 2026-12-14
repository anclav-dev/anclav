//! The vault as the app and the command line share it: each follows the other's
//! choice, a move keeps the other's writes out, nothing secret is printed.

use std::sync::mpsc;
use std::time::Duration;

use anclav_app::{SecretStore, SecretVault, StoreKind};
use anclav_domain::{Exit, ProfileSecrets, VaultId};
use rand::SeedableRng;

use crate::layout::Layout;
use crate::manager_fakes;
use crate::manager_program::{ProgramDirs, dirs_of};
use crate::settings::FsSettings;
use crate::vault_choice::Vault;

fn secrets() -> ProfileSecrets {
    let exit = "socks5://alice:pw@127.0.0.1:1080"
        .parse::<Exit>()
        .unwrap()
        .split()
        .1;
    ProfileSecrets {
        exit,
        ..ProfileSecrets::default()
    }
}

fn key() -> VaultId {
    VaultId::generate(&mut rand::rngs::StdRng::seed_from_u64(1))
}

#[test]
fn a_choice_saved_by_another_process_is_followed() {
    let dir = tempfile::tempdir().unwrap();
    let fake = manager_fakes::op(dir.path());
    let layout = Layout::new(dir.path());
    let vault = Vault::for_tests(&layout, dirs_of(&fake.bin));
    assert_eq!(vault.current().unwrap().kind(), StoreKind::Keychain);
    // The command line moved the secrets meanwhile.
    FsSettings::new(layout.clone())
        .update(|s| s.secrets.kind = StoreKind::OnePassword)
        .unwrap();
    assert_eq!(vault.current().unwrap().kind(), StoreKind::OnePassword);
}

#[test]
fn unreadable_settings_stop_secrets_rather_than_fall_back_to_the_keychain() {
    let dir = tempfile::tempdir().unwrap();
    let layout = Layout::new(dir.path());
    let vault = Vault::for_tests(&layout, ProgramDirs::only(vec![]));
    std::fs::write(FsSettings::new(layout).path(), "{ broken").unwrap();
    assert!(vault.current().is_err());
    assert!(SecretVault::get(&vault, &key()).is_err());
}

#[test]
fn a_move_in_one_process_holds_back_the_writes_of_another() {
    let dir = tempfile::tempdir().unwrap();
    let layout = Layout::new(dir.path());
    let (mover, writer) = (
        Vault::for_tests(&layout, ProgramDirs::only(vec![])),
        Vault::for_tests(&layout, ProgramDirs::only(vec![])),
    );
    let held = mover.hold_writes().unwrap();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        SecretVault::set(&writer, &key(), &secrets()).unwrap();
        tx.send(()).unwrap();
    });
    assert!(
        rx.recv_timeout(Duration::from_millis(300)).is_err(),
        "waits for the move"
    );
    drop(held);
    rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(SecretVault::get(&mover, &key()).unwrap(), secrets());
}

#[test]
fn nothing_secret_is_printed_and_relative_folders_are_never_searched() {
    let dir = tempfile::tempdir().unwrap();
    let fake = manager_fakes::bw(dir.path());
    let vault = Vault::for_tests(&Layout::new(dir.path()), dirs_of(&fake.bin));
    let chosen = crate::SecretStoreSettings {
        kind: StoreKind::Bitwarden,
        ..crate::SecretStoreSettings::default()
    };
    vault.open(&chosen).unlock(Some("hunter2")).unwrap();
    let shown = format!("{vault:?}");
    assert!(!shown.contains("sess-123"), "the session key is never printed");

    let relative = Vault::for_tests(&Layout::new(dir.path()), ProgramDirs::only(vec!["bw-bin".into()]));
    assert_eq!(
        relative.open(&chosen).status().state,
        anclav_app::StoreState::NoProgram
    );
}

#[test]
fn the_one_password_account_is_pinned_before_the_secrets_go_there() {
    let dir = tempfile::tempdir().unwrap();
    let fake = manager_fakes::op(dir.path());
    let vault = Vault::for_tests(&Layout::new(dir.path()), dirs_of(&fake.bin));
    let chosen = crate::SecretStoreSettings {
        kind: StoreKind::OnePassword,
        ..crate::SecretStoreSettings::default()
    };
    let pinned = vault.pinned(chosen).unwrap();
    assert_eq!(pinned.onepassword_account.as_deref(), Some("ACC1"));
    SecretVault::set(&vault.open(&pinned), &key(), &secrets()).unwrap();
    assert!(fake.argv().contains("--account\nACC1\n"), "every call names it");
}

#[test]
fn clear_memory_caches_and_store_clear_cache_wipe_bitwarden_session() {
    let dir = tempfile::tempdir().unwrap();
    let fake = manager_fakes::bw(dir.path());
    let layout = Layout::new(dir.path());
    let vault = Vault::for_tests(&layout, dirs_of(&fake.bin));
    let chosen = crate::SecretStoreSettings {
        kind: StoreKind::Bitwarden,
        ..crate::SecretStoreSettings::default()
    };

    // Case 1: Bitwarden unlocked via `vault.open(&chosen)` while another store is active;
    // `Vault::clear_memory_caches()` still wipes the shared `BwSession`.
    let opened = vault.open(&chosen);
    opened.unlock(Some("hunter2")).unwrap();
    assert_eq!(opened.status().state, anclav_app::StoreState::Ready);
    vault.clear_memory_caches();
    assert_eq!(opened.status().state, anclav_app::StoreState::Locked);

    // Case 2: Bitwarden is the active store; `Store::clear_cache()` wipes `BW_SESSION`.
    let active = std::sync::Arc::new(vault.open(&chosen));
    vault.switch(&chosen, active.clone()).unwrap();
    active.unlock(Some("hunter2")).unwrap();
    assert_eq!(
        vault.current().unwrap().status().state,
        anclav_app::StoreState::Ready
    );
    active.clear_cache();
    assert_eq!(
        vault.current().unwrap().status().state,
        anclav_app::StoreState::Locked
    );
}

#[test]
fn unrelated_settings_edit_preserves_bitwarden_session_while_clear_memory_caches_wipes_it() {
    let dir = tempfile::tempdir().unwrap();
    let fake = manager_fakes::bw(dir.path());
    let layout = Layout::new(dir.path());
    let vault = Vault::for_tests(&layout, dirs_of(&fake.bin));
    let chosen = crate::SecretStoreSettings {
        kind: StoreKind::Bitwarden,
        ..crate::SecretStoreSettings::default()
    };

    let active = std::sync::Arc::new(vault.open(&chosen));
    vault.switch(&chosen, active.clone()).unwrap();
    active.unlock(Some("hunter2")).unwrap();
    assert_eq!(
        vault.current().unwrap().status().state,
        anclav_app::StoreState::Ready
    );

    // Modify an unrelated field in `settings.json` and advance mtime to force `reload()`.
    let settings = FsSettings::new(layout);
    settings.update(|s| s.ssh_config = !s.ssh_config).unwrap();
    std::fs::File::options()
        .write(true)
        .open(settings.path())
        .unwrap()
        .set_modified(std::time::SystemTime::now() + Duration::from_secs(2))
        .unwrap();

    assert_eq!(
        vault.current().unwrap().status().state,
        anclav_app::StoreState::Ready,
        "unrelated settings edit must not wipe active Bitwarden session"
    );

    vault.clear_memory_caches();
    assert_eq!(
        vault.current().unwrap().status().state,
        anclav_app::StoreState::Locked
    );
}
