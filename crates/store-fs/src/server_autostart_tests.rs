use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::sync::{Arc, Barrier};

use anclav_app::{ProfileStore, RebootCheck, ServerAutoStartStore};
use anclav_domain::{ProfileId, ServerId};

use super::*;
use crate::profiles::FsProfiles;

const BOOT_A: &str = "550e8400-e29b-41d4-a716-446655440000";
const BOOT_B: &str = "660e8400-e29b-41d4-a716-446655440001";

fn sid(hex: &str) -> ServerId {
    ServerId::try_from(hex).unwrap()
}

fn pid(name: &str) -> ProfileId {
    ProfileId::try_from(name).unwrap()
}

#[test]
fn boot_id_transitions_and_private_permissions_persist() {
    let dir = tempfile::tempdir().unwrap();
    let store = FsServerAutoStartStore::new(Layout::new(dir.path()));
    let s1 = sid("0011223344556677");
    let p1 = pid("alpha");
    let p2 = pid("beta");

    // No-op calls do not create the state file.
    store.mark_stopped(&s1, &p1).unwrap();
    store.forget_profile(&p1).unwrap();
    store.forget_server(&s1).unwrap();
    assert!(!dir.path().join(SERVER_AUTOSTART_FILE).exists());

    // First seen records boot_id without triggering reboot.
    store.mark_running(&s1, &p1).unwrap();
    store.mark_running(&s1, &p2).unwrap();
    assert_eq!(store.record_boot_id(&s1, BOOT_A).unwrap(), RebootCheck::FirstSeen);
    assert_eq!(store.record_boot_id(&s1, BOOT_A).unwrap(), RebootCheck::SameBoot);

    let file = dir.path().join(SERVER_AUTOSTART_FILE);
    let mode = fs::metadata(&file).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600, "state file must be owner-only 0600");
    assert!(
        dir.path().join(SERVER_AUTOSTART_LOCK_FILE).is_file(),
        "lock file must live directly in ANCLAV_HOME outside locks/"
    );

    // Reloading through a fresh store instance sees persisted state and detects reboot.
    let reopened = FsServerAutoStartStore::new(Layout::new(dir.path()));
    assert_eq!(
        reopened.record_boot_id(&s1, BOOT_B).unwrap(),
        RebootCheck::Rebooted {
            wanted: vec![p1.clone(), p2.clone()],
        }
    );
    // Subsequent probe on the new boot returns SameBoot.
    assert_eq!(
        reopened.record_boot_id(&s1, BOOT_B).unwrap(),
        RebootCheck::SameBoot
    );
}

#[test]
fn mark_stopped_forget_profile_and_forget_server_update_wanted_set() {
    let dir = tempfile::tempdir().unwrap();
    let store = FsServerAutoStartStore::new(Layout::new(dir.path()));
    let s1 = sid("0011223344556677");
    let s2 = sid("8899aabbccddeeff");
    let p1 = pid("one");
    let p2 = pid("two");
    let p3 = pid("three");

    store.mark_running(&s1, &p1).unwrap();
    store.mark_running(&s1, &p2).unwrap();
    store.mark_running(&s2, &p3).unwrap();
    store.record_boot_id(&s1, BOOT_A).unwrap();
    store.record_boot_id(&s2, BOOT_A).unwrap();

    store.mark_stopped(&s1, &p1).unwrap();
    store.forget_profile(&p2).unwrap();
    assert_eq!(
        store.record_boot_id(&s1, BOOT_B).unwrap(),
        RebootCheck::Rebooted { wanted: Vec::new() }
    );

    store.forget_server(&s2).unwrap();
    assert_eq!(store.record_boot_id(&s2, BOOT_B).unwrap(), RebootCheck::FirstSeen);
}

#[test]
fn corrupt_json_recovers_cleanly_and_invalid_boot_id_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let store = FsServerAutoStartStore::new(Layout::new(dir.path()));
    let s1 = sid("0011223344556677");

    fs::write(dir.path().join(SERVER_AUTOSTART_FILE), b"{not-valid-json").unwrap();
    assert_eq!(store.record_boot_id(&s1, BOOT_A).unwrap(), RebootCheck::FirstSeen);
    assert_eq!(store.record_boot_id(&s1, BOOT_A).unwrap(), RebootCheck::SameBoot);

    for bad in ["", " ", "-bad", "bad;cmd", &"a".repeat(65)] {
        assert!(store.record_boot_id(&s1, bad).is_err(), "must reject {bad:?}");
    }
}

#[test]
fn lock_file_never_collides_with_profile_named_server_autostart() {
    let dir = tempfile::tempdir().unwrap();
    let layout = Layout::new(dir.path());
    let store = FsServerAutoStartStore::new(layout.clone());
    let profiles = FsProfiles::new(layout);
    let id = pid("server-autostart");

    let _profile_lock = profiles.lock(&id).unwrap();
    store.mark_running(&sid("0011223344556677"), &id).unwrap();
}

#[test]
fn concurrent_reboot_probes_trigger_reboot_exactly_once() {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(FsServerAutoStartStore::new(Layout::new(dir.path())));
    let s1 = sid("0011223344556677");
    let p1 = pid("worker");
    store.mark_running(&s1, &p1).unwrap();
    assert_eq!(store.record_boot_id(&s1, BOOT_A).unwrap(), RebootCheck::FirstSeen);

    let threads = 4;
    let barrier = Arc::new(Barrier::new(threads));
    let mut handles = Vec::new();
    for _ in 0..threads {
        let store = store.clone();
        let barrier = barrier.clone();
        let s1 = s1.clone();
        handles.push(std::thread::spawn(move || {
            barrier.wait();
            store.record_boot_id(&s1, BOOT_B).unwrap()
        }));
    }
    let results: Vec<RebootCheck> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    let rebooted = results
        .iter()
        .filter(|r| matches!(r, RebootCheck::Rebooted { .. }))
        .count();
    let same = results
        .iter()
        .filter(|r| matches!(r, RebootCheck::SameBoot))
        .count();
    assert_eq!(
        rebooted, 1,
        "only one concurrent probe may see Rebooted: {results:?}"
    );
    assert_eq!(same, threads - 1);
}
